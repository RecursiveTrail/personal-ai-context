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
use std::ffi::{c_void, CString};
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
            let ns = self.ns();
            if ns.isHidden() {
                return ptr::null_mut();
            }
            let b = ns.bounds();
            let inside = point.x >= b.origin.x
                && point.y >= b.origin.y
                && point.x < b.origin.x + b.size.width
                && point.y < b.origin.y + b.size.height;
            if !inside {
                return ptr::null_mut();
            }
            ns as *const _ as *mut NSView
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.focus_and_mouse(event, true);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.focus_and_mouse(event, false);
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.claim_focus();
            self.send_mouse_pos(event);
            self.send_mouse_button(
                event,
                ghostty_sys::ghostty_input_mouse_state_e_GHOSTTY_MOUSE_PRESS,
                ghostty_sys::ghostty_input_mouse_button_e_GHOSTTY_MOUSE_RIGHT,
            );
        }

        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, event: &NSEvent) {
            self.send_mouse_pos(event);
            self.send_mouse_button(
                event,
                ghostty_sys::ghostty_input_mouse_state_e_GHOSTTY_MOUSE_RELEASE,
                ghostty_sys::ghostty_input_mouse_button_e_GHOSTTY_MOUSE_RIGHT,
            );
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.send_mouse_pos(event);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.send_mouse_pos(event);
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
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
        fn key_down(&self, event: &NSEvent) {
            self.handle_key_down(event);
        }

        #[unsafe(method(keyUp:))]
        fn key_up(&self, event: &NSEvent) {
            let _ = self.send_key(
                event,
                ghostty_sys::ghostty_input_action_e_GHOSTTY_ACTION_RELEASE,
            );
        }

        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            self.handle_flags_changed(event);
        }

        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text_replacement_range(&self, string: &AnyObject, _replacement: NSRange) {
            let text = nsobject_to_string(string);
            if !text.is_empty() {
                self.inject_plain(&text);
            }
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
        if let Some(window) = self.ns().window() {
            let responder = unsafe { &*(self as *const Self as *const NSResponder) };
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

    fn handle_key_down(&self, event: &NSEvent) {
        if !self.is_first_responder() {
            self.claim_focus();
        }
        let flags = event.modifierFlags();
        // Cmd+V must not go to Ghostty — clipboard callbacks are unset, and Ghostty
        // aborts when paste is requested without them. Paste via OS clipboard + inject.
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
        let win_pt = event.locationInWindow();
        let local = self.ns().convertPoint_fromView(win_pt, None);
        let height = self.ns().bounds().size.height;
        // AppKit (0,0) bottom-left → Ghostty top-left.
        let mods = ghostty_mods(event.modifierFlags());
        unsafe {
            ghostty_sys::ghostty_surface_mouse_pos(surface, local.x, height - local.y, mods);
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
    panes: Mutex<HashMap<String, Pane>>,
    active: Mutex<Option<String>>,
}

static GHOSTTY_APP: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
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
                supports_selection_clipboard: false,
                wakeup_cb: Some(wakeup_cb),
                action_cb: Some(action_cb),
                read_clipboard_cb: None,
                confirm_read_clipboard_cb: None,
                write_clipboard_cb: None,
                close_surface_cb: None,
            };
            let app = ghostty_ffi::app_new(&runtime, cfg);
            ghostty_ffi::config_free(cfg);
            if app.is_null() {
                return Err("ghostty_app_new failed".into());
            }
            GHOSTTY_APP.store(app as *mut c_void, Ordering::Release);
            *slot = Some(app);
            Ok(app)
        }
    }

    pub fn show_in_parent(
        &self,
        mtm: MainThreadMarker,
        session_id: &str,
        parent: &NSView,
        cwd: &str,
    ) -> Result<(), String> {
        let app = self.ensure_app()?;
        let bounds = parent.bounds();
        let mut panes = self.panes.lock();

        if !panes.contains_key(session_id) {
            let host = GhosttyHostView::create(mtm);
            unsafe {
                host.ns().setFrame(bounds);
                parent.addSubview(host.ns());
            }
            let nsview_ptr = Retained::as_ptr(&host) as *mut c_void;
            let surface = unsafe {
                let mut surface_cfg = ghostty_ffi::surface_config_new();
                surface_cfg.platform_tag = ghostty_sys::ghostty_platform_e_GHOSTTY_PLATFORM_MACOS;
                surface_cfg.platform = ghostty_sys::ghostty_platform_u {
                    macos: ghostty_sys::ghostty_platform_macos_s {
                        nsview: nsview_ptr,
                    },
                };
                surface_cfg.userdata = nsview_ptr;
                let _ = cwd;
                ghostty_ffi::surface_new(app, &surface_cfg)
            };
            if surface.is_null() {
                return Err("ghostty_surface_new failed".into());
            }
            host.ivars().surface.set(surface as *mut c_void);
            unsafe {
                let w = bounds.size.width.max(1.0) as u32;
                let h = bounds.size.height.max(1.0) as u32;
                ghostty_ffi::surface_set_size(surface, w, h);
                ghostty_ffi::surface_set_focus(surface, true);
            }
            kick_surface_paint(surface);
            host.claim_focus();
            panes.insert(session_id.to_string(), Pane { host, surface });
            if !cwd.is_empty() {
                let _ = self.inject_text_locked(
                    &panes,
                    session_id,
                    &format!("cd {}\n", shell_quote(cwd)),
                );
            }
        } else if let Some(pane) = panes.get(session_id) {
            unsafe {
                pane.host.ns().setFrame(bounds);
                pane.host.ns().setHidden(false);
                let w = bounds.size.width.max(1.0) as u32;
                let h = bounds.size.height.max(1.0) as u32;
                ghostty_ffi::surface_set_size(pane.surface, w, h);
                ghostty_ffi::surface_set_focus(pane.surface, true);
            }
            kick_surface_paint(pane.surface);
            pane.host.claim_focus();
        }

        for (id, pane) in panes.iter() {
            unsafe {
                pane.host.ns().setHidden(id != session_id);
            }
        }
        *self.active.lock() = Some(session_id.to_string());
        TICK_PENDING.store(true, Ordering::Release);
        schedule_tick_drain();
        Ok(())
    }

    pub fn layout_active(&self, parent: &NSView) {
        let active = self.active.lock().clone();
        let Some(id) = active else {
            return;
        };
        let panes = self.panes.lock();
        let Some(pane) = panes.get(&id) else {
            return;
        };
        let bounds = parent.bounds();
        unsafe {
            pane.host.ns().setFrame(bounds);
            let w = bounds.size.width.max(1.0) as u32;
            let h = bounds.size.height.max(1.0) as u32;
            ghostty_ffi::surface_set_size(pane.surface, w, h);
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
        if let Some(pane) = self.panes.lock().remove(session_id) {
            unsafe {
                pane.host.ns().removeFromSuperview();
                ghostty_ffi::surface_free(pane.surface);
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
            ghostty_ffi::config_free(cfg);
        }
        TICK_PENDING.store(true, Ordering::Release);
        schedule_tick_drain();
    }
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
