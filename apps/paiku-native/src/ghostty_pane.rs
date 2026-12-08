//! Clean Ghostty host for the native app — parented into the term panes view only.
//! Keyboard → `ghostty_surface_key` (parity with desktop `ghostty_surface.rs`).

#![cfg(all(target_os = "macos", ghostty_kit))]

use crate::ghostty_ffi;
use crate::ghostty_sys;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSEvent, NSEventModifierFlags, NSEventType, NSResponder, NSTrackingArea,
    NSTrackingAreaOptions, NSView,
};
use objc2_foundation::{NSPoint, NSRange, NSRect, NSSize, NSString};
use parking_lot::Mutex;
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::{c_void, CStr, CString};
use std::io::Write;
use std::path::PathBuf;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::Once;

pub struct HostIvars {
    surface: Cell<*mut c_void>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "PaikuGhosttyHostView"]
    #[ivars = HostIvars]
    struct GhosttyHostView;

    impl GhosttyHostView {
        #[unsafe(method(isOpaque))]
        fn is_opaque(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: &NSEvent) -> bool {
            true
        }

        #[unsafe(method(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> *mut NSView {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let ns = self.ns();
                if ns.isHidden() {
                    return ptr::null_mut();
                }
                // AppKit passes `point` in the *superview* coordinate system. Comparing
                // against `bounds` (local, origin usually 0) incorrectly claims the
                // left strip of the content view — tree, splitters, preview — when the
                // host is framed to the panes box on the right. Use `frame` instead so
                // only the real panes rect wins; splitters keep their hits (FR1).
                let f = ns.frame();
                let inside = point.x >= f.origin.x
                    && point.y >= f.origin.y
                    && point.x < f.origin.x + f.size.width
                    && point.y < f.origin.y + f.size.height;
                if !inside {
                    return ptr::null_mut();
                }
                ns as *const _ as *mut NSView
            }));
            res.unwrap_or(ptr::null_mut())
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            guard_objc("mouseDown", || self.focus_and_mouse(event, true));
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            guard_objc("mouseUp", || self.focus_and_mouse(event, false));
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            guard_objc("rightMouseDown", || {
                self.claim_focus();
                self.send_mouse_pos(event);
                self.send_mouse_button(
                    event,
                    ghostty_sys::ghostty_input_mouse_state_e_GHOSTTY_MOUSE_PRESS,
                    ghostty_sys::ghostty_input_mouse_button_e_GHOSTTY_MOUSE_RIGHT,
                );
            });
        }

        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, event: &NSEvent) {
            guard_objc("rightMouseUp", || {
                self.send_mouse_pos(event);
                self.send_mouse_button(
                    event,
                    ghostty_sys::ghostty_input_mouse_state_e_GHOSTTY_MOUSE_RELEASE,
                    ghostty_sys::ghostty_input_mouse_button_e_GHOSTTY_MOUSE_RIGHT,
                );
            });
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            guard_objc("mouseMoved", || self.send_mouse_pos(event));
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            guard_objc("mouseDragged", || self.send_mouse_pos(event));
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            guard_objc("scrollWheel", || {
                let surface = self.ivars().surface.get();
                if surface.is_null() {
                    return;
                }
                let mut scroll_mods = ghostty_mods(event.modifierFlags()) as i32;
                if event.hasPreciseScrollingDeltas() {
                    scroll_mods |= 1;
                }
                unsafe {
                    ghostty_sys::ghostty_surface_mouse_scroll(
                        surface,
                        event.scrollingDeltaX(),
                        event.scrollingDeltaY(),
                        scroll_mods,
                    );
                }
            });
        }

        // One path only (desktop lesson): AppDelegate local monitor owns KeyDown|
        // KeyUp|FlagsChanged while Terminal is front. Host responders are fallback
        // when the monitor does not consume (e.g. Quick Open). Suppress while the
        // monitor is mid-forward so we never double-fire printables.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            guard_objc("keyDown", || {
                if key_monitor_owns_event() {
                    eprintln!("paiku ghostty step=keyDown reason=suppressed_monitor_owns");
                    append_crash_note("step=keyDown reason=suppressed_monitor_owns");
                    return;
                }
                self.handle_key_down(event);
            });
        }

        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> objc2::runtime::Bool {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if key_monitor_owns_event() {
                    return false;
                }
                let Some(window) = self.ns().window() else {
                    return false;
                };
                if !window.isKeyWindow() || !self.is_first_responder() {
                    return false;
                }
                let flags = event.modifierFlags();
                if flags.contains(NSEventModifierFlags::Control) {
                    self.handle_key_down(event);
                    return true;
                }
                if flags.contains(NSEventModifierFlags::Command)
                    && !flags.contains(NSEventModifierFlags::Shift)
                {
                    let ch = event
                        .charactersIgnoringModifiers()
                        .map(|s| s.to_string().to_lowercase())
                        .unwrap_or_default();
                    if matches!(ch.as_str(), "c" | "v" | "a" | "x") {
                        self.handle_key_down(event);
                        return true;
                    }
                }
                false
            }));
            res.unwrap_or(false).into()
        }

        #[unsafe(method(keyUp:))]
        fn key_up(&self, event: &NSEvent) {
            guard_objc("keyUp", || {
                if key_monitor_owns_event() {
                    eprintln!("paiku ghostty step=keyUp reason=suppressed_monitor_owns");
                    return;
                }
                let _ = self.send_key(
                    event,
                    ghostty_sys::ghostty_input_action_e_GHOSTTY_ACTION_RELEASE,
                );
            });
        }

        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            guard_objc("flagsChanged", || {
                if key_monitor_owns_event() {
                    eprintln!("paiku ghostty step=flagsChanged reason=suppressed_monitor_owns");
                    return;
                }
                self.handle_flags_changed(event);
            });
        }

        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text_replacement_range(&self, string: &AnyObject, _replacement: NSRange) {
            guard_objc("insertText", || {
                let text = nsobject_to_string(string);
                if !text.is_empty() {
                    self.inject_plain(&text);
                }
            });
        }

        #[unsafe(method(doCommandBySelector:))]
        fn do_command_by_selector(&self, _selector: objc2::runtime::Sel) {}

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked_text(
            &self,
            _string: &AnyObject,
            _selected: NSRange,
            _replacement: NSRange,
        ) {
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {}

        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            NSRange {
                location: 0,
                length: 0,
            }
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            NSRange {
                location: usize::MAX,
                length: 0,
            }
        }

        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            false
        }

        #[unsafe(method(attributedSubstringForProposedRange:actualRange:))]
        fn attributed_substring(
            &self,
            _range: NSRange,
            _actual: *mut NSRange,
        ) -> *mut AnyObject {
            ptr::null_mut()
        }

        #[unsafe(method(validAttributesForMarkedText))]
        fn valid_attributes_for_marked_text(&self) -> *mut AnyObject {
            ptr::null_mut()
        }

        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn first_rect_for_character_range(
            &self,
            _range: NSRange,
            _actual: *mut NSRange,
        ) -> NSRect {
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0))
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index_for_point(&self, _point: NSPoint) -> usize {
            0
        }
    }
);

