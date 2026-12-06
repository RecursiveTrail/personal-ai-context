//! GhosttyKit Metal terminal host over the WKWebView pane (macOS).
//!
//! Ghostty owns the child shell and GPU grid. Paiku owns framing, tab
//! switching (one surface per session), theme font size, overlay hide,
//! and injecting text (paste / agent write) into the focused surface.

use crate::ghostty_ffi;
use crate::ghostty_sys;
use crate::terminal_surface::{parse_hex, view_frame, SurfaceBounds};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchTime};
use std::time::Duration;
use objc2::rc::Retained;
use objc2::{AnyThread, DefinedClass, MainThreadOnly};
use objc2::runtime::{AnyObject, Sel};
use objc2_app_kit::{
    NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSTrackingArea, NSTrackingAreaOptions,
};
use objc2_foundation::{NSArray, NSAttributedString, NSPoint, NSRange, NSRect, NSString, NSUInteger};
use parking_lot::Mutex;
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::{c_void, CString};
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::Once;
use tauri::WebviewWindow;

static INIT: Once = Once::new();
static GHOSTTY_APP: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static INIT_ERROR: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
/// Visible Ghostty host that should receive keys (not WKWebView / JS).
static ACTIVE_KEY_HOST: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
/// Active surface for clipboard complete callbacks.
static ACTIVE_SURFACE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static KEY_MONITOR: Once = Once::new();

struct HostIvars {
    surface: Cell<*mut c_void>,
}

enum ArmMode {
    /// Restore ACTIVE_KEY_HOST only; claim focus if we were previously unarmed.
    PointerOnly,
    /// makeFirstResponder + Ghostty surface focus (click / tab show).
    ClaimFocus,
}

objc2::define_class!(
    #[unsafe(super(objc2_app_kit::NSView))]
    #[thread_kind = MainThreadOnly]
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
        fn accepts_first_mouse(&self, _event: &objc2_app_kit::NSEvent) -> bool {
            true
        }

        /// Keep hits on this host (not a Metal sublayer/view) so focus + keys arm.
        #[unsafe(method(hitTest:))]
        fn hit_test(
            &self,
            point: objc2_foundation::NSPoint,
        ) -> *mut objc2_app_kit::NSView {
            let ns = self.ns();
            if ns.isHidden() {
                return ptr::null_mut();
            }
            let f = ns.frame();
            let inside = point.x >= f.origin.x
                && point.y >= f.origin.y
                && point.x < f.origin.x + f.size.width
                && point.y < f.origin.y + f.size.height;
            if !inside {
                return ptr::null_mut();
            }
            ns as *const _ as *mut objc2_app_kit::NSView
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &objc2_app_kit::NSEvent) {
            arm_key_host(self, ArmMode::ClaimFocus);
            self.focus_and_mouse(event, true);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &objc2_app_kit::NSEvent) {
            self.focus_and_mouse(event, false);
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &objc2_app_kit::NSEvent) {
            self.claim_focus();
            self.send_mouse_pos(event);
            self.send_mouse_button(
                event,
                ghostty_sys::ghostty_input_mouse_state_e_GHOSTTY_MOUSE_PRESS,
                ghostty_sys::ghostty_input_mouse_button_e_GHOSTTY_MOUSE_RIGHT,
            );
        }

        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, event: &objc2_app_kit::NSEvent) {
            self.send_mouse_pos(event);
            self.send_mouse_button(
                event,
                ghostty_sys::ghostty_input_mouse_state_e_GHOSTTY_MOUSE_RELEASE,
                ghostty_sys::ghostty_input_mouse_button_e_GHOSTTY_MOUSE_RIGHT,
            );
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &objc2_app_kit::NSEvent) {
            self.send_mouse_pos(event);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &objc2_app_kit::NSEvent) {
            self.send_mouse_pos(event);
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &objc2_app_kit::NSEvent) {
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
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &objc2_app_kit::NSEvent) {
            self.handle_key_down(event);
        }

        #[unsafe(method(keyUp:))]
        fn key_up(&self, event: &objc2_app_kit::NSEvent) {
            let _ = self.send_key(
                event,
                ghostty_sys::ghostty_input_action_e_GHOSTTY_ACTION_RELEASE,
            );
        }

        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &objc2_app_kit::NSEvent) {
            self.handle_flags_changed(event);
        }

        // --- Minimal NSTextInputClient (IME / pasteboard); typing uses surface_key ---

        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text_replacement_range(&self, string: &AnyObject, _replacement: NSRange) {
            // Outside a keyDown (e.g. Edit ▸ Paste), Ghostty uses sendText.
            // Never treat per-keystroke typing as paste — that path is surface_key.
            let text = nsobject_to_string(string);
            if !text.is_empty() {
                self.inject_plain(&text);
            }
        }

        #[unsafe(method(doCommandBySelector:))]
        fn do_command_by_selector(&self, _selector: Sel) {
            // Swallow so AppKit does not NSBeep.
        }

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
                location: NSUInteger::MAX / 2, // NSNotFound-ish; empty marked range
                length: 0,
            }
        }

        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            false
        }

        #[unsafe(method(attributedSubstringForProposedRange:actualRange:))]
        fn attributed_substring_for_proposed_range(
            &self,
            _range: NSRange,
            _actual: *mut NSRange,
        ) -> *mut NSAttributedString {
            ptr::null_mut()
        }

        #[unsafe(method(validAttributesForMarkedText))]
        fn valid_attributes_for_marked_text(&self) -> *mut NSArray {
            // Empty immutable array; leaked once is fine for process lifetime.
            static ONCE: Once = Once::new();
            static mut ARR: *mut NSArray = ptr::null_mut();
            ONCE.call_once(|| {
                let empty: Retained<NSArray> = NSArray::new();
                unsafe {
                    ARR = Retained::into_raw(empty);
                }
            });
            unsafe { ARR }
        }

        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn first_rect_for_character_range(
            &self,
            _range: NSRange,
            _actual: *mut NSRange,
        ) -> NSRect {
            let frame = self.ns().window()
                .map(|w| w.convertRectToScreen(self.ns().convertRect_toView(self.ns().bounds(), None)))
                .unwrap_or(NSRect::new(NSPoint::new(0.0, 0.0), objc2_foundation::NSSize::new(0.0, 0.0)));
            // Caret approx: bottom-left of the host.
            NSRect::new(frame.origin, objc2_foundation::NSSize::new(1.0, 1.0))
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index_for_point(&self, _point: NSPoint) -> NSUInteger {
            0
        }
    }
);

