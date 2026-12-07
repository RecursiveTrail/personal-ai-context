//! Clean Ghostty host for the native app — parented into the term panes view only.
//! No WKWebView, no content-view overlay reparenting.

#![cfg(all(target_os = "macos", ghostty_kit))]

use crate::ghostty_ffi;
use crate::ghostty_sys;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::NSView;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use parking_lot::Mutex;
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::c_void;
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
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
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
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }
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

    /// Ensure a surface exists and fills `parent` (the real panes box).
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
            panes.insert(
                session_id.to_string(),
                Pane { host, surface },
            );
            if !cwd.is_empty() {
                let _ = self.inject_text_locked(&panes, session_id, &format!("cd {}\n", shell_quote(cwd)));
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
        let Some(id) = active else { return };
        let panes = self.panes.lock();
        let Some(pane) = panes.get(&id) else { return };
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
        unsafe {
            ghostty_ffi::surface_text(pane.surface, text.as_ptr() as *const i8, text.len());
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
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