impl GhosttyHostView {
    fn ns(&self) -> &NSView {
        unsafe { &*(self as *const Self as *const NSView) }
    }

    fn create(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(HostIvars {
            surface: Cell::new(ptr::null_mut()),
        });
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        unsafe {
            let opts = NSTrackingAreaOptions::ActiveInKeyWindow
                | NSTrackingAreaOptions::MouseMoved
                | NSTrackingAreaOptions::InVisibleRect
                | NSTrackingAreaOptions::EnabledDuringMouseDrag;
            let area = NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0)),
                opts,
                Some(view.ns()),
                None,
            );
            view.ns().addTrackingArea(&area);
        }
        view
    }

    fn claim_focus(&self) {
        if self.ns().isHidden() {
            eprintln!("paiku ghostty claim_focus skipped reason=view_hidden");
            return;
        }
        // Avoid makeFirstResponder thrash on identical layout ticks (eats keys).
        let already = self.is_first_responder();
        if !already {
            let Some(window) = self.ns().window() else {
                eprintln!("paiku ghostty claim_focus skipped reason=no_window");
                return;
            };
            let responder = unsafe { &*(self as *const Self as *const NSResponder) };
            let ok = window.makeFirstResponder(Some(responder));
            eprintln!(
                "ghostty claim_focus: makeFirstResponder ok={ok} was_fr={already}"
            );
            if ok {
                let dir = PathBuf::from("/tmp/paiku-dev-evidence/fr1-terminal-input");
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(
                    dir.join("ghostty-focus.txt"),
                    format!("makeFirstResponder ok=true ts={}\n", chrono::Utc::now().to_rfc3339()),
                );
            }
        }
        let app = GHOSTTY_APP.load(Ordering::Acquire);
        if !app.is_null() {
            unsafe {
                ghostty_sys::ghostty_app_set_focus(app, true);
            }
        }
        let surface = self.ivars().surface.get();
        if !surface.is_null() {
            ACTIVE_SURFACE.store(surface, Ordering::Release);
            unsafe {
                ghostty_ffi::surface_set_focus(surface, true);
            }
        }
    }

    fn is_first_responder(&self) -> bool {
        let Some(window) = self.ns().window() else {
            return false;
        };
        let Some(fr) = window.firstResponder() else {
            return false;
        };
        std::ptr::eq(
            Retained::as_ptr(&fr) as *const c_void,
            self as *const Self as *const c_void,
        )
    }

    fn handle_key_down(&self, event: &NSEvent) {
        if !self.is_first_responder() {
            self.claim_focus();
        }
        let flags = event.modifierFlags();
        // Cmd+V: inject via OS clipboard (user path may prompt). Avoid relying on
        // Ghostty's paste binding → clipboard cb → complete on the key hot path.
        if flags.contains(NSEventModifierFlags::Command)
            && !flags.contains(NSEventModifierFlags::Control)
        {
            let ch = event
                .charactersIgnoringModifiers()
                .map(|s| s.to_string().to_lowercase())
                .unwrap_or_default();
            if ch == "v" {
                self.paste_from_clipboard();
                return;
            }
        }
        let action = if event.isARepeat() {
            ghostty_sys::ghostty_input_action_e_GHOSTTY_ACTION_REPEAT
        } else {
            ghostty_sys::ghostty_input_action_e_GHOSTTY_ACTION_PRESS
        };
        let _ = self.send_key(event, action);
        TICK_PENDING.store(true, Ordering::Release);
        schedule_tick_drain();
        if flags.contains(NSEventModifierFlags::Command)
            && !flags.contains(NSEventModifierFlags::Control)
        {
            let ch = event
                .charactersIgnoringModifiers()
                .map(|s| s.to_string().to_lowercase())
                .unwrap_or_default();
            if matches!(ch.as_str(), "a" | "c" | "x") {
                let surface = self.ivars().surface.get();
                if !surface.is_null() {
                    kick_surface_paint(surface);
                }
            }
        }
    }

    fn paste_from_clipboard(&self) {
        if !clipboard_allows_paste() {
            return;
        }
        let Ok(text) = paiku_host::clipboard::read_text() else {
            return;
        };
        if text.is_empty() {
            return;
        }
        // Bracketed-paste mode is unknown without a VT parser; send normalized CR text.
        let payload = paste_payload(&text, false);
        self.inject_plain(&payload);
    }

    fn handle_flags_changed(&self, event: &NSEvent) {
        let code = event.keyCode();
        let mod_bit: u32 = match code {
            0x39 => ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_CAPS,
            0x38 | 0x3C => ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_SHIFT,
            0x3B | 0x3E => ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_CTRL,
            0x3A | 0x3D => ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_ALT,
            0x37 | 0x36 => ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_SUPER,
            _ => return,
        };
        let flags = event.modifierFlags();
        let mods = ghostty_mods(flags);
        let mut action = ghostty_sys::ghostty_input_action_e_GHOSTTY_ACTION_RELEASE;
        if mods & mod_bit != 0 {
            const RSHIFT: usize = 0x0000_0004;
            const RCMD: usize = 0x0000_0010;
            const RALT: usize = 0x0000_0040;
            const RCTL: usize = 0x0000_2000;
            let raw = flags.0;
            let side_pressed = match code {
                0x3C => raw & RSHIFT != 0,
                0x3E => raw & RCTL != 0,
                0x3D => raw & RALT != 0,
                0x36 => raw & RCMD != 0,
                _ => true,
            };
            if side_pressed {
                action = ghostty_sys::ghostty_input_action_e_GHOSTTY_ACTION_PRESS;
            }
        }
        let _ = self.send_key(event, action);
    }

    fn inject_plain(&self, text: &str) {
        let surface = self.ivars().surface.get();
        if surface.is_null() || text.is_empty() {
            return;
        }
        let cleaned = text.replace('\0', "");
        let Ok(c) = CString::new(cleaned.as_str()) else {
            return;
        };
        unsafe {
            ghostty_ffi::surface_set_focus(surface, true);
            ghostty_sys::ghostty_surface_text(surface, c.as_ptr(), cleaned.len());
        }
        kick_surface_paint(surface);
    }

    fn focus_and_mouse(&self, event: &NSEvent, press: bool) {
        if self.ns().isHidden() {
            log_mouse_skip("focus_and_mouse", "view_hidden", press);
            return;
        }
        if self.ns().window().is_none() {
            log_mouse_skip("focus_and_mouse", "no_window", press);
            return;
        }
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            log_mouse_skip("focus_and_mouse", "null_surface", press);
            self.claim_focus();
            return;
        }
        self.claim_focus();
        self.send_mouse_pos(event);
        let state = if press {
            ghostty_sys::ghostty_input_mouse_state_e_GHOSTTY_MOUSE_PRESS
        } else {
            ghostty_sys::ghostty_input_mouse_state_e_GHOSTTY_MOUSE_RELEASE
        };
        self.send_mouse_button(
            event,
            state,
            ghostty_sys::ghostty_input_mouse_button_e_GHOSTTY_MOUSE_LEFT,
        );
    }

    fn send_mouse_button(
        &self,
        event: &NSEvent,
        state: ghostty_sys::ghostty_input_mouse_state_e,
        button: ghostty_sys::ghostty_input_mouse_button_e,
    ) {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            eprintln!("paiku ghostty step=mouse_button reason=null_surface");
            return;
        }
        let mods = ghostty_mods(event.modifierFlags());
        unsafe {
            ghostty_sys::ghostty_surface_mouse_button(surface, state, button, mods);
        }
    }

    fn send_mouse_pos(&self, event: &NSEvent) {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return;
        }
        if self.ns().window().is_none() || self.ns().isHidden() {
            return;
        }
        let win_pt = event.locationInWindow();
        if !win_pt.x.is_finite() || !win_pt.y.is_finite() {
            eprintln!("paiku ghostty step=mouse_pos reason=non_finite_win_pt");
            return;
        }
        let local = self.ns().convertPoint_fromView(win_pt, None);
        let bounds = self.ns().bounds();
        let width = bounds.size.width;
        let height = bounds.size.height;
        if !local.x.is_finite()
            || !local.y.is_finite()
            || !width.is_finite()
            || !height.is_finite()
            || width <= 0.0
            || height <= 0.0
        {
            eprintln!(
                "paiku ghostty step=mouse_pos reason=invalid_bounds w={width:.1} h={height:.1}"
            );
            return;
        }
        // AppKit (0,0) bottom-left → Ghostty top-left. Clamp inside surface bounds.
        let gx = local.x.clamp(0.0, width);
        let gy = (height - local.y).clamp(0.0, height);
        let mods = ghostty_mods(event.modifierFlags());
        unsafe {
            ghostty_sys::ghostty_surface_mouse_pos(surface, gx, gy, mods);
        }
    }

    fn send_key(
        &self,
        event: &NSEvent,
        action: ghostty_sys::ghostty_input_action_e,
    ) -> bool {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return false;
        }
        let flags = event.modifierFlags();
        let mods = ghostty_mods(flags);
        let translation =
            unsafe { ghostty_sys::ghostty_surface_key_translation_mods(surface, mods) };
        let consumed_mods = consumed_mods_from_translation(translation);
        let text_owned = ghostty_key_text(event);
        let unshifted = if matches!(event.r#type(), NSEventType::KeyDown | NSEventType::KeyUp) {
            event
                .charactersByApplyingModifiers(NSEventModifierFlags::empty())
                .and_then(|s| s.to_string().chars().next())
                .map(|c| c as u32)
                .unwrap_or(0)
        } else {
            0
        };
        let keycode = u32::from(event.keyCode());
        let mut key = ghostty_sys::ghostty_input_key_s {
            action,
            mods,
            consumed_mods,
            keycode,
            text: ptr::null(),
            unshifted_codepoint: unshifted,
            composing: false,
        };
        let command_chord = flags.contains(NSEventModifierFlags::Command)
            && !flags.contains(NSEventModifierFlags::Control);
        if !command_chord && !is_functional_keycode(event.keyCode()) {
            if let Some(ref c) = text_owned {
                if key_text_should_attach(c.as_bytes()) {
                    key.text = c.as_ptr();
                }
            }
        }
        unsafe { ghostty_sys::ghostty_surface_key(surface, key) }
    }
}