impl GhosttyHostView {
    fn ns(&self) -> &objc2_app_kit::NSView {
        unsafe { &*(self as *const Self as *const objc2_app_kit::NSView) }
    }

    fn create(mtm: objc2::MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(HostIvars {
            surface: Cell::new(ptr::null_mut()),
        });
        let frame = objc2_foundation::NSRect::new(
            objc2_foundation::NSPoint::new(0.0, 0.0),
            objc2_foundation::NSSize::new(0.0, 0.0),
        );
        let view: Retained<Self> =
            unsafe { objc2::msg_send![super(this), initWithFrame: frame] };
        unsafe {
            let opts = NSTrackingAreaOptions::MouseMoved
                | NSTrackingAreaOptions::ActiveInKeyWindow
                | NSTrackingAreaOptions::InVisibleRect
                | NSTrackingAreaOptions::EnabledDuringMouseDrag;
            let area = NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                objc2_foundation::NSRect::new(
                    objc2_foundation::NSPoint::new(0.0, 0.0),
                    objc2_foundation::NSSize::new(0.0, 0.0),
                ),
                opts,
                Some(view.ns()),
                None,
            );
            view.ns().addTrackingArea(&area);
        }
        view
    }

    fn claim_focus(&self) {
        if let Some(window) = self.ns().window() {
            let responder =
                unsafe { &*(self as *const Self as *const objc2_app_kit::NSResponder) };
            let _ = window.makeFirstResponder(Some(responder));
        }
        let app = GHOSTTY_APP.load(Ordering::Acquire);
        if !app.is_null() {
            unsafe {
                ghostty_sys::ghostty_app_set_focus(app, true);
            }
        }
        let surface = self.ivars().surface.get();
        if !surface.is_null() {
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

    /// Keyboard must use `ghostty_surface_key` (Ghostty `keyAction`), **not**
    /// `ghostty_surface_text`. Text is paste — bracketed paste eats Enter /
    /// Backspace. Mirror SurfaceView_AppKit: press/repeat + printable text on
    /// the key event; leave text null for C0 so the encoder emits `\r`/`\t`.
    fn handle_key_down(&self, event: &objc2_app_kit::NSEvent) {
        // Only reclaim focus when WKWebView stole it — never on every keystroke
        // (makeFirstResponder thrash previously killed typing).
        if !self.is_first_responder() {
            self.claim_focus();
        }
        let action = if event.isARepeat() {
            ghostty_sys::ghostty_input_action_e_GHOSTTY_ACTION_REPEAT
        } else {
            ghostty_sys::ghostty_input_action_e_GHOSTTY_ACTION_PRESS
        };
        let _ = self.send_key(event, action);
    }

    /// Match Ghostty `flagsChanged`: press if this modifier side is active,
    /// otherwise release. Always-PRESS left sticky mods / broken encoding.
    fn handle_flags_changed(&self, event: &objc2_app_kit::NSEvent) {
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
            // Right-side NX_DEVICER* masks from IOLLEvent.h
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
            // Match Ghostty.Surface.sendText: len is bytes without NUL.
            ghostty_sys::ghostty_surface_text(surface, c.as_ptr(), cleaned.len());
        }
        kick_surface_paint(surface);
    }

    fn focus_and_mouse(&self, event: &objc2_app_kit::NSEvent, press: bool) {
        self.claim_focus();
        // Position before button — Ghostty resolves OSC8 links using the
        // last mouse pin; button-then-pos clicked stale coordinates.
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
        event: &objc2_app_kit::NSEvent,
        state: ghostty_sys::ghostty_input_mouse_state_e,
        button: ghostty_sys::ghostty_input_mouse_button_e,
    ) {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return;
        }
        let mods = ghostty_mods(event.modifierFlags());
        unsafe {
            ghostty_sys::ghostty_surface_mouse_button(surface, state, button, mods);
        }
    }

    fn send_mouse_pos(&self, event: &objc2_app_kit::NSEvent) {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return;
        }
        let win_pt = event.locationInWindow();
        // AppKit view coords: (0,0) bottom-left. Ghostty expects top-left
        // (SurfaceView_AppKit: y = frame.height - pos.y).
        let local = self.ns().convertPoint_fromView(win_pt, None);
        let height = self.ns().bounds().size.height;
        let mods = ghostty_mods(event.modifierFlags());
        unsafe {
            ghostty_sys::ghostty_surface_mouse_pos(surface, local.x, height - local.y, mods);
        }
    }

    /// Mirror Ghostty `keyAction` + `NSEvent.ghosttyKeyEvent`.
    fn send_key(
        &self,
        event: &objc2_app_kit::NSEvent,
        action: ghostty_sys::ghostty_input_action_e,
    ) -> bool {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return false;
        }
        let flags = event.modifierFlags();
        let mods = ghostty_mods(flags);
        // option-as-alt filtered mods — used only to build consumed_mods /
        // characters, never as the event's `.mods` (Ghostty docs).
        let translation =
            unsafe { ghostty_sys::ghostty_surface_key_translation_mods(surface, mods) };
        // Ghostty: consumed = translationMods.subtracting([.control, .command])
        let consumed_mods = consumed_mods_from_translation(translation);

        let text_owned = ghostty_key_text(event);
        let unshifted = if matches!(
            event.r#type(),
            NSEventType::KeyDown | NSEventType::KeyUp
        ) {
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
        // Functional keys: never attach .text. Ghostty's encoder owns them
        // (Enter→\\r, Tab→\\t, Backspace→0x7F). Attaching DEL/C0 or any
        // printable on backspace makes the encoder take the wrong path
        // (paste-like / dead-key swallow) — Backspace must not insert.
        if !is_functional_keycode(event.keyCode()) {
            if let Some(ref c) = text_owned {
                if key_text_should_attach(c.as_bytes()) {
                    key.text = c.as_ptr();
                }
            }
        }
        let ok = unsafe { ghostty_sys::ghostty_surface_key(surface, key) };
        // Drain IO + honor RENDER so ZLE echo paints immediately (wakeup
        // alone previously left the grid frozen until the next resize).
        let app = GHOSTTY_APP.load(Ordering::Acquire);
        if !app.is_null() {
            unsafe {
                ghostty_ffi::app_tick(app);
            }
        }
        unsafe {
            ghostty_sys::ghostty_surface_draw(surface);
        }
        ok
    }
}