fn guard_objc<F: FnOnce()>(label: &str, f: F) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err() {
        let msg = format!("paiku ghostty step={label} reason=panic_suppressed");
        eprintln!("{msg}");
        append_crash_note(&msg);
    }
}

fn log_mouse_skip(step: &str, reason: &str, press: bool) {
    eprintln!("paiku ghostty step={step} reason={reason} press={press}");
}

fn append_crash_note(detail: &str) {
    let Ok(dir) = paiku_host::paiku_config::config_dir() else {
        return;
    };
    let path = dir.join("paiku-crash.log");
    let line = format!(
        "{} {detail}\n",
        chrono::Utc::now().to_rfc3339()
    );
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = f.write_all(line.as_bytes());
    }
}

/// Depth of AppDelegate local-monitor → forward_key. Host keyDown/Up/Flags
/// must no-op while >0 so monitor + responder never double-fire (desktop).
static KEY_MONITOR_DEPTH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn key_monitor_owns_event() -> bool {
    KEY_MONITOR_DEPTH.load(Ordering::Acquire) > 0
}

/// Call around monitor → Ghostty/TermView forward (one path only).
pub fn with_key_monitor_forward<R>(f: impl FnOnce() -> R) -> R {
    KEY_MONITOR_DEPTH.fetch_add(1, Ordering::AcqRel);
    let out = f();
    KEY_MONITOR_DEPTH.fetch_sub(1, Ordering::AcqRel);
    out
}