fn nsobject_to_string(obj: &AnyObject) -> String {
    if let Some(s) = obj.downcast_ref::<NSString>() {
        return s.to_string();
    }
    if let Some(attr) = obj.downcast_ref::<NSAttributedString>() {
        return attr.string().to_string();
    }
    String::new()
}

/// Mirror Ghostty `NSEvent.ghosttyCharacters` for `surface_key` `.text`.
///
/// - Single C0 (e.g. Ctrl+C → `\u{03}`, Enter → `\r`): return characters with
///   Control stripped so Ghostty's KeyEncoder maps ctrl bindings; keyAction
///   still drops text when the first UTF-8 byte is `< 0x20` (Enter/Tab stay null).
/// - PUA function keys: None.
/// - Otherwise: the event's characters (including DEL `\u{7F}` for Backspace).
fn ghostty_key_text(event: &objc2_app_kit::NSEvent) -> Option<CString> {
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

/// macOS virtual keycodes that must encode from the physical key, not `.text`.
/// (HIToolbox / Events.h: Return, Tab, Delete, ForwardDelete, Escape, …)
fn is_functional_keycode(code: u16) -> bool {
    matches!(
        code,
        0x24 | // kVK_Return
        0x30 | // kVK_Tab
        0x33 | // kVK_Delete (Backspace)
        0x75 | // kVK_ForwardDelete
        0x35 | // kVK_Escape
        0x4C | // kVK_ANSI_KeypadEnter
        0x7B | // kVK_LeftArrow
        0x7C | // kVK_RightArrow
        0x7D | // kVK_DownArrow
        0x7E | // kVK_UpArrow
        0x73 | // kVK_Home
        0x77 | // kVK_End
        0x74 | // kVK_PageUp
        0x79 // kVK_PageDown
    )
}

/// Attach rule for printable key `.text` (Ghostty `keyAction`, plus we
/// exclude DEL so Backspace cannot be mistaken for paste/plain text).
fn key_text_should_attach(utf8: &[u8]) -> bool {
    !utf8.is_empty() && utf8[0] >= 0x20 && utf8[0] != 0x7F
}

/// Pure helper for tests — Ghostty consumed_mods heuristic.
fn consumed_mods_from_translation(translation: u32) -> u32 {
    translation
        & !(ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_CTRL
            | ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_SUPER
            | ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_CTRL_RIGHT
            | ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_SUPER_RIGHT)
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

/// Intercept key events before WKWebView/JS when a Ghostty surface is visible.
///
/// Always handle + consume while a host is armed. Passing through when the host
/// "looks like" first responder still let WKWebView steal keys; handling in
/// both the monitor and `keyDown:` double-fired printable chars. One path only.
fn ensure_key_monitor() {
    KEY_MONITOR.call_once(|| {
        let mask = NSEventMask::KeyDown | NSEventMask::KeyUp | NSEventMask::FlagsChanged;
        let block = RcBlock::new(|event_ptr: NonNull<NSEvent>| -> *mut NSEvent {
            let host_ptr = ACTIVE_KEY_HOST.load(Ordering::Acquire);
            if host_ptr.is_null() {
                return event_ptr.as_ptr();
            }
            let host = unsafe { &*(host_ptr as *const GhosttyHostView) };
            if host.ns().isHidden() {
                return event_ptr.as_ptr();
            }
            let event = unsafe { event_ptr.as_ref() };
            let flags = event.modifierFlags();
            // Leave most ⌘ shortcuts for menus; forward copy/paste/select-all to Ghostty.
            if flags.contains(NSEventModifierFlags::Command)
                && !flags.contains(NSEventModifierFlags::Control)
            {
                let ch = event
                    .charactersIgnoringModifiers()
                    .map(|s| s.to_string().to_lowercase())
                    .unwrap_or_default();
                if !matches!(ch.as_str(), "c" | "v" | "a" | "x") {
                    return event_ptr.as_ptr();
                }
            }
            match event.r#type() {
                NSEventType::KeyDown => {
                    host.handle_key_down(event);
                    ptr::null_mut()
                }
                NSEventType::KeyUp => {
                    let _ = host.send_key(
                        event,
                        ghostty_sys::ghostty_input_action_e_GHOSTTY_ACTION_RELEASE,
                    );
                    ptr::null_mut()
                }
                NSEventType::FlagsChanged => {
                    host.handle_flags_changed(event);
                    ptr::null_mut()
                }
                _ => event_ptr.as_ptr(),
            }
        });
        unsafe {
            let _monitor = NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &block);
            // Keep block + monitor for process lifetime.
            std::mem::forget(block);
            std::mem::forget(_monitor);
        }
    });
}