/// Hold CString until the next complete so Ghostty can copy after we return
/// (dangling `as_ptr` → UAF → abort class). Serialize overlapping completes.
static CLIPBOARD_HOLD: Mutex<Option<CString>> = Mutex::new(None);
static CLIPBOARD_COMPLETE_LOCK: Mutex<()> = Mutex::new(());

fn complete_clipboard_request(surface: *mut c_void, text: Option<String>, state: *mut c_void, ok: bool) {
    let _gate = CLIPBOARD_COMPLETE_LOCK.lock();
    if surface.is_null() {
        eprintln!("paiku ghostty step=clipboard_complete reason=null_surface ok={ok}");
        append_crash_note("step=clipboard_complete reason=null_surface");
        return;
    }
    let ptr = if ok {
        let cleaned = text.unwrap_or_default().replace('\0', "");
        match CString::new(cleaned) {
            Ok(c) => {
                let p = c.as_ptr();
                *CLIPBOARD_HOLD.lock() = Some(c);
                p
            }
            Err(_) => {
                eprintln!("paiku ghostty step=clipboard_complete reason=cstring_fail");
                append_crash_note("step=clipboard_complete reason=cstring_fail");
                // Still complete as deny — never leave Ghostty waiting.
                unsafe {
                    ghostty_sys::ghostty_surface_complete_clipboard_request(
                        surface,
                        ptr::null(),
                        state,
                        false,
                    );
                }
                return;
            }
        }
    } else {
        ptr::null()
    };
    unsafe {
        ghostty_sys::ghostty_surface_complete_clipboard_request(surface, ptr, state, ok);
    }
}

/// Ghostty aborts when clipboard is requested without these callbacks (Cmd+V /
/// selection write on mouse). Desktop registers them; native must too (P0 click).
/// Never show NSAlert here — OSC52/tick reentrancy + modal aborts libghostty.
unsafe extern "C" fn read_clipboard_cb(
    _userdata: *mut c_void,
    _loc: ghostty_sys::ghostty_clipboard_e,
    state: *mut c_void,
) -> bool {
    let surface = ACTIVE_SURFACE.load(Ordering::Acquire);
    if surface.is_null() {
        eprintln!("paiku ghostty step=read_clipboard reason=null_active_surface");
        append_crash_note("step=read_clipboard reason=null_active_surface");
        return false;
    }
    if !clipboard_allows_paste_hot() {
        complete_clipboard_request(surface, None, state, false);
        return true;
    }
    let text = paiku_host::clipboard::read_text().unwrap_or_default();
    complete_clipboard_request(surface, Some(text), state, true);
    true
}

unsafe extern "C" fn confirm_read_clipboard_cb(
    _userdata: *mut c_void,
    str_ptr: *const std::os::raw::c_char,
    state: *mut c_void,
    _request: ghostty_sys::ghostty_clipboard_request_e,
) {
    let surface = ACTIVE_SURFACE.load(Ordering::Acquire);
    if surface.is_null() {
        eprintln!("paiku ghostty step=confirm_read_clipboard reason=null_active_surface");
        append_crash_note("step=confirm_read_clipboard reason=null_active_surface");
        return;
    }
    if !clipboard_allows_paste_hot() {
        complete_clipboard_request(surface, None, state, false);
        return;
    }
    let text = if str_ptr.is_null() {
        paiku_host::clipboard::read_text().unwrap_or_default()
    } else {
        unsafe { CStr::from_ptr(str_ptr) }
            .to_string_lossy()
            .into_owned()
    };
    complete_clipboard_request(surface, Some(text), state, true);
}

unsafe extern "C" fn write_clipboard_cb(
    _userdata: *mut c_void,
    _loc: ghostty_sys::ghostty_clipboard_e,
    content: *const ghostty_sys::ghostty_clipboard_content_s,
    len: usize,
    _confirm: bool,
) {
    if content.is_null() || len == 0 {
        return;
    }
    let items = unsafe { std::slice::from_raw_parts(content, len) };
    for item in items {
        if item.data.is_null() {
            continue;
        }
        let text = unsafe { CStr::from_ptr(item.data) }
            .to_string_lossy()
            .into_owned();
        if !text.is_empty() {
            let _ = paiku_host::clipboard::write_text(text);
            break;
        }
    }
}

unsafe extern "C" fn close_surface_cb(_userdata: *mut c_void, _process_alive: bool) {}

fn nsobject_to_string(obj: &AnyObject) -> String {
    if let Some(s) = obj.downcast_ref::<NSString>() {
        return s.to_string();
    }
    String::new()
}

fn ghostty_key_text(event: &NSEvent) -> Option<CString> {
    let chars = event.characters()?.to_string();
    if chars.is_empty() {
        return None;
    }
    if chars.chars().count() == 1 {
        let c = chars.chars().next().unwrap() as u32;
        if c < 0x20 {
            let flags = event.modifierFlags() - NSEventModifierFlags::Control;
            let stripped = event
                .charactersByApplyingModifiers(flags)
                .map(|s| s.to_string())
                .unwrap_or_default();
            if stripped.is_empty() {
                return None;
            }
            return CString::new(stripped).ok();
        }
        if (0xF700..=0xF8FF).contains(&c) {
            return None;
        }
    }
    CString::new(chars).ok()
}

fn is_functional_keycode(code: u16) -> bool {
    matches!(
        code,
        0x24 | 0x30 | 0x33 | 0x75 | 0x35 | 0x4C | 0x7B | 0x7C | 0x7D | 0x7E | 0x73 | 0x77 | 0x74
            | 0x79
    )
}

fn key_text_should_attach(utf8: &[u8]) -> bool {
    !utf8.is_empty() && utf8[0] >= 0x20 && utf8[0] != 0x7F
}

fn consumed_mods_from_translation(translation: u32) -> u32 {
    translation
        & !(ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_CTRL
            | ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_SUPER
            | ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_CTRL_RIGHT
            | ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_SUPER_RIGHT)
}

fn paste_payload(text: &str, bracketed: bool) -> String {
    let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        format!("\u{1b}[200~{normalized}\u{1b}[201~")
    } else {
        normalized
    }
}

/// User Cmd+V path — may show ask modal (not on Ghostty OSC/tick callbacks).
fn clipboard_allows_paste() -> bool {
    let mode = paiku_host::terminal_prefs::load_prefs().clipboard_access;
    match mode.as_str() {
        "deny" => false,
        "allow" => true,
        _ => {
            let Some(mtm) = MainThreadMarker::new() else {
                return false;
            };
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&NSString::from_str("Paste from clipboard?"));
            alert.setInformativeText(&NSString::from_str(
                "Paiku wants to paste clipboard text into the terminal.",
            ));
            alert.addButtonWithTitle(&NSString::from_str("Paste"));
            alert.addButtonWithTitle(&NSString::from_str("Cancel"));
            // NSAlertFirstButtonReturn == 1000
            alert.runModal() == 1000
        }
    }
}

/// Ghostty clipboard callbacks / OSC52 — never NSAlert (modal on tick → abort).
/// `ask` treated as deny + log; user can Allow in Prefs or Cmd+V (prompted).
fn clipboard_allows_paste_hot() -> bool {
    let mode = paiku_host::terminal_prefs::load_prefs().clipboard_access;
    match mode.as_str() {
        "allow" => true,
        "deny" => {
            eprintln!("paiku ghostty step=clipboard_hot reason=deny");
            false
        }
        _ => {
            eprintln!("paiku ghostty step=clipboard_hot reason=ask_suppressed_no_modal");
            append_crash_note("step=clipboard_hot reason=ask_suppressed_no_modal");
            false
        }
    }
}

fn ghostty_mods(flags: NSEventModifierFlags) -> ghostty_sys::ghostty_input_mods_e {
    let mut mods: u32 = ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_NONE;
    if flags.contains(NSEventModifierFlags::Shift) {
        mods |= ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_SHIFT;
    }
    if flags.contains(NSEventModifierFlags::Control) {
        mods |= ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_CTRL;
    }
    if flags.contains(NSEventModifierFlags::Option) {
        mods |= ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_ALT;
    }
    if flags.contains(NSEventModifierFlags::Command) {
        mods |= ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_SUPER;
    }
    if flags.contains(NSEventModifierFlags::CapsLock) {
        mods |= ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_CAPS;
    }
    mods
}

struct Pane {
    host: Retained<GhosttyHostView>,
    surface: ghostty_ffi::ghostty_surface_t,
}

pub struct GhosttyPanes {
    app: Mutex<Option<ghostty_ffi::ghostty_app_t>>,
    /// Ghostty app retains config pointers — keep the initial config alive for process life.
    #[allow(dead_code)]
    app_cfg: Mutex<Option<ghostty_ffi::ghostty_config_t>>,
    panes: Mutex<HashMap<String, Pane>>,
    active: Mutex<Option<String>>,
}

static GHOSTTY_APP: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
/// Active surface for Ghostty clipboard complete callbacks (desktop parity).
static ACTIVE_SURFACE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static TICK_PENDING: AtomicBool = AtomicBool::new(false);
static TICK_SCHEDULED: AtomicBool = AtomicBool::new(false);

unsafe extern "C" fn wakeup_cb(_userdata: *mut c_void) {
    TICK_PENDING.store(true, Ordering::Release);
    schedule_tick_drain();
}

fn schedule_tick_drain() {
    if TICK_SCHEDULED.swap(true, Ordering::AcqRel) {
        return;
    }
    DispatchQueue::main().exec_async(|| {
        drain_ghostty_ticks();
    });
}

fn drain_ghostty_ticks() {
    loop {
        while TICK_PENDING.swap(false, Ordering::AcqRel) {
            let app = GHOSTTY_APP.load(Ordering::Acquire);
            if !app.is_null() {
                unsafe { ghostty_ffi::app_tick(app as ghostty_ffi::ghostty_app_t) };
            }
        }
        TICK_SCHEDULED.store(false, Ordering::Release);
        if TICK_PENDING.load(Ordering::Acquire) && !TICK_SCHEDULED.swap(true, Ordering::AcqRel) {
            continue;
        }
        break;
    }
}

unsafe extern "C" fn action_cb(
    _app: ghostty_sys::ghostty_app_t,
    target: ghostty_sys::ghostty_target_s,
    action: ghostty_sys::ghostty_action_s,
) -> bool {
    if action.tag == ghostty_sys::ghostty_action_tag_e_GHOSTTY_ACTION_RENDER
        && target.tag == ghostty_sys::ghostty_target_tag_e_GHOSTTY_TARGET_SURFACE
    {
        let surface = unsafe { target.target.surface };
        if !surface.is_null() {
            unsafe { ghostty_sys::ghostty_surface_draw(surface) };
            return true;
        }
        return false;
    }
    if action.tag == ghostty_sys::ghostty_action_tag_e_GHOSTTY_ACTION_OPEN_URL {
        let open = unsafe { action.action.open_url };
        if open.url.is_null() || open.len == 0 {
            return false;
        }
        let bytes = unsafe { std::slice::from_raw_parts(open.url as *const u8, open.len) };
        let Ok(url) = std::str::from_utf8(bytes) else {
            return false;
        };
        let url = url.trim();
        if url.is_empty() {
            return false;
        }
        let _ = std::process::Command::new("open").arg(url).spawn();
        return true;
    }
    false
}

fn kick_surface_paint(surface: ghostty_ffi::ghostty_surface_t) {
    if surface.is_null() {
        return;
    }
    unsafe {
        ghostty_ffi::surface_refresh(surface);
        ghostty_sys::ghostty_surface_draw(surface);
    }
    let app = GHOSTTY_APP.load(Ordering::Acquire);
    if !app.is_null() {
        unsafe {
            ghostty_ffi::app_tick(app as ghostty_ffi::ghostty_app_t);
        }
    }
}