fn arm_key_host(host: &GhosttyHostView, mode: ArmMode) {
    ensure_key_monitor();
    let ptr = host as *const GhosttyHostView as *mut c_void;
    let prev = ACTIVE_KEY_HOST.swap(ptr, Ordering::AcqRel);
    ACTIVE_SURFACE.store(host.ivars().surface.get(), Ordering::Release);
    match mode {
        // Bounds spam: keep the pointer armed. Claim focus only when we
        // were unarmed or the host lost first responder (never every rAF).
        ArmMode::PointerOnly => {
            if prev.is_null() || !host.is_first_responder() {
                host.claim_focus();
            }
        }
        ArmMode::ClaimFocus => host.claim_focus(),
    }
}

fn set_active_key_host(host: Option<&GhosttyHostView>) {
    match host {
        Some(h) => arm_key_host(h, ArmMode::ClaimFocus),
        None => {
            ACTIVE_KEY_HOST.store(ptr::null_mut(), Ordering::Release);
            ACTIVE_SURFACE.store(ptr::null_mut(), Ordering::Release);
        }
    }
}

fn scheme_for_background(hex: &str) -> ghostty_sys::ghostty_color_scheme_e {
    match parse_hex(hex) {
        Some([r, g, b]) => {
            let y = 0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b);
            if y >= 140.0 {
                ghostty_sys::ghostty_color_scheme_e_GHOSTTY_COLOR_SCHEME_LIGHT
            } else {
                ghostty_sys::ghostty_color_scheme_e_GHOSTTY_COLOR_SCHEME_DARK
            }
        }
        None => ghostty_sys::ghostty_color_scheme_e_GHOSTTY_COLOR_SCHEME_DARK,
    }
}

unsafe extern "C" fn wakeup_cb(_userdata: *mut c_void) {
    // Match Ghostty App.wakeup: every wakeup schedules a main-queue tick.
    // Coalescing dropped wakeups and froze the grid after the first paint
    // (prompt/echo only appeared after a resize forced another draw).
    DispatchQueue::main().exec_async(|| {
        let app = GHOSTTY_APP.load(Ordering::Acquire);
        if !app.is_null() {
            unsafe { ghostty_ffi::app_tick(app) };
        }
    });
}

unsafe extern "C" fn action_cb(
    _app: ghostty_sys::ghostty_app_t,
    target: ghostty_sys::ghostty_target_s,
    action: ghostty_sys::ghostty_action_s,
) -> bool {
    // Metal embedder must honor render: draw the IOSurface now.
    if action.tag == ghostty_sys::ghostty_action_tag_e_GHOSTTY_ACTION_RENDER
        && target.tag == ghostty_sys::ghostty_target_tag_e_GHOSTTY_TARGET_SURFACE
    {
        let surface = target.target.surface;
        if !surface.is_null() {
            ghostty_sys::ghostty_surface_draw(surface);
            return true;
        }
        return false;
    }

    // Hyperlinks (OSC 8) and path opens — without this, clicks do nothing.
    if action.tag == ghostty_sys::ghostty_action_tag_e_GHOSTTY_ACTION_OPEN_URL {
        let open = action.action.open_url;
        if open.url.is_null() || open.len == 0 {
            return false;
        }
        let bytes = std::slice::from_raw_parts(open.url as *const u8, open.len);
        let url = match std::str::from_utf8(bytes) {
            Ok(s) => s.trim(),
            Err(_) => return false,
        };
        if url.is_empty() {
            return false;
        }
        return open_ghostty_url(url, open.kind);
    }

    false
}