impl GhosttyPanes {
    pub fn new() -> Self {
        Self {
            app: Mutex::new(None),
            app_cfg: Mutex::new(None),
            panes: Mutex::new(HashMap::new()),
            active: Mutex::new(None),
        }
    }

    fn ensure_app(&self) -> Result<ghostty_ffi::ghostty_app_t, String> {
        let mut slot = self.app.lock();
        if let Some(app) = *slot {
            return Ok(app);
        }
        static INIT: Once = Once::new();
        let mut init_err: Option<String> = None;
        INIT.call_once(|| {
            if let Err(e) = ghostty_ffi::init() {
                init_err = Some(e);
            }
        });
        if let Some(e) = init_err {
            return Err(e);
        }
        unsafe {
            let cfg = ghostty_ffi::config_new();
            ghostty_ffi::config_finalize(cfg);
            let runtime = ghostty_sys::ghostty_runtime_config_s {
                userdata: ptr::null_mut(),
                // Selection clipboard + write cb: mouse select/copy must not abort
                // when Ghostty requests clipboard (same as apps/desktop).
                supports_selection_clipboard: true,
                wakeup_cb: Some(wakeup_cb),
                action_cb: Some(action_cb),
                read_clipboard_cb: Some(read_clipboard_cb),
                confirm_read_clipboard_cb: Some(confirm_read_clipboard_cb),
                write_clipboard_cb: Some(write_clipboard_cb),
                close_surface_cb: Some(close_surface_cb),
            };
            let app = ghostty_ffi::app_new(&runtime, cfg);
            if app.is_null() {
                ghostty_ffi::config_free(cfg);
                return Err("ghostty_app_new failed".into());
            }
            // libghostty keeps borrowing the config after app_new — do NOT free it
            // (desktop `_leak_cfg` pattern; freeing caused surface_new → null).
            *self.app_cfg.lock() = Some(cfg);
            GHOSTTY_APP.store(app as *mut c_void, Ordering::Release);
            *slot = Some(app);
            Ok(app)
        }
    }

    /// Convert panes-local bounds into window content-view coordinates and attach
    /// the Metal host there. Nested workbench parents make `ghostty_surface_new`
    /// return null on this GhosttyKit (same finding as desktop workbench).
    fn content_frame_for_parent(parent: &NSView) -> Result<(Retained<NSView>, NSRect), String> {
        let Some(window) = parent.window() else {
            return Err("ghostty_deferred: parent has no NSWindow yet".into());
        };
        let Some(content) = window.contentView() else {
            return Err("ghostty_deferred: window has no content view".into());
        };
        let frame = parent.convertRect_toView(parent.bounds(), Some(&content));
        if frame.size.width < 2.0 || frame.size.height < 2.0 {
            return Err(format!(
                "ghostty_deferred: content frame too small ({:.1}x{:.1})",
                frame.size.width, frame.size.height
            ));
        }
        Ok((content, frame))
    }

    pub fn show_in_parent(
        &self,
        mtm: MainThreadMarker,
        session_id: &str,
        parent: &NSView,
        cwd: &str,
    ) -> Result<(), String> {
        let (content, frame) = Self::content_frame_for_parent(parent)?;
        let Some(window) = parent.window() else {
            return Err("ghostty_deferred: parent has no NSWindow yet".into());
        };
        let app = self.ensure_app().map_err(|e| {
            log_ghostty_failure("app_new", &e, cwd, frame, None);
            e
        })?;
        let scale = window.backingScaleFactor().max(1.0);
        let mut panes = self.panes.lock();

        if !panes.contains_key(session_id) {
            let host = GhosttyHostView::create(mtm);
            // Attach to window content view (content-local frame of panes). Nested
            // workbench parents make Metal surface_new return null on this kit.
            host.ns().setWantsLayer(true);
            host.ns().setFrame(frame);
            content.addSubview(host.ns());
            host.ns().setNeedsLayout(true);
            host.ns().layoutSubtreeIfNeeded();
            let nsview_ptr = host.ns() as *const NSView as *mut c_void;
            let shell = resolve_shell();
            let shell_c = CString::new(shell.to_string_lossy().as_ref()).ok();
            let cwd_c = if cwd.is_empty() {
                None
            } else {
                CString::new(cwd).ok()
            };
            let term_k = CString::new("TERM").unwrap();
            let term_v = CString::new("xterm-256color").unwrap();
            let color_k = CString::new("COLORTERM").unwrap();
            let color_v = CString::new("truecolor").unwrap();
            // Propagate tab id so agent hooks can associate sessions (FR2).
            let tab_k = CString::new("PAIKU_TAB_ID").unwrap();
            let tab_v = CString::new(session_id).unwrap_or_default();
            let mut env = [
                ghostty_sys::ghostty_env_var_s {
                    key: term_k.as_ptr(),
                    value: term_v.as_ptr(),
                },
                ghostty_sys::ghostty_env_var_s {
                    key: color_k.as_ptr(),
                    value: color_v.as_ptr(),
                },
                ghostty_sys::ghostty_env_var_s {
                    key: tab_k.as_ptr(),
                    value: tab_v.as_ptr(),
                },
            ];
            let surface = unsafe {
                let mut surface_cfg = ghostty_ffi::surface_config_new();
                surface_cfg.platform_tag = ghostty_sys::ghostty_platform_e_GHOSTTY_PLATFORM_MACOS;
                surface_cfg.platform = ghostty_sys::ghostty_platform_u {
                    macos: ghostty_sys::ghostty_platform_macos_s {
                        nsview: nsview_ptr,
                    },
                };
                surface_cfg.userdata = nsview_ptr;
                surface_cfg.scale_factor = scale;
                surface_cfg.font_size = 14.0;
                surface_cfg.working_directory = cwd_c
                    .as_ref()
                    .map(|c| c.as_ptr())
                    .unwrap_or(ptr::null());
                // Null `command` caused surface_new → null on this GhosttyKit after
                // workbench cutover (desktop found the same); always pass $SHELL.
                surface_cfg.command = shell_c
                    .as_ref()
                    .map(|c| c.as_ptr())
                    .unwrap_or(ptr::null());
                surface_cfg.env_vars = env.as_mut_ptr();
                surface_cfg.env_var_count = env.len();
                surface_cfg.initial_input = ptr::null();
                surface_cfg.wait_after_command = false;
                surface_cfg.context =
                    ghostty_sys::ghostty_surface_context_e_GHOSTTY_SURFACE_CONTEXT_WINDOW;
                ghostty_ffi::surface_new(app, &surface_cfg)
            };
            // Keep CStrings alive through surface_new.
            drop((cwd_c, shell_c, term_k, term_v, color_k, color_v, tab_k, tab_v));
            if surface.is_null() {
                host.ns().removeFromSuperview();
                let detail = format!(
                    "ghostty_surface_new failed (step=surface_new, shell={}, cwd={}, frame={:.0}x{:.0}, scale={scale:.2}, nsview={nsview_ptr:?}, attach=content_view)",
                    resolve_shell().display(),
                    if cwd.is_empty() { "(empty)" } else { cwd },
                    frame.size.width,
                    frame.size.height
                );
                log_ghostty_failure(
                    "surface_new",
                    &detail,
                    cwd,
                    frame,
                    Some(nsview_ptr),
                );
                return Err(detail);
            }
            host.ivars().surface.set(surface as *mut c_void);
            ACTIVE_SURFACE.store(surface as *mut c_void, Ordering::Release);
            let w_px = (frame.size.width * scale).max(1.0) as u32;
            let h_px = (frame.size.height * scale).max(1.0) as u32;
            unsafe {
                ghostty_ffi::surface_set_content_scale(surface, scale, scale);
                ghostty_ffi::surface_set_size(surface, w_px, h_px);
                ghostty_ffi::surface_set_occlusion(surface, false);
                ghostty_ffi::surface_set_focus(surface, true);
                ghostty_ffi::app_tick(app);
            }
            kick_surface_paint(surface);
            host.claim_focus();
            panes.insert(session_id.to_string(), Pane { host, surface });
            eprintln!(
                "ghostty surface ok session={session_id} size={w_px}x{h_px} scale={scale:.2} shell={} attach=content_view",
                resolve_shell().display()
            );
        } else if let Some(pane) = panes.get(session_id) {
            let w_px = (frame.size.width * scale).max(1.0) as u32;
            let h_px = (frame.size.height * scale).max(1.0) as u32;
            // Keep host on content view above chrome after layout rebuilds.
            let needs_reattach = unsafe {
                pane.host.ns().superview().as_deref() != Some(content.as_ref())
            };
            if needs_reattach {
                content.addSubview(pane.host.ns());
            }
            pane.host.ns().setFrame(frame);
            pane.host.ns().setHidden(false);
            ACTIVE_SURFACE.store(pane.surface as *mut c_void, Ordering::Release);
            unsafe {
                ghostty_ffi::surface_set_content_scale(pane.surface, scale, scale);
                ghostty_ffi::surface_set_size(pane.surface, w_px, h_px);
                ghostty_ffi::surface_set_occlusion(pane.surface, false);
                ghostty_ffi::surface_set_focus(pane.surface, true);
            }
            kick_surface_paint(pane.surface);
            pane.host.claim_focus();
        }

        for (id, pane) in panes.iter() {
            pane.host.ns().setHidden(id != session_id);
        }
        *self.active.lock() = Some(session_id.to_string());
        TICK_PENDING.store(true, Ordering::Release);
        schedule_tick_drain();
        Ok(())
    }

    pub fn has_surface(&self, session_id: &str) -> bool {
        self.panes.lock().contains_key(session_id)
    }

    pub fn focus_active(&self) {
        let active = self.active.lock().clone();
        let Some(id) = active else {
            return;
        };
        let panes = self.panes.lock();
        if let Some(pane) = panes.get(&id) {
            if !pane.host.ns().isHidden() {
                pane.host.claim_focus();
            }
        }
    }

    pub fn active_host_ptr(&self) -> Option<*const c_void> {
        let active = self.active.lock().clone()?;
        let panes = self.panes.lock();
        let pane = panes.get(&active)?;
        if pane.host.ns().isHidden() {
            return None;
        }
        Some(Retained::as_ptr(&pane.host) as *const c_void)
    }

    pub fn forward_key_down(&self, event: &NSEvent) -> bool {
        self.forward_key_event(event)
    }