/// Open a Ghostty OPEN_URL action with the system handler (`open` on macOS).
fn open_ghostty_url(url: &str, kind: ghostty_sys::ghostty_action_open_url_kind_e) -> bool {
    let _ = kind; // text/html/unknown — default app is fine for V1
    // Reject obviously unsafe schemes; allow http(s), file, and bare paths.
    let lower = url.to_ascii_lowercase();
    let ok_scheme = lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("file:")
        || lower.starts_with('/')
        || lower.starts_with('~')
        || (!lower.contains(':') && !lower.contains("://"));
    if !ok_scheme {
        return false;
    }
    match std::process::Command::new("open")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(_) => true,
        Err(_) => false,
    }
}

/// Kick Ghostty's renderer after size/focus changes. IOSurface frames that
/// don't match the layer size are discarded — without a follow-up draw the
/// pane stays blank until the next resize.
fn kick_surface_paint(surface: *mut c_void) {
    if surface.is_null() {
        return;
    }
    unsafe {
        ghostty_sys::ghostty_surface_refresh(surface);
        ghostty_sys::ghostty_surface_draw(surface);
    }
    let app = GHOSTTY_APP.load(Ordering::Acquire);
    if !app.is_null() {
        unsafe {
            ghostty_ffi::app_tick(app);
        }
    }
}

unsafe extern "C" fn read_clipboard_cb(
    _userdata: *mut c_void,
    _loc: ghostty_sys::ghostty_clipboard_e,
    state: *mut c_void,
) -> bool {
    let _ = _loc;
    let surface = ACTIVE_SURFACE.load(Ordering::Acquire);
    if surface.is_null() {
        return false;
    }
    let text = crate::clipboard::read_text().unwrap_or_default();
    let Ok(c) = CString::new(text) else {
        return false;
    };
    ghostty_sys::ghostty_surface_complete_clipboard_request(
        surface,
        c.as_ptr(),
        state,
        true,
    );
    true
}

unsafe extern "C" fn confirm_read_clipboard_cb(
    _userdata: *mut c_void,
    _str: *const std::os::raw::c_char,
    state: *mut c_void,
    _request: ghostty_sys::ghostty_clipboard_request_e,
) {
    // Allow paste/OSC-52 read without an extra prompt for now (prefs ask UI is web-side).
    let surface = ACTIVE_SURFACE.load(Ordering::Acquire);
    if surface.is_null() {
        return;
    }
    let text = if _str.is_null() {
        crate::clipboard::read_text().unwrap_or_default()
    } else {
        std::ffi::CStr::from_ptr(_str)
            .to_string_lossy()
            .into_owned()
    };
    let Ok(c) = CString::new(text) else {
        return;
    };
    ghostty_sys::ghostty_surface_complete_clipboard_request(surface, c.as_ptr(), state, true);
}

unsafe extern "C" fn write_clipboard_cb(
    _userdata: *mut c_void,
    _loc: ghostty_sys::ghostty_clipboard_e,
    content: *const ghostty_sys::ghostty_clipboard_content_s,
    len: usize,
    _confirm: bool,
) {
    let _ = _loc;
    if content.is_null() || len == 0 {
        return;
    }
    let items = std::slice::from_raw_parts(content, len);
    for item in items {
        if item.data.is_null() {
            continue;
        }
        let text = std::ffi::CStr::from_ptr(item.data)
            .to_string_lossy()
            .into_owned();
        if !text.is_empty() {
            let _ = crate::clipboard::write_text(text);
            break;
        }
    }
}

unsafe extern "C" fn close_surface_cb(_userdata: *mut c_void, _process_alive: bool) {}

fn ensure_ghostty_app() -> Result<ghostty_sys::ghostty_app_t, String> {
    INIT.call_once(|| match bootstrap_app() {
        Ok(app) => GHOSTTY_APP.store(app, Ordering::Release),
        Err(e) => {
            INIT_ERROR.store(Box::into_raw(Box::new(e)) as *mut c_void, Ordering::Release);
        }
    });
    let err = INIT_ERROR.load(Ordering::Acquire);
    if !err.is_null() {
        return Err(unsafe { &*(err as *const String) }.clone());
    }
    let app = GHOSTTY_APP.load(Ordering::Acquire);
    if app.is_null() {
        Err("ghostty app unavailable".into())
    } else {
        Ok(app)
    }
}