    /// Desktop parity: KeyDown | KeyUp | FlagsChanged via one monitor path.
    pub fn forward_key_event(&self, event: &NSEvent) -> bool {
        let Some(id) = self.active.lock().clone() else {
            return false;
        };
        let panes = self.panes.lock();
        let Some(pane) = panes.get(&id) else {
            return false;
        };
        if pane.host.ns().isHidden() {
            return false;
        }
        // Keep ACTIVE_SURFACE fresh for clipboard complete after tab switches.
        let surface = pane.host.ivars().surface.get();
        if !surface.is_null() {
            ACTIVE_SURFACE.store(surface, Ordering::Release);
        }
        match event.r#type() {
            NSEventType::KeyDown => {
                pane.host.claim_focus();
                pane.host.handle_key_down(event);
            }
            NSEventType::KeyUp => {
                let _ = pane.host.send_key(
                    event,
                    ghostty_sys::ghostty_input_action_e_GHOSTTY_ACTION_RELEASE,
                );
            }
            NSEventType::FlagsChanged => {
                pane.host.handle_flags_changed(event);
            }
            _ => return false,
        }
        true
    }

    pub fn hide_all(&self) {
        let panes = self.panes.lock();
        for pane in panes.values() {
            unsafe {
                pane.host.ns().setHidden(true);
            }
        }
    }

    pub fn layout_active(&self, parent: &NSView) {
        let active = self.active.lock().clone();
        let Some(id) = active else {
            return;
        };
        let Ok((content, frame)) = Self::content_frame_for_parent(parent) else {
            return;
        };
        let scale = parent
            .window()
            .map(|w| w.backingScaleFactor())
            .unwrap_or(2.0)
            .max(1.0);
        let panes = self.panes.lock();
        let Some(pane) = panes.get(&id) else {
            return;
        };
        let needs_reattach = unsafe {
            pane.host.ns().superview().as_deref() != Some(content.as_ref())
        };
        if needs_reattach {
            content.addSubview(pane.host.ns());
        }
        pane.host.ns().setFrame(frame);
        let w_px = (frame.size.width * scale).max(1.0) as u32;
        let h_px = (frame.size.height * scale).max(1.0) as u32;
        unsafe {
            ghostty_ffi::surface_set_content_scale(pane.surface, scale, scale);
            ghostty_ffi::surface_set_size(pane.surface, w_px, h_px);
        }
        kick_surface_paint(pane.surface);
        TICK_PENDING.store(true, Ordering::Release);
        schedule_tick_drain();
    }

    pub fn inject_text(&self, session_id: &str, text: &str) -> bool {
        let panes = self.panes.lock();
        self.inject_text_locked(&panes, session_id, text)
    }

    fn inject_text_locked(
        &self,
        panes: &HashMap<String, Pane>,
        session_id: &str,
        text: &str,
    ) -> bool {
        let Some(pane) = panes.get(session_id) else {
            return false;
        };
        let cleaned = text.replace('\0', "");
        if cleaned.is_empty() {
            return false;
        }
        let Ok(c) = CString::new(cleaned.as_str()) else {
            return false;
        };
        unsafe {
            ghostty_ffi::surface_text(pane.surface, c.as_ptr(), cleaned.len());
        }
        TICK_PENDING.store(true, Ordering::Release);
        schedule_tick_drain();
        true
    }

    pub fn remove(&self, session_id: &str) {
        if self.active.lock().as_deref() == Some(session_id) {
            *self.active.lock() = None;
        }
        if let Some(pane) = self.panes.lock().remove(session_id) {
            let surface = pane.surface;
            pane.host.ivars().surface.set(ptr::null_mut());
            if ACTIVE_SURFACE.load(Ordering::Acquire) == surface as *mut c_void {
                ACTIVE_SURFACE.store(ptr::null_mut(), Ordering::Release);
            }
            unsafe {
                if pane.host.is_first_responder() {
                    if let Some(w) = pane.host.ns().window() {
                        let _ = w.makeFirstResponder(None);
                    }
                }
                pane.host.ns().removeFromSuperview();
                if !surface.is_null() {
                    ghostty_ffi::surface_free(surface);
                }
            }
        }
    }

    /// Apply terminal theme colors via a Ghostty config snippet + surface update.
    pub fn apply_theme_colors(&self, background: &str, foreground: &str, cursor: &str, dark: bool) {
        let Ok(dir) = paiku_host::paiku_config::config_dir() else {
            return;
        };
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("ghostty-theme.conf");
        let body = format!(
            "background = {background}\nforeground = {foreground}\ncursor-color = {cursor}\n"
        );
        if std::fs::write(&path, body).is_err() {
            return;
        }
        let Ok(c_path) = CString::new(path.to_string_lossy().as_bytes()) else {
            return;
        };
        let app = match self.ensure_app() {
            Ok(a) => a,
            Err(_) => return,
        };
        unsafe {
            let cfg = ghostty_ffi::config_new();
            ghostty_ffi::config_load_file(cfg, &c_path);
            ghostty_ffi::config_finalize(cfg);
            ghostty_ffi::app_set_color_scheme(app, dark);
            ghostty_ffi::app_update_config(app, cfg);
            for pane in self.panes.lock().values() {
                ghostty_ffi::surface_update_config(pane.surface, cfg);
                kick_surface_paint(pane.surface);
            }
            // Keep the active config alive while Ghostty borrows it; free the prior one.
            let prev = self.app_cfg.lock().replace(cfg);
            if let Some(old_cfg) = prev {
                if !old_cfg.is_null() {
                    ghostty_ffi::config_free(old_cfg);
                }
            }
        }
        TICK_PENDING.store(true, Ordering::Release);
        schedule_tick_drain();
    }
}

/// Prefer `$SHELL` when it points at a real binary; else `/bin/zsh`.
pub fn resolve_shell() -> PathBuf {
    std::env::var_os("SHELL")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("/bin/zsh"))
}

pub fn is_deferred_ghostty_error(err: &str) -> bool {
    err.starts_with("ghostty_deferred:")
}

fn log_ghostty_failure(
    step: &str,
    detail: &str,
    cwd: &str,
    bounds: NSRect,
    nsview: Option<*mut c_void>,
) {
    let theme = paiku_host::paiku_config::config_dir()
        .ok()
        .map(|d| d.join("ghostty-theme.conf"))
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "(no config dir)".into());
    let ue_hint = std::process::Command::new("ps")
        .args(["-axo", "stat,command"])
        .output()
        .ok()
        .and_then(|o| {
            let text = String::from_utf8_lossy(&o.stdout);
            let ue = text
                .lines()
                .filter(|l| l.contains("UE") && (l.contains("Paiku") || l.contains("paiku") || l.contains("personal-os")))
                .count();
            (ue > 0).then(|| format!(" ue_zombie_procs={ue} (reboot may be required to free Metal)"))
        })
        .unwrap_or_default();
    let line = format!(
        "ghostty fail step={step} detail={detail} cwd={} bounds={:.1}x{:.1} nsview={nsview:?} theme_conf={theme}{ue_hint}",
        if cwd.is_empty() { "(empty)" } else { cwd },
        bounds.size.width,
        bounds.size.height,
    );
    eprintln!("{line}");
    let path = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join(".paiku")
        .join("paiku-crash.log");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let stamped = format!(
        "{} {line}\n",
        chrono::Utc::now().to_rfc3339().replace('\n', " ")
    );
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut f| f.write_all(stamped.as_bytes()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_shell_points_at_existing_binary() {
        let shell = resolve_shell();
        assert!(shell.is_file(), "shell missing: {}", shell.display());
    }

    #[test]
    fn deferred_errors_are_classified() {
        assert!(is_deferred_ghostty_error(
            "ghostty_deferred: parent has no NSWindow yet"
        ));
        assert!(!is_deferred_ghostty_error(
            "ghostty_surface_new failed (step=surface_new)"
        ));
    }
}