fn bootstrap_app() -> Result<ghostty_sys::ghostty_app_t, String> {
    ghostty_ffi::init()?;
    unsafe {
        let cfg = ghostty_ffi::config_new();
        if cfg.is_null() {
            return Err("ghostty_config_new failed".into());
        }
        // Prefer embedded defaults — user Ghostty config can enable costly effects.
        ghostty_ffi::config_finalize(cfg);
        let runtime = ghostty_sys::ghostty_runtime_config_s {
            userdata: ptr::null_mut(),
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
        let _leak_cfg = cfg;
        Ok(app)
    }
}

fn attach_above_webview(content: &objc2_app_kit::NSView, host: &GhosttyHostView) {
    let as_view = host.ns();
    // Always re-add as the topmost subview. Relative "above webview" alone
    // fails when Tauri re-inserts sibling chrome after us.
    // Critical: CALayer zPosition only affects painting — AppKit hit-testing
    // walks the subviews array, so without this re-assert, WKWebView steals
    // clicks while Ghostty still paints on top (dead links / no selection).
    content.addSubview_positioned_relativeTo(
        as_view,
        objc2_app_kit::NSWindowOrderingMode::Above,
        None,
    );
    if let Some(layer) = unsafe { as_view.layer() } {
        layer.setZPosition(10_000.0);
    }
}

#[derive(Clone, PartialEq)]
struct AppliedFrame {
    session: String,
    visible: bool,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    w_px: u32,
    h_px: u32,
    scale_milli: u32,
    bg: String,
}

struct HostSlot {
    ptr: *mut c_void,
}

unsafe impl Send for HostSlot {}

/// Per-session Ghostty surfaces framed over the terminal pane.
pub struct GhosttyOverlay {
    hosts: Mutex<HashMap<String, HostSlot>>,
    last: Mutex<Option<AppliedFrame>>,
}

impl GhosttyOverlay {
    pub fn new() -> Self {
        Self {
            hosts: Mutex::new(HashMap::new()),
            last: Mutex::new(None),
        }
    }

    pub fn remove(&self, session_id: &str) {
        let Some(_mtm) = objc2::MainThreadMarker::new() else {
            return;
        };
        let Some(slot) = self.hosts.lock().remove(session_id) else {
            return;
        };
        {
            let mut last = self.last.lock();
            if last.as_ref().is_some_and(|l| l.session == session_id) {
                *last = None;
            }
        }
        let host = unsafe { &*(slot.ptr as *const GhosttyHostView) };
        let surface = host.ivars().surface.get();
        if !surface.is_null() {
            host.ivars().surface.set(ptr::null_mut());
            unsafe {
                ghostty_ffi::surface_free(surface);
            }
        }
        host.ns().removeFromSuperview();
    }

    pub fn inject_text(&self, session_id: &str, text: &str) -> bool {
        if text.is_empty() {
            return true;
        }
        let hosts = self.hosts.lock();
        let Some(slot) = hosts.get(session_id) else {
            return false;
        };
        let host = unsafe { &*(slot.ptr as *const GhosttyHostView) };
        let surface = host.ivars().surface.get();
        if surface.is_null() {
            return false;
        }
        let cleaned = text.replace('\0', "");
        let Ok(c) = CString::new(cleaned.as_str()) else {
            return false;
        };
        unsafe {
            ghostty_ffi::surface_set_focus(surface, true);
            ghostty_sys::ghostty_surface_text(surface, c.as_ptr(), cleaned.len());
        }
        kick_surface_paint(surface);
        true
    }

    pub fn apply(&self, window: &WebviewWindow, bounds: &SurfaceBounds) -> Result<(), String> {
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return Err("Ghostty surface requires main thread".into());
        };
        let content_ptr = window
            .ns_view()
            .map_err(|e| format!("ns_view: {e}"))?;
        if content_ptr.is_null() {
            return Err("null content view".into());
        }
        let content = unsafe { &*(content_ptr as *const objc2_app_kit::NSView) };
        let app = ensure_ghostty_app()?;
        let show = bounds.visible && bounds.width > 1.0 && bounds.height > 1.0;
        let session = bounds.session_id.clone();

        if !show || session.is_empty() {
            set_active_key_host(None);
            self.hide_all();
            *self.last.lock() = Some(AppliedFrame {
                session,
                visible: false,
                x: 0,
                y: 0,
                w: 0,
                h: 0,
                w_px: 0,
                h_px: 0,
                scale_milli: 0,
                bg: String::new(),
            });
            return Ok(());
        }

        let need_create = !self.hosts.lock().contains_key(&session);
        if need_create {
            let host = GhosttyHostView::create(mtm);
            attach_above_webview(content, &host);
            let nsview_ptr = Retained::as_ptr(&host) as *mut c_void;
            let font_size = if bounds.font_size > 0.0 {
                bounds.font_size as f32
            } else {
                0.0
            };

            let cwd_c = if bounds.cwd.is_empty() {
                None
            } else {
                CString::new(bounds.cwd.as_str()).ok()
            };
            let term_k = CString::new("TERM").unwrap();
            let term_v = CString::new("xterm-256color").unwrap();
            let color_k = CString::new("COLORTERM").unwrap();
            let color_v = CString::new("truecolor").unwrap();
            let mut env = [
                ghostty_sys::ghostty_env_var_s {
                    key: term_k.as_ptr(),
                    value: term_v.as_ptr(),
                },
                ghostty_sys::ghostty_env_var_s {
                    key: color_k.as_ptr(),
                    value: color_v.as_ptr(),
                },
            ];

            unsafe {
                let mut surface_cfg = ghostty_ffi::surface_config_new();
                surface_cfg.platform_tag = ghostty_sys::ghostty_platform_e_GHOSTTY_PLATFORM_MACOS;
                surface_cfg.platform = ghostty_sys::ghostty_platform_u {
                    macos: ghostty_sys::ghostty_platform_macos_s {
                        nsview: nsview_ptr,
                    },
                };
                surface_cfg.userdata = nsview_ptr;
                surface_cfg.scale_factor = content
                    .window()
                    .map(|w| w.backingScaleFactor())
                    .unwrap_or(2.0);
                surface_cfg.font_size = font_size;
                surface_cfg.working_directory = cwd_c
                    .as_ref()
                    .map(|c| c.as_ptr())
                    .unwrap_or(ptr::null());
                surface_cfg.command = ptr::null();
                surface_cfg.env_vars = env.as_mut_ptr();
                surface_cfg.env_var_count = env.len();
                surface_cfg.initial_input = ptr::null();
                surface_cfg.wait_after_command = false;
                surface_cfg.context =
                    ghostty_sys::ghostty_surface_context_e_GHOSTTY_SURFACE_CONTEXT_WINDOW;
                let surface = ghostty_ffi::surface_new(app, &surface_cfg);
                if surface.is_null() {
                    return Err("ghostty_surface_new failed".into());
                }
                host.ivars().surface.set(surface);
                ghostty_sys::ghostty_surface_set_color_scheme(
                    surface,
                    scheme_for_background(&bounds.background),
                );
                // Kick the event loop so the first prompt paints promptly.
                ghostty_ffi::app_tick(app);
            }
            drop((cwd_c, term_k, term_v, color_k, color_v));

            self.hosts.lock().insert(
                session.clone(),
                HostSlot {
                    ptr: Retained::as_ptr(&host) as *mut c_void,
                },
            );
            std::mem::forget(host);
            // Force a full apply after create.
            *self.last.lock() = None;
        }

        let frame = view_frame(
            content,
            bounds.x,
            bounds.y,
            bounds.width,
            bounds.height,
            bounds.viewport_height,
        );
        let scale = content
            .window()
            .map(|w| w.backingScaleFactor())
            .unwrap_or(2.0);
        let w_px = (frame.size.width * scale).max(1.0) as u32;
        let h_px = (frame.size.height * scale).max(1.0) as u32;
        let next = AppliedFrame {
            session: session.clone(),
            visible: true,
            x: frame.origin.x.round() as i32,
            y: frame.origin.y.round() as i32,
            w: frame.size.width.round() as i32,
            h: frame.size.height.round() as i32,
            w_px,
            h_px,
            scale_milli: (scale * 1000.0).round() as u32,
            bg: bounds.background.clone(),
        };

        let prev = self.last.lock().clone();
        let same_session = prev.as_ref().is_some_and(|p| p.session == next.session && p.visible);
        let same_frame = prev.as_ref().is_some_and(|p| {
            p.x == next.x
                && p.y == next.y
                && p.w == next.w
                && p.h == next.h
                && p.w_px == next.w_px
                && p.h_px == next.h_px
                && p.scale_milli == next.scale_milli
        });
        let same_bg = prev.as_ref().is_some_and(|p| p.bg == next.bg);

        // Cheap geometry no-op: React/MutationObserver spam identical bounds.
        // Re-arm the key-host pointer without makeFirstResponder (that thrash
        // previously made typing impossible). Still re-assert subview order —
        // zPosition paints above WKWebView but hit-testing uses sibling order,
        // so a re-inserted webview steals clicks (links / select / drag).
        if same_session && same_frame && same_bg {
            let hosts = self.hosts.lock();
            if let Some(slot) = hosts.get(&session) {
                let host = unsafe { &*(slot.ptr as *const GhosttyHostView) };
                if !host.ns().isHidden() {
                    unsafe {
                        if let Some(superview) = host.ns().superview() {
                            attach_above_webview(&superview, host);
                        }
                    }
                    arm_key_host(host, ArmMode::PointerOnly);
                }
            }
            return Ok(());
        }

        // Switch active tab: occlude others once, not on every identical report.
        if !same_session {
            self.hide_all_except(&session);
        }

        let hosts = self.hosts.lock();
        let Some(slot) = hosts.get(&session) else {
            return Err("host missing after create".into());
        };
        let host = unsafe { &*(slot.ptr as *const GhosttyHostView) };
        let as_view = host.ns();

        if !same_frame || !same_session {
            as_view.setFrame(frame);
            as_view.setHidden(false);
            // WKWebView can be re-inserted above us after navigation/HMR — keep on top.
            let in_hierarchy = unsafe {
                if let Some(superview) = as_view.superview() {
                    attach_above_webview(&superview, host);
                    true
                } else {
                    false
                }
            };
            // Metal reads CALayer.bounds for the drawable size and *discards*
            // IOSurfaces that don't match. Force layout so bounds == frame
            // before set_size / draw (creating at 0×0 otherwise stuck blank).
            // Metal reads CALayer.bounds for the drawable; force layout so
            // bounds match the frame before set_size / first draw.
            as_view.setNeedsLayout(true);
            as_view.layoutSubtreeIfNeeded();
            let _ = in_hierarchy;
        }

        let surface = host.ivars().surface.get();
        if !surface.is_null() {
            unsafe {
                if !same_frame || !same_session {
                    ghostty_ffi::surface_set_content_scale(surface, scale, scale);
                    ghostty_ffi::surface_set_size(surface, w_px, h_px);
                    ghostty_ffi::surface_set_occlusion(surface, false);
                }
                if !same_bg || !same_session {
                    ghostty_sys::ghostty_surface_set_color_scheme(
                        surface,
                        scheme_for_background(&bounds.background),
                    );
                }
                // Keep Ghostty's focused surface in sync whenever we show this tab.
                ghostty_ffi::surface_set_focus(surface, true);
            }
            if !same_frame || !same_session {
                // Size change invalidates prior IOSurfaces — force a paint now
                // and again shortly after layout settles (IOSurface discard if
                // layer bounds are still 0×0 on the first draw).
                kick_surface_paint(surface);
                let surface_ptr = surface as usize;
                for delay_ms in [50u64, 250] {
                    if let Ok(when) = DispatchTime::try_from(Duration::from_millis(delay_ms)) {
                        let ptr = surface_ptr;
                        let _ = DispatchQueue::main().after(when, move || {
                            kick_surface_paint(ptr as *mut c_void);
                        });
                    }
                }
            }
        }

        // Route keys to this visible Ghostty host (not WKWebView/JS).
        arm_key_host(
            host,
            if same_session {
                ArmMode::PointerOnly
            } else {
                ArmMode::ClaimFocus
            },
        );

        *self.last.lock() = Some(next);
        Ok(())
    }

    fn hide_all(&self) {
        set_active_key_host(None);
        let hosts = self.hosts.lock();
        for slot in hosts.values() {
            let host = unsafe { &*(slot.ptr as *const GhosttyHostView) };
            host.ns().setHidden(true);
            let surface = host.ivars().surface.get();
            if !surface.is_null() {
                unsafe {
                    ghostty_ffi::surface_set_occlusion(surface, true);
                    ghostty_ffi::surface_set_focus(surface, false);
                }
            }
        }
    }

    fn hide_all_except(&self, active: &str) {
        let hosts = self.hosts.lock();
        for (id, slot) in hosts.iter() {
            if id == active {
                continue;
            }
            let host = unsafe { &*(slot.ptr as *const GhosttyHostView) };
            host.ns().setHidden(true);
            let surface = host.ivars().surface.get();
            if !surface.is_null() {
                unsafe {
                    ghostty_ffi::surface_set_occlusion(surface, true);
                    ghostty_ffi::surface_set_focus(surface, false);
                }
            }
        }
    }
}

impl Default for GhosttyOverlay {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_text_attach_printable_only() {
        assert!(key_text_should_attach(b"a"));
        assert!(key_text_should_attach(b"A"));
        assert!(key_text_should_attach(b" "));
        // DEL / C0 — encoder owns via keycode (Backspace must delete, not insert)
        assert!(!key_text_should_attach(&[0x7F]));
        assert!(!key_text_should_attach(b"\r"));
        assert!(!key_text_should_attach(b"\t"));
        assert!(!key_text_should_attach(&[0x03]));
        assert!(!key_text_should_attach(b""));
    }

    #[test]
    fn functional_keycodes_cover_enter_tab_backspace_arrows() {
        assert!(is_functional_keycode(0x24)); // Return
        assert!(is_functional_keycode(0x30)); // Tab
        assert!(is_functional_keycode(0x33)); // Backspace
        assert!(is_functional_keycode(0x75)); // Fwd Delete
        assert!(is_functional_keycode(0x7B)); // Left
        assert!(is_functional_keycode(0x7E)); // Up
        assert!(!is_functional_keycode(0x00)); // 'A'
        assert!(!is_functional_keycode(0x31)); // Space
    }

    #[test]
    fn open_url_scheme_gate_allows_http_and_paths() {
        // Pure gate mirrored from open_ghostty_url (spawn not tested here).
        fn ok(url: &str) -> bool {
            let lower = url.to_ascii_lowercase();
            lower.starts_with("http://")
                || lower.starts_with("https://")
                || lower.starts_with("file:")
                || lower.starts_with('/')
                || lower.starts_with('~')
                || (!lower.contains(':') && !lower.contains("://"))
        }
        assert!(ok("https://example.com/x"));
        assert!(ok("http://127.0.0.1/"));
        assert!(ok("/tmp/readme.md"));
        assert!(ok("~/Documents/a.txt"));
        assert!(ok("relative/path.txt"));
        assert!(!ok("javascript:alert(1)"));
        assert!(!ok("data:text/html,hi"));
    }

    #[test]
    fn consumed_mods_strip_ctrl_and_super() {
        let shift = ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_SHIFT;
        let ctrl = ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_CTRL;
        let super_ = ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_SUPER;
        let alt = ghostty_sys::ghostty_input_mods_e_GHOSTTY_MODS_ALT;

        assert_eq!(consumed_mods_from_translation(shift | alt), shift | alt);
        assert_eq!(consumed_mods_from_translation(shift | ctrl), shift);
        assert_eq!(consumed_mods_from_translation(ctrl | super_), 0);
        assert_eq!(
            consumed_mods_from_translation(shift | ctrl | super_ | alt),
            shift | alt
        );
    }
}
