//! Native AppKit Terminal workbench (macOS).
//!
//! When `#/terminal` is active, WKWebView is hidden and this view owns tabs,
//! workspace tree/preview, and Ghostty in a dedicated pane (no overlay war).

#![cfg(target_os = "macos")]

use crate::restart_state::RestartState;
use crate::terminal::TerminalSessions;
use crate::terminal_prefs::{self, TerminalPrefs};
use crate::terminal_surface::{SurfaceBounds, SurfaceHub, DEFAULT_ANSI};
use crate::updater::{self, DownloadCancelState, UpdateCheckResult};
use crate::workspace_fs::{self, EntryKind, FileContent};
use tauri::Manager;
use objc2::rc::Retained;
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadOnly};
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSAlertStyle,
    NSAlertThirdButtonReturn, NSBezelStyle, NSButton, NSColor, NSControlSize, NSScrollView,
    NSTextField, NSTextView, NSView,
};
use dispatch2::DispatchQueue;
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use parking_lot::Mutex;
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, WebviewWindow};

const NAV_H: f64 = 36.0;
const TAB_H: f64 = 32.0;
const TREE_DEFAULT: f64 = 220.0;
const PREVIEW_DEFAULT: f64 = 280.0;

pub const NAVIGATE_EVENT: &str = "paiku://navigate";
pub const RESTART_SNAPSHOT_EVENT: &str = "paiku://terminal-restart-snapshot";
pub const OPEN_FOLDER_EVENT: &str = "paiku://workbench-open-folder";

static WORKBENCH: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(ptr::null_mut());
static ROUTE_ACTIVE: AtomicBool = AtomicBool::new(false);
static TREE_REL_ENTRIES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static TREE_REL_CWD: Mutex<String> = Mutex::new(String::new());
static UPDATE_SESSION: AtomicBool = AtomicBool::new(false);
static UPDATE_PHASE: Mutex<UpdatePhase> = Mutex::new(UpdatePhase::Hidden);

#[derive(Clone)]
enum UpdatePhase {
    Hidden,
    Checking,
    Result(UpdateCheckResult),
    Downloading {
        result: UpdateCheckResult,
        progress: String,
    },
    Ready {
        result: UpdateCheckResult,
        dmg_path: String,
        install_error: Option<String>,
    },
    Installing {
        result: UpdateCheckResult,
        dmg_path: String,
    },
    ActionError {
        message: String,
        result: Option<UpdateCheckResult>,
    },
}

struct WorkbenchIvars {
    app: Cell<*mut std::ffi::c_void>,
    sessions: Cell<*mut std::ffi::c_void>,
    surface: Cell<*mut std::ffi::c_void>,
    prefs: Cell<*mut std::ffi::c_void>,
    nav_bar: Cell<*mut NSView>,
    tab_bar: Cell<*mut NSView>,
    /// Plain body host (not NSSplitView — AppKit split overwrites manual frames).
    body: Cell<*mut NSView>,
    tree_scroll: Cell<*mut NSScrollView>,
    tree_stack: Cell<*mut NSView>,
    term_pane: Cell<*mut NSView>,
    preview_scroll: Cell<*mut NSScrollView>,
    preview: Cell<*mut NSTextView>,
    update_dim: Cell<*mut NSView>,
    update_card: Cell<*mut NSView>,
    update_title: Cell<*mut NSTextField>,
    update_body: Cell<*mut NSTextField>,
    update_primary: Cell<*mut NSButton>,
    update_secondary: Cell<*mut NSButton>,
    active_id: Cell<*mut std::ffi::c_void>,
    preview_rel: Cell<*mut std::ffi::c_void>,
    tree_width: Cell<f64>,
    preview_width: Cell<f64>,
    tree_open: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[name = "PaikuTerminalWorkbench"]
    #[ivars = WorkbenchIvars]
    struct WorkbenchView;

    impl WorkbenchView {
        #[unsafe(method(isFlipped))]
        fn is_flipped_m(&self) -> bool {
            true
        }

        #[unsafe(method(layout))]
        fn layout_m(&self) {
            let _: () = unsafe { msg_send![super(self), layout] };
            self.layout_chrome();
        }

        #[unsafe(method(updatePrimary:))]
        fn update_primary_m(&self, _: Option<&AnyObject>) {
            self.update_primary_action();
        }

        #[unsafe(method(updateSecondary:))]
        fn update_secondary_m(&self, _: Option<&AnyObject>) {
            self.update_secondary_action();
        }

        #[unsafe(method(navShelves:))]
        fn nav_shelves(&self, _: Option<&AnyObject>) {
            self.emit_navigate("/shelves");
        }

        #[unsafe(method(navSkills:))]
        fn nav_skills(&self, _: Option<&AnyObject>) {
            self.emit_navigate("/skills");
        }

        #[unsafe(method(navConnect:))]
        fn nav_connect(&self, _: Option<&AnyObject>) {
            self.emit_navigate("/connect");
        }

        #[unsafe(method(newTab:))]
        fn new_tab(&self, _: Option<&AnyObject>) {
            self.create_tab();
        }

        #[unsafe(method(closeTab:))]
        fn close_tab(&self, _: Option<&AnyObject>) {
            self.close_active_tab();
        }

        #[unsafe(method(selectTab:))]
        fn select_tab(&self, sender: Option<&AnyObject>) {
            let Some(btn) = sender else { return };
            let tag: isize = unsafe { msg_send![btn, tag] };
            self.select_tab_index(tag as usize);
        }

        #[unsafe(method(toggleTree:))]
        fn toggle_tree(&self, _: Option<&AnyObject>) {
            let open = !self.ivars().tree_open.get();
            self.ivars().tree_open.set(open);
            self.persist_tree_open(open);
            self.layout_chrome();
        }

        #[unsafe(method(openFolder:))]
        fn open_folder(&self, _: Option<&AnyObject>) {
            if let Some(app) = self.app_handle() {
                let _ = app.emit(OPEN_FOLDER_EVENT, ());
            }
        }

        #[unsafe(method(clearFolder:))]
        fn clear_folder(&self, _: Option<&AnyObject>) {
            self.clear_workspace();
        }

        #[unsafe(method(treeOpen:))]
        fn tree_open_row(&self, sender: Option<&AnyObject>) {
            let Some(btn) = sender else { return };
            let tag: isize = unsafe { msg_send![btn, tag] };
            self.activate_tree_row(tag);
        }

        #[unsafe(method(prefs:))]
        fn prefs_m(&self, _: Option<&AnyObject>) {
            self.show_preferences();
        }

        #[unsafe(method(addRef:))]
        fn add_ref(&self, _: Option<&AnyObject>) {
            self.inject_preview_ref();
        }
    }
);

impl WorkbenchView {
    fn create(mtm: objc2::MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(WorkbenchIvars {
            app: Cell::new(ptr::null_mut()),
            sessions: Cell::new(ptr::null_mut()),
            surface: Cell::new(ptr::null_mut()),
            prefs: Cell::new(ptr::null_mut()),
            nav_bar: Cell::new(ptr::null_mut()),
            tab_bar: Cell::new(ptr::null_mut()),
            body: Cell::new(ptr::null_mut()),
            tree_scroll: Cell::new(ptr::null_mut()),
            tree_stack: Cell::new(ptr::null_mut()),
            term_pane: Cell::new(ptr::null_mut()),
            preview_scroll: Cell::new(ptr::null_mut()),
            preview: Cell::new(ptr::null_mut()),
            update_dim: Cell::new(ptr::null_mut()),
            update_card: Cell::new(ptr::null_mut()),
            update_title: Cell::new(ptr::null_mut()),
            update_body: Cell::new(ptr::null_mut()),
            update_primary: Cell::new(ptr::null_mut()),
            update_secondary: Cell::new(ptr::null_mut()),
            active_id: Cell::new(ptr::null_mut()),
            preview_rel: Cell::new(ptr::null_mut()),
            tree_width: Cell::new(TREE_DEFAULT),
            preview_width: Cell::new(PREVIEW_DEFAULT),
            tree_open: Cell::new(true),
        });
        unsafe { msg_send![super(this), init] }
    }

    fn ns(&self) -> &NSView {
        unsafe { &*(self as *const Self as *const NSView) }
    }

    fn app_handle(&self) -> Option<AppHandle> {
        let p = self.ivars().app.get();
        if p.is_null() {
            None
        } else {
            Some(unsafe { (*(p as *const AppHandle)).clone() })
        }
    }

    fn sessions(&self) -> Option<&Arc<TerminalSessions>> {
        let p = self.ivars().sessions.get();
        if p.is_null() {
            None
        } else {
            Some(unsafe { &*(p as *const Arc<TerminalSessions>) })
        }
    }

    fn surface_hub(&self) -> Option<&Arc<SurfaceHub>> {
        let p = self.ivars().surface.get();
        if p.is_null() {
            None
        } else {
            Some(unsafe { &*(p as *const Arc<SurfaceHub>) })
        }
    }

    fn prefs_arc(&self) -> Option<&Arc<Mutex<TerminalPrefs>>> {
        let p = self.ivars().prefs.get();
        if p.is_null() {
            None
        } else {
            Some(unsafe { &*(p as *const Arc<Mutex<TerminalPrefs>>) })
        }
    }

    fn emit_navigate(&self, path: &str) {
        if let Some(app) = self.app_handle() {
            let _ = app.emit(NAVIGATE_EVENT, path.to_string());
        }
    }

    fn active_session_id(&self) -> Option<String> {
        let p = self.ivars().active_id.get();
        if p.is_null() {
            None
        } else {
            Some(unsafe { (*(p as *const String)).clone() })
        }
    }

    fn set_active_session_id(&self, id: Option<String>) {
        let old = self.ivars().active_id.get();
        if !old.is_null() {
            drop(unsafe { Box::from_raw(old as *mut String) });
        }
        self.ivars().active_id.set(match id {
            Some(s) => Box::into_raw(Box::new(s)) as *mut _,
            None => ptr::null_mut(),
        });
    }

    fn set_preview_rel(&self, rel: Option<String>) {
        let old = self.ivars().preview_rel.get();
        if !old.is_null() {
            drop(unsafe { Box::from_raw(old as *mut String) });
        }
        self.ivars().preview_rel.set(match rel {
            Some(s) => Box::into_raw(Box::new(s)) as *mut _,
            None => ptr::null_mut(),
        });
    }

    fn preview_rel(&self) -> Option<String> {
        let p = self.ivars().preview_rel.get();
        if p.is_null() {
            None
        } else {
            Some(unsafe { (*(p as *const String)).clone() })
        }
    }

    fn workspace_root(&self) -> Option<PathBuf> {
        self.prefs_arc()
            .and_then(|p| p.lock().workspace_cwd.clone())
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
    }

    fn build_chrome(&self, mtm: objc2::MainThreadMarker) {
        let root = self.ns();
        paint_opaque(root, 0.96, 0.94, 0.90);

        let nav = NSView::new(mtm);
        paint_opaque(&nav, 0.96, 0.94, 0.90);
        root.addSubview(&nav);
        self.ivars()
            .nav_bar
            .set(Retained::as_ptr(&nav) as *mut NSView);

        let tab = NSView::new(mtm);
        paint_opaque(&tab, 0.94, 0.92, 0.88);
        root.addSubview(&tab);
        self.ivars()
            .tab_bar
            .set(Retained::as_ptr(&tab) as *mut NSView);

        // Plain body — NSSplitView was resetting pane frames after layout_chrome.
        let body = NSView::new(mtm);
        paint_opaque(&body, 0.96, 0.94, 0.90);
        root.addSubview(&body);
        self.ivars().body.set(Retained::as_ptr(&body) as *mut NSView);

        let tree_scroll = unsafe { NSScrollView::new(mtm) };
        tree_scroll.setHasVerticalScroller(true);
        tree_scroll.setDrawsBackground(true);
        tree_scroll.setBackgroundColor(&NSColor::colorWithSRGBRed_green_blue_alpha(
            0.98, 0.97, 0.94, 1.0,
        ));
        let tree_stack = NSView::new(mtm);
        unsafe {
            tree_scroll.setDocumentView(Some(&tree_stack));
        }
        body.addSubview(&tree_scroll);
        self.ivars()
            .tree_scroll
            .set(Retained::as_ptr(&tree_scroll) as *mut NSScrollView);
        self.ivars()
            .tree_stack
            .set(Retained::as_ptr(&tree_stack) as *mut NSView);

        let term = NSView::new(mtm);
        paint_opaque(&term, 0.12, 0.14, 0.18);
        body.addSubview(&term);
        self.ivars()
            .term_pane
            .set(Retained::as_ptr(&term) as *mut NSView);

        let preview_scroll = unsafe { NSScrollView::new(mtm) };
        preview_scroll.setHasVerticalScroller(true);
        preview_scroll.setDrawsBackground(true);
        preview_scroll.setBackgroundColor(&NSColor::colorWithSRGBRed_green_blue_alpha(
            0.98, 0.97, 0.94, 1.0,
        ));
        let preview = unsafe { NSTextView::new(mtm) };
        preview.setEditable(false);
        unsafe {
            preview_scroll.setDocumentView(Some(&preview));
        }
        body.addSubview(&preview_scroll);
        self.ivars()
            .preview_scroll
            .set(Retained::as_ptr(&preview_scroll) as *mut NSScrollView);
        self.ivars()
            .preview
            .set(Retained::as_ptr(&preview) as *mut NSTextView);

        self.build_update_screen(mtm, root);

        std::mem::forget(nav);
        std::mem::forget(tab);
        std::mem::forget(body);
        std::mem::forget(tree_scroll);
        std::mem::forget(tree_stack);
        std::mem::forget(term);
        std::mem::forget(preview_scroll);
        std::mem::forget(preview);

        self.rebuild_nav(mtm);
        self.rebuild_tabs(mtm);
        self.layout_chrome();
    }

    fn make_button(
        mtm: objc2::MainThreadMarker,
        title: &str,
    ) -> Retained<NSButton> {
        let btn = unsafe { NSButton::new(mtm) };
        btn.setTitle(&NSString::from_str(title));
        btn.setBezelStyle(NSBezelStyle::FlexiblePush);
        btn.setControlSize(NSControlSize::Small);
        btn
    }

    fn wire(&self, btn: &NSButton, action: objc2::runtime::Sel) {
        unsafe {
            let _: () = msg_send![btn, setTarget: self];
            let _: () = msg_send![btn, setAction: action];
        }
    }

    fn rebuild_nav(&self, mtm: objc2::MainThreadMarker) {
        let nav = unsafe { &*self.ivars().nav_bar.get() };
        while nav.subviews().count() > 0 {
            nav.subviews().objectAtIndex(0).removeFromSuperview();
        }
        let items: [(&str, objc2::runtime::Sel); 8] = [
            ("Terminal", sel!(prefs:)),
            ("Shelves", sel!(navShelves:)),
            ("Skills", sel!(navSkills:)),
            ("MCP", sel!(navConnect:)),
            ("Prefs", sel!(prefs:)),
            ("Tree", sel!(toggleTree:)),
            ("Open…", sel!(openFolder:)),
            ("Clear", sel!(clearFolder:)),
        ];
        let mut x = 8.0;
        for (title, action) in items {
            let btn = Self::make_button(mtm, title);
            self.wire(&btn, action);
            btn.setFrame(NSRect {
                origin: NSPoint { x, y: 4.0 },
                size: NSSize {
                    width: 78.0,
                    height: 28.0,
                },
            });
            nav.addSubview(&btn);
            x += 82.0;
            std::mem::forget(btn);
        }
        let label = unsafe { NSTextField::new(mtm) };
        label.setEditable(false);
        label.setBezeled(false);
        label.setDrawsBackground(false);
        label.setStringValue(&NSString::from_str(&self.workspace_label()));
        label.setFrame(NSRect {
            origin: NSPoint { x: x + 8.0, y: 6.0 },
            size: NSSize {
                width: 360.0,
                height: 22.0,
            },
        });
        nav.addSubview(&label);
        std::mem::forget(label);
    }

    fn workspace_label(&self) -> String {
        match self.workspace_root() {
            Some(p) => p
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string()),
            None => "Home".into(),
        }
    }

    fn rebuild_tabs(&self, mtm: objc2::MainThreadMarker) {
        let tab_bar = unsafe { &*self.ivars().tab_bar.get() };
        while tab_bar.subviews().count() > 0 {
            tab_bar.subviews().objectAtIndex(0).removeFromSuperview();
        }
        let Some(sessions) = self.sessions() else {
            return;
        };
        let list = sessions.list();
        let active = self.active_session_id();
        let mut x = 8.0;
        let new_btn = Self::make_button(mtm, "+");
        self.wire(&new_btn, sel!(newTab:));
        new_btn.setFrame(NSRect {
            origin: NSPoint { x, y: 2.0 },
            size: NSSize {
                width: 28.0,
                height: 26.0,
            },
        });
        tab_bar.addSubview(&new_btn);
        x += 32.0;
        std::mem::forget(new_btn);

        for (i, info) in list.iter().enumerate() {
            let title = if info.title.is_empty() {
                format!("Terminal {}", i + 1)
            } else {
                info.title.clone()
            };
            let btn = Self::make_button(mtm, &title);
            self.wire(&btn, sel!(selectTab:));
            unsafe {
                let _: () = msg_send![&*btn, setTag: i as isize];
            }
            let w = (title.len() as f64 * 7.5 + 24.0).clamp(72.0, 160.0);
            btn.setFrame(NSRect {
                origin: NSPoint { x, y: 2.0 },
                size: NSSize {
                    width: w,
                    height: 26.0,
                },
            });
            if Some(info.id.as_str()) == active.as_deref() {
                btn.setHighlighted(true);
            }
            tab_bar.addSubview(&btn);
            x += w + 4.0;
            std::mem::forget(btn);
        }
        let close = Self::make_button(mtm, "×");
        self.wire(&close, sel!(closeTab:));
        close.setFrame(NSRect {
            origin: NSPoint { x: x + 4.0, y: 2.0 },
            size: NSSize {
                width: 28.0,
                height: 26.0,
            },
        });
        tab_bar.addSubview(&close);
        std::mem::forget(close);

        let add_ref = Self::make_button(mtm, "Add ref");
        self.wire(&add_ref, sel!(addRef:));
        add_ref.setFrame(NSRect {
            origin: NSPoint { x: x + 40.0, y: 2.0 },
            size: NSSize {
                width: 72.0,
                height: 26.0,
            },
        });
        tab_bar.addSubview(&add_ref);
        std::mem::forget(add_ref);

        self.emit_restart_snapshot(&list, active.as_deref());
    }

    fn emit_restart_snapshot(
        &self,
        list: &[crate::terminal::SessionInfo],
        active: Option<&str>,
    ) {
        let active_index = list
            .iter()
            .position(|s| Some(s.id.as_str()) == active)
            .unwrap_or(0);
        let payload = serde_json::json!({
            "terminals": list.iter().map(|s| {
                serde_json::json!({ "id": s.id, "title": s.title })
            }).collect::<Vec<_>>(),
            "activeIndex": active_index,
        });
        if let Some(app) = self.app_handle() {
            let _ = app.emit(RESTART_SNAPSHOT_EVENT, payload);
        }
    }

    fn layout_chrome(&self) {
        let root = self.ns();
        let bounds = root.bounds();
        let w = bounds.size.width;
        let h = bounds.size.height;
        if let Some(nav) = ptr_view(self.ivars().nav_bar.get()) {
            nav.setFrame(NSRect {
                origin: NSPoint { x: 0.0, y: 0.0 },
                size: NSSize {
                    width: w,
                    height: NAV_H,
                },
            });
        }
        if let Some(tab) = ptr_view(self.ivars().tab_bar.get()) {
            tab.setFrame(NSRect {
                origin: NSPoint { x: 0.0, y: NAV_H },
                size: NSSize {
                    width: w,
                    height: TAB_H,
                },
            });
        }
        let body_y = NAV_H + TAB_H;
        let body_h = (h - body_y).max(1.0);
        // First layout can run with 0×0 bounds before the window is sized —
        // f64::clamp panics when min > max (e.g. 140.clamp(140, 0)).
        if w < 80.0 || h < 80.0 {
            return;
        }
        let tree_open = self.ivars().tree_open.get();
        let tw = if tree_open {
            safe_clamp(self.ivars().tree_width.get(), 140.0, w * 0.4)
        } else {
            0.0
        };
        let preview_open = self.preview_rel().is_some();
        let pw = if preview_open {
            safe_clamp(self.ivars().preview_width.get(), 120.0, w * 0.45)
        } else {
            0.0
        };
        if let Some(body) = ptr_view(self.ivars().body.get()) {
            body.setFrame(NSRect {
                origin: NSPoint { x: 0.0, y: body_y },
                size: NSSize {
                    width: w,
                    height: body_h,
                },
            });
        }
        if let Some(tree) = ptr_scroll(self.ivars().tree_scroll.get()) {
            tree.setHidden(!tree_open);
            tree.setFrame(NSRect {
                origin: NSPoint { x: 0.0, y: 0.0 },
                size: NSSize {
                    width: tw.max(1.0),
                    height: body_h,
                },
            });
        }
        let term_w = (w - tw - pw).max(80.0);
        if let Some(term) = ptr_view(self.ivars().term_pane.get()) {
            term.setFrame(NSRect {
                origin: NSPoint { x: tw, y: 0.0 },
                size: NSSize {
                    width: term_w,
                    height: body_h,
                },
            });
        }
        if let Some(prev) = ptr_scroll(self.ivars().preview_scroll.get()) {
            prev.setHidden(!preview_open);
            prev.setFrame(NSRect {
                origin: NSPoint {
                    x: tw + term_w,
                    y: 0.0,
                },
                size: NSSize {
                    width: pw.max(1.0),
                    height: body_h,
                },
            });
        }
        self.layout_update_screen(w, h);
        self.apply_terminal_surface();
    }

    fn create_tab(&self) {
        let Some(sessions) = self.sessions() else {
            return;
        };
        let Some(app) = self.app_handle() else {
            return;
        };
        let cwd = self.workspace_root();
        let cwd_path = cwd.unwrap_or_else(|| {
            dirs_next_home().unwrap_or_else(|| PathBuf::from("."))
        });
        match sessions.create(Some(app), 80, 24, &cwd_path) {
            Ok(info) => {
                self.set_active_session_id(Some(info.id));
                if let Some(mtm) = objc2::MainThreadMarker::new() {
                    self.rebuild_tabs(mtm);
                }
                self.layout_chrome();
            }
            Err(e) => eprintln!("[paiku] workbench new tab: {e}"),
        }
    }

    fn close_active_tab(&self) {
        let Some(id) = self.active_session_id() else {
            return;
        };
        let Some(sessions) = self.sessions() else {
            return;
        };
        let _ = sessions.close(&id);
        if let (Some(surface), Some(app)) = (self.surface_hub(), self.app_handle()) {
            surface.drop_session(&app, &id);
        }
        let list = sessions.list();
        self.set_active_session_id(list.first().map(|s| s.id.clone()));
        if list.is_empty() {
            self.create_tab();
            return;
        }
        if let Some(mtm) = objc2::MainThreadMarker::new() {
            self.rebuild_tabs(mtm);
        }
        self.layout_chrome();
    }

    fn select_tab_index(&self, index: usize) {
        let Some(sessions) = self.sessions() else {
            return;
        };
        let list = sessions.list();
        if let Some(info) = list.get(index) {
            self.set_active_session_id(Some(info.id.clone()));
            if let Some(mtm) = objc2::MainThreadMarker::new() {
                self.rebuild_tabs(mtm);
            }
            self.layout_chrome();
        }
    }

    fn apply_terminal_surface(&self) {
        let Some(term) = ptr_view(self.ivars().term_pane.get()) else {
            return;
        };
        let Some(id) = self.active_session_id() else {
            return;
        };
        let frame = term.bounds();
        if frame.size.width < 2.0 || frame.size.height < 2.0 {
            return;
        }
        let prefs = self
            .prefs_arc()
            .map(|p| p.lock().clone())
            .unwrap_or_else(terminal_prefs::default_prefs);
        let theme = terminal_prefs::preset_theme(&prefs.theme.preset)
            .unwrap_or_else(|| prefs.theme.clone());
        let cwd = self
            .sessions()
            .and_then(|s| s.session_cwd(&id))
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ansi: Vec<String> = DEFAULT_ANSI
            .iter()
            .map(|c| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]))
            .collect();
        let bounds = SurfaceBounds {
            visible: true,
            x: 0.0,
            y: 0.0,
            width: frame.size.width,
            height: frame.size.height,
            viewport_height: frame.size.height,
            session_id: id,
            cwd,
            font_family: theme.font_family,
            font_size: f64::from(theme.font_size),
            foreground: theme.foreground,
            background: theme.background,
            cursor: theme.cursor,
            ansi,
            clipboard_access: prefs.clipboard_access,
        };
        #[cfg(ghostty_kit)]
        if let Some(surface) = self.surface_hub() {
            if let Err(e) = surface.apply_fill_parent(term, bounds) {
                eprintln!("[paiku] workbench ghostty: {e}");
            }
        }
        #[cfg(not(ghostty_kit))]
        if let (Some(surface), Some(app), Some(sessions)) =
            (self.surface_hub(), self.app_handle(), self.sessions())
        {
            if let Err(e) = surface.apply_fill_parent(&app, sessions, term, bounds) {
                eprintln!("[paiku] workbench termview: {e}");
            }
        }
    }

    fn persist_tree_open(&self, open: bool) {
        let Some(prefs_arc) = self.prefs_arc() else {
            return;
        };
        let mut prefs = prefs_arc.lock().clone();
        prefs.file_tree_open = open;
        let _ = terminal_prefs::save_prefs(&prefs);
        *prefs_arc.lock() = prefs;
    }

    fn clear_workspace(&self) {
        let Some(prefs_arc) = self.prefs_arc() else {
            return;
        };
        let mut prefs = prefs_arc.lock().clone();
        prefs.workspace_cwd = None;
        let _ = terminal_prefs::save_prefs(&prefs);
        *prefs_arc.lock() = prefs;
        *TREE_REL_CWD.lock() = String::new();
        if let Some(mtm) = objc2::MainThreadMarker::new() {
            self.rebuild_nav(mtm);
        }
        self.reload_tree();
    }

    fn reload_tree(&self) {
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return;
        };
        let Some(stack) = ptr_view(self.ivars().tree_stack.get()) else {
            return;
        };
        while stack.subviews().count() > 0 {
            stack.subviews().objectAtIndex(0).removeFromSuperview();
        }
        let Some(root) = self.workspace_root() else {
            let label = unsafe { NSTextField::new(mtm) };
            label.setEditable(false);
            label.setBezeled(false);
            label.setDrawsBackground(false);
            label.setStringValue(&NSString::from_str("Open a folder…"));
            label.setFrame(NSRect {
                origin: NSPoint { x: 8.0, y: 8.0 },
                size: NSSize {
                    width: 180.0,
                    height: 22.0,
                },
            });
            stack.addSubview(&label);
            std::mem::forget(label);
            return;
        };
        let rel = TREE_REL_CWD.lock().clone();
        let entries = workspace_fs::list_dir(&root, &rel).unwrap_or_default();
        let mut y = 4.0;
        if !rel.is_empty() {
            let up = Self::make_button(mtm, "..");
            self.wire(&up, sel!(treeOpen:));
            unsafe {
                let _: () = msg_send![&*up, setTag: -1isize];
            }
            up.setFrame(NSRect {
                origin: NSPoint { x: 4.0, y },
                size: NSSize {
                    width: 200.0,
                    height: 22.0,
                },
            });
            stack.addSubview(&up);
            std::mem::forget(up);
            y += 24.0;
        }
        TREE_REL_ENTRIES.lock().clear();
        for (i, ent) in entries.iter().enumerate() {
            TREE_REL_ENTRIES.lock().push(ent.path.clone());
            let prefix = match ent.kind {
                EntryKind::Dir => "▸ ",
                EntryKind::File => "  ",
            };
            let btn = Self::make_button(mtm, &format!("{prefix}{}", ent.name));
            self.wire(&btn, sel!(treeOpen:));
            unsafe {
                let _: () = msg_send![&*btn, setTag: i as isize];
            }
            btn.setFrame(NSRect {
                origin: NSPoint { x: 4.0, y },
                size: NSSize {
                    width: 260.0,
                    height: 22.0,
                },
            });
            stack.addSubview(&btn);
            std::mem::forget(btn);
            y += 24.0;
        }
        stack.setFrame(NSRect {
            origin: NSPoint { x: 0.0, y: 0.0 },
            size: NSSize {
                width: TREE_DEFAULT,
                height: y.max(40.0),
            },
        });
    }

    fn activate_tree_row(&self, tag: isize) {
        if tag < 0 {
            let mut rel = TREE_REL_CWD.lock();
            if let Some((parent, _)) = rel.rsplit_once('/') {
                *rel = parent.to_string();
            } else {
                rel.clear();
            }
            self.reload_tree();
            return;
        }
        let path = TREE_REL_ENTRIES.lock().get(tag as usize).cloned();
        let Some(rel) = path else {
            return;
        };
        let Some(root) = self.workspace_root() else {
            return;
        };
        let abs = root.join(&rel);
        if abs.is_dir() {
            *TREE_REL_CWD.lock() = rel;
            self.reload_tree();
            return;
        }
        self.set_preview_rel(Some(rel.clone()));
        self.load_preview(&root, &rel);
    }

    fn load_preview(&self, root: &Path, rel: &str) {
        let Some(preview) = ptr_text(self.ivars().preview.get()) else {
            return;
        };
        let text = match workspace_fs::read_file(root, rel) {
            Ok(FileContent::Text { content, .. }) => content,
            Ok(FileContent::Binary { message, .. }) | Ok(FileContent::TooLarge { message, .. }) => {
                message
            }
            Err(e) => format!("Error: {e}"),
        };
        preview.setString(&NSString::from_str(&text));
    }

    fn inject_preview_ref(&self) {
        let Some(rel) = self.preview_rel() else {
            return;
        };
        let Some(id) = self.active_session_id() else {
            return;
        };
        let name = Path::new(&rel)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or(rel);
        let text = format!("{name} ");
        #[cfg(ghostty_kit)]
        if let Some(surface) = self.surface_hub() {
            if surface.inject_text(&id, &text) {
                return;
            }
        }
        if let Some(sessions) = self.sessions() {
            let _ = sessions.write(&id, &text);
        }
    }

    fn show_preferences(&self) {
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return;
        };
        let Some(prefs_arc) = self.prefs_arc() else {
            return;
        };
        loop {
            let prefs = prefs_arc.lock().clone();
            let alert = NSAlert::new(mtm);
            alert.setAlertStyle(NSAlertStyle::Informational);
            alert.setMessageText(&NSString::from_str("Terminal Preferences"));
            alert.setInformativeText(&NSString::from_str(&format!(
                "Theme: {}\nClipboard: {}\nFont size: {}",
                prefs.theme.preset, prefs.clipboard_access, prefs.theme.font_size
            )));
            alert.addButtonWithTitle(&NSString::from_str("Next theme"));
            alert.addButtonWithTitle(&NSString::from_str("Clipboard…"));
            alert.addButtonWithTitle(&NSString::from_str("Done"));
            let response = alert.runModal();
            if response == NSAlertFirstButtonReturn {
                let mut next = prefs_arc.lock().clone();
                next.theme = next_theme_preset(&next.theme.preset);
                let _ = terminal_prefs::save_prefs(&next);
                *prefs_arc.lock() = next;
                self.apply_terminal_surface();
                self.rebuild_nav(mtm);
                continue;
            }
            if response == NSAlertSecondButtonReturn {
                self.pick_clipboard_mode(mtm);
                self.rebuild_nav(mtm);
                continue;
            }
            break;
        }
    }

    fn pick_clipboard_mode(&self, mtm: objc2::MainThreadMarker) {
        let Some(prefs_arc) = self.prefs_arc() else {
            return;
        };
        let alert = NSAlert::new(mtm);
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&NSString::from_str("Clipboard access"));
        alert.setInformativeText(&NSString::from_str(
            "When a program or paste wants the clipboard:",
        ));
        alert.addButtonWithTitle(&NSString::from_str("Ask"));
        alert.addButtonWithTitle(&NSString::from_str("Allow"));
        alert.addButtonWithTitle(&NSString::from_str("Deny"));
        let response = alert.runModal();
        let mode = if response == NSAlertFirstButtonReturn {
            "ask"
        } else if response == NSAlertSecondButtonReturn {
            "allow"
        } else {
            "deny"
        };
        let mut prefs = prefs_arc.lock().clone();
        prefs.clipboard_access = mode.into();
        let _ = terminal_prefs::save_prefs(&prefs);
        *prefs_arc.lock() = prefs;
    }

    fn sync_from_prefs(&self) {
        if let Some(prefs) = self.prefs_arc() {
            let p = prefs.lock();
            self.ivars().tree_open.set(p.file_tree_open);
        }
        if let Some(mtm) = objc2::MainThreadMarker::new() {
            self.rebuild_nav(mtm);
        }
        self.reload_tree();
        self.layout_chrome();
    }

    fn build_update_screen(&self, mtm: objc2::MainThreadMarker, root: &NSView) {
        let dim = NSView::new(mtm);
        paint_rgba(&dim, 0.08, 0.09, 0.11, 0.55);
        dim.setHidden(true);
        root.addSubview(&dim);
        self.ivars()
            .update_dim
            .set(Retained::as_ptr(&dim) as *mut NSView);

        let card = NSView::new(mtm);
        paint_opaque(&card, 0.98, 0.97, 0.94);
        dim.addSubview(&card);
        self.ivars()
            .update_card
            .set(Retained::as_ptr(&card) as *mut NSView);

        let title = unsafe { NSTextField::new(mtm) };
        title.setEditable(false);
        title.setBezeled(false);
        title.setDrawsBackground(false);
        title.setStringValue(&NSString::from_str("Check for Updates"));
        card.addSubview(&title);
        self.ivars()
            .update_title
            .set(Retained::as_ptr(&title) as *mut NSTextField);

        let body = unsafe { NSTextField::new(mtm) };
        body.setEditable(false);
        body.setBezeled(false);
        body.setDrawsBackground(false);
        body.setStringValue(&NSString::from_str(""));
        card.addSubview(&body);
        self.ivars()
            .update_body
            .set(Retained::as_ptr(&body) as *mut NSTextField);

        let primary = Self::make_button(mtm, "Download");
        self.wire(&primary, sel!(updatePrimary:));
        card.addSubview(&primary);
        self.ivars()
            .update_primary
            .set(Retained::as_ptr(&primary) as *mut NSButton);

        let secondary = Self::make_button(mtm, "Close");
        self.wire(&secondary, sel!(updateSecondary:));
        card.addSubview(&secondary);
        self.ivars()
            .update_secondary
            .set(Retained::as_ptr(&secondary) as *mut NSButton);

        std::mem::forget(dim);
        std::mem::forget(card);
        std::mem::forget(title);
        std::mem::forget(body);
        std::mem::forget(primary);
        std::mem::forget(secondary);
    }

    fn layout_update_screen(&self, w: f64, h: f64) {
        let Some(dim) = ptr_view(self.ivars().update_dim.get()) else {
            return;
        };
        dim.setFrame(NSRect {
            origin: NSPoint { x: 0.0, y: 0.0 },
            size: NSSize {
                width: w,
                height: h,
            },
        });
        let card_w = 420.0_f64.min(w - 40.0).max(280.0);
        let card_h = 220.0_f64.min(h - 40.0).max(160.0);
        if let Some(card) = ptr_view(self.ivars().update_card.get()) {
            card.setFrame(NSRect {
                origin: NSPoint {
                    x: ((w - card_w) * 0.5).max(12.0),
                    y: ((h - card_h) * 0.5).max(12.0),
                },
                size: NSSize {
                    width: card_w,
                    height: card_h,
                },
            });
        }
        if let Some(title) = ptr_field(self.ivars().update_title.get()) {
            title.setFrame(NSRect {
                origin: NSPoint { x: 20.0, y: 16.0 },
                size: NSSize {
                    width: card_w - 40.0,
                    height: 28.0,
                },
            });
        }
        if let Some(body) = ptr_field(self.ivars().update_body.get()) {
            body.setFrame(NSRect {
                origin: NSPoint { x: 20.0, y: 52.0 },
                size: NSSize {
                    width: card_w - 40.0,
                    height: card_h - 110.0,
                },
            });
        }
        let btn_y = card_h - 44.0;
        if let Some(secondary) = ptr_button(self.ivars().update_secondary.get()) {
            secondary.setFrame(NSRect {
                origin: NSPoint { x: 20.0, y: btn_y },
                size: NSSize {
                    width: 100.0,
                    height: 28.0,
                },
            });
        }
        if let Some(primary) = ptr_button(self.ivars().update_primary.get()) {
            primary.setFrame(NSRect {
                origin: NSPoint {
                    x: card_w - 140.0,
                    y: btn_y,
                },
                size: NSSize {
                    width: 120.0,
                    height: 28.0,
                },
            });
        }
    }

    fn show_update_screen(&self) {
        UPDATE_SESSION.store(true, Ordering::Release);
        *UPDATE_PHASE.lock() = UpdatePhase::Checking;
        if let Some(dim) = ptr_view(self.ivars().update_dim.get()) {
            dim.setHidden(false);
            self.ns().addSubview(dim);
        }
        self.render_update_phase();
        let Some(app) = self.app_handle() else {
            return;
        };
        tauri::async_runtime::spawn(async move {
            let result = updater::check_for_updates().await;
            DispatchQueue::main().exec_async(move || {
                if !UPDATE_SESSION.load(Ordering::Acquire) {
                    return;
                }
                *UPDATE_PHASE.lock() = UpdatePhase::Result(result);
                if let Some(wb) = workbench_ref() {
                    wb.render_update_phase();
                }
            });
        });
        let _ = app;
    }

    fn hide_update_screen(&self) {
        UPDATE_SESSION.store(false, Ordering::Release);
        *UPDATE_PHASE.lock() = UpdatePhase::Hidden;
        if let Some(dim) = ptr_view(self.ivars().update_dim.get()) {
            dim.setHidden(true);
        }
    }

    fn render_update_phase(&self) {
        let phase = UPDATE_PHASE.lock().clone();
        let (body, primary, primary_hidden, secondary) = match &phase {
            UpdatePhase::Hidden => return,
            UpdatePhase::Checking => (
                "Checking for updates…".to_string(),
                "",
                true,
                "Close",
            ),
            UpdatePhase::Result(UpdateCheckResult::UpToDate { current, .. }) => (
                format!("You're up to date ({current})."),
                "",
                true,
                "Close",
            ),
            UpdatePhase::Result(UpdateCheckResult::Error { message }) => {
                (message.clone(), "", true, "Close")
            }
            UpdatePhase::Result(UpdateCheckResult::Unsupported {
                latest,
                ..
            }) => (
                format!(
                    "Version {latest} is available. In-app install is only supported on macOS — open the release page."
                ),
                "Open release",
                false,
                "Close",
            ),
            UpdatePhase::Result(UpdateCheckResult::Available {
                current,
                latest,
                notes,
                ..
            }) => {
                let mut text = format!("Update available: {latest} (you have {current}).");
                if let Some(n) = notes {
                    if !n.trim().is_empty() {
                        text.push_str("\n\n");
                        text.push_str(n.trim());
                    }
                }
                (text, "Download", false, "Close")
            }
            UpdatePhase::Downloading { result, progress } => {
                let latest = match result {
                    UpdateCheckResult::Available { latest, .. } => latest.as_str(),
                    _ => "update",
                };
                (
                    format!("Downloading {latest}…\n{progress}"),
                    "",
                    true,
                    "Cancel",
                )
            }
            UpdatePhase::Ready {
                result,
                install_error,
                ..
            } => {
                let latest = match result {
                    UpdateCheckResult::Available { latest, .. } => latest.as_str(),
                    _ => "update",
                };
                let mut text =
                    format!("Version {latest} is ready to install. Paiku will restart after install.");
                if let Some(err) = install_error {
                    text.push_str("\n\n");
                    text.push_str(err);
                }
                (text, "Install & Restart", false, "Close")
            }
            UpdatePhase::Installing { .. } => (
                "Installing and restarting…".to_string(),
                "",
                true,
                "Close",
            ),
            UpdatePhase::ActionError { message, result } => {
                let can_retry = matches!(result, Some(UpdateCheckResult::Available { .. }));
                (
                    message.clone(),
                    if can_retry { "Retry download" } else { "" },
                    !can_retry,
                    "Close",
                )
            }
        };
        if let Some(field) = ptr_field(self.ivars().update_body.get()) {
            field.setStringValue(&NSString::from_str(&body));
        }
        if let Some(btn) = ptr_button(self.ivars().update_primary.get()) {
            btn.setHidden(primary_hidden || primary.is_empty());
            if !primary.is_empty() {
                btn.setTitle(&NSString::from_str(primary));
            }
        }
        if let Some(btn) = ptr_button(self.ivars().update_secondary.get()) {
            btn.setTitle(&NSString::from_str(secondary));
            btn.setHidden(matches!(phase, UpdatePhase::Installing { .. }));
        }
        let bounds = self.ns().bounds();
        self.layout_update_screen(bounds.size.width, bounds.size.height);
    }

    fn update_primary_action(&self) {
        let phase = UPDATE_PHASE.lock().clone();
        match phase {
            UpdatePhase::Result(UpdateCheckResult::Available {
                asset_url,
                asset_digest,
                ..
            })
            | UpdatePhase::ActionError {
                result: Some(UpdateCheckResult::Available {
                    asset_url,
                    asset_digest,
                    ..
                }),
                ..
            } => {
                let result = match UPDATE_PHASE.lock().clone() {
                    UpdatePhase::Result(r) => r,
                    UpdatePhase::ActionError {
                        result: Some(r), ..
                    } => r,
                    _ => return,
                };
                *UPDATE_PHASE.lock() = UpdatePhase::Downloading {
                    result: result.clone(),
                    progress: "Starting download…".into(),
                };
                self.render_update_phase();
                let Some(app) = self.app_handle() else {
                    return;
                };
                let digest = asset_digest.clone();
                let url = asset_url.clone();
                tauri::async_runtime::spawn(async move {
                    let cancel = app.state::<Arc<DownloadCancelState>>();
                    let outcome = updater::download_update(
                        app.clone(),
                        cancel,
                        url,
                        digest,
                    )
                    .await;
                    DispatchQueue::main().exec_async(move || {
                        if !UPDATE_SESSION.load(Ordering::Acquire) {
                            return;
                        }
                        match outcome {
                            Ok(done) => {
                                *UPDATE_PHASE.lock() = UpdatePhase::Ready {
                                    result,
                                    dmg_path: done.path,
                                    install_error: None,
                                };
                            }
                            Err(message) => {
                                if message.to_ascii_lowercase().contains("cancel") {
                                    if let Some(wb) = workbench_ref() {
                                        wb.hide_update_screen();
                                    }
                                    return;
                                }
                                *UPDATE_PHASE.lock() = UpdatePhase::ActionError {
                                    message,
                                    result: Some(result),
                                };
                            }
                        }
                        if let Some(wb) = workbench_ref() {
                            wb.render_update_phase();
                        }
                    });
                });
            }
            UpdatePhase::Result(UpdateCheckResult::Unsupported { release_url, .. }) => {
                let url = release_url.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = updater::open_release_page(url).await;
                });
            }
            UpdatePhase::Ready {
                result,
                dmg_path,
                ..
            } => {
                *UPDATE_PHASE.lock() = UpdatePhase::Installing {
                    result: result.clone(),
                    dmg_path: dmg_path.clone(),
                };
                self.render_update_phase();
                let Some(app) = self.app_handle() else {
                    return;
                };
                let restart = self.restart_state_snapshot();
                let dmg_for_err = dmg_path.clone();
                tauri::async_runtime::spawn(async move {
                    let outcome =
                        updater::install_and_restart(app.clone(), dmg_path, restart).await;
                    if let Err(message) = outcome {
                        DispatchQueue::main().exec_async(move || {
                            *UPDATE_PHASE.lock() = UpdatePhase::Ready {
                                result,
                                dmg_path: dmg_for_err,
                                install_error: Some(message),
                            };
                            if let Some(wb) = workbench_ref() {
                                wb.render_update_phase();
                            }
                        });
                    }
                });
            }
            _ => {}
        }
    }

    fn update_secondary_action(&self) {
        let phase = UPDATE_PHASE.lock().clone();
        match phase {
            UpdatePhase::Downloading { .. } => {
                if let Some(app) = self.app_handle() {
                    let cancel = Arc::clone(&app.state::<Arc<DownloadCancelState>>());
                    if let Some(path) = cancel.request_cancel() {
                        tauri::async_runtime::spawn(async move {
                            let _ = tokio::fs::remove_file(path).await;
                        });
                    }
                }
                self.hide_update_screen();
            }
            UpdatePhase::Installing { .. } => {}
            _ => self.hide_update_screen(),
        }
    }

    fn restart_state_snapshot(&self) -> RestartState {
        let list = self.sessions().map(|s| s.list()).unwrap_or_default();
        let active_id = self.active_session_id();
        let active_index = active_id
            .as_ref()
            .and_then(|id| list.iter().position(|s| &s.id == id))
            .unwrap_or(0);
        RestartState {
            version: 1,
            route: "/terminal".into(),
            terminals: list
                .iter()
                .map(|s| crate::restart_state::RestartTerminal {
                    title: s.title.clone(),
                    cwd: None,
                })
                .collect(),
            active_index,
            saved_at: chrono::Utc::now().to_rfc3339(),
        }
    }
}

fn workbench_ref() -> Option<&'static WorkbenchView> {
    let ptr = WORKBENCH.load(Ordering::Acquire);
    if ptr.is_null() {
        None
    } else {
        Some(unsafe { &*(ptr as *const WorkbenchView) })
    }
}

fn ptr_view(p: *mut NSView) -> Option<&'static NSView> {
    if p.is_null() {
        None
    } else {
        Some(unsafe { &*p })
    }
}

fn ptr_scroll(p: *mut NSScrollView) -> Option<&'static NSScrollView> {
    if p.is_null() {
        None
    } else {
        Some(unsafe { &*p })
    }
}

fn ptr_text(p: *mut NSTextView) -> Option<&'static NSTextView> {
    if p.is_null() {
        None
    } else {
        Some(unsafe { &*p })
    }
}

fn ptr_field(p: *mut NSTextField) -> Option<&'static NSTextField> {
    if p.is_null() {
        None
    } else {
        Some(unsafe { &*p })
    }
}

fn ptr_button(p: *mut NSButton) -> Option<&'static NSButton> {
    if p.is_null() {
        None
    } else {
        Some(unsafe { &*p })
    }
}

fn paint_opaque(view: &NSView, r: f64, g: f64, b: f64) {
    view.setWantsLayer(true);
    let color = NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0);
    if let Some(layer) = view.layer() {
        unsafe {
            let cg: *const std::ffi::c_void = msg_send![&*color, CGColor];
            let _: () = msg_send![&*layer, setBackgroundColor: cg];
        }
    }
}

fn paint_rgba(view: &NSView, r: f64, g: f64, b: f64, a: f64) {
    view.setWantsLayer(true);
    let color = NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, a);
    if let Some(layer) = view.layer() {
        unsafe {
            let cg: *const std::ffi::c_void = msg_send![&*color, CGColor];
            let _: () = msg_send![&*layer, setBackgroundColor: cg];
        }
    }
}

fn dirs_next_home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Like `f64::clamp` but never panics when `max < min` (zero-sized first layout).
fn safe_clamp(value: f64, min: f64, max: f64) -> f64 {
    if !value.is_finite() {
        return min.min(max).max(0.0);
    }
    if max < min {
        return max.max(0.0);
    }
    value.clamp(min, max)
}

#[cfg(test)]
mod layout_tests {
    use super::safe_clamp;

    #[test]
    fn safe_clamp_handles_inverted_range() {
        assert_eq!(safe_clamp(220.0, 140.0, 0.0), 0.0);
        assert_eq!(safe_clamp(220.0, 140.0, 200.0), 200.0);
        assert_eq!(safe_clamp(150.0, 140.0, 200.0), 150.0);
        assert_eq!(safe_clamp(100.0, 140.0, 200.0), 140.0);
    }
}

fn find_webview(content: &NSView) -> Option<Retained<NSView>> {
    let subs = content.subviews();
    for i in 0..subs.count() {
        let view = subs.objectAtIndex(i);
        if view.class().name().to_string_lossy().contains("WebView") {
            return Some(view);
        }
    }
    None
}

/// Activate/deactivate the native Terminal workbench. Returns true on macOS.
///
/// Must run AppKit mutations on the main thread. `chrome_obscured` is ignored for
/// visibility — Update uses a native screen over Ghostty instead of swapping WKWebView.
pub fn set_route_active(
    app: &AppHandle,
    window: &WebviewWindow,
    sessions: &Arc<TerminalSessions>,
    surface: &Arc<SurfaceHub>,
    prefs: &Arc<Mutex<TerminalPrefs>>,
    active: bool,
    chrome_obscured: bool,
) -> bool {
    let _ = chrome_obscured;
    if objc2::MainThreadMarker::new().is_some() {
        return set_route_active_on_main(app, window, sessions, surface, prefs, active);
    }
    let app = app.clone();
    let window = window.clone();
    let sessions = Arc::clone(sessions);
    let surface = Arc::clone(surface);
    let prefs = Arc::clone(prefs);
    let out = Arc::new(Mutex::new(false));
    let out_main = Arc::clone(&out);
    DispatchQueue::main().exec_sync(move || {
        *out_main.lock() = set_route_active_on_main(
            &app,
            &window,
            &sessions,
            &surface,
            &prefs,
            active,
        );
    });
    let ok = *out.lock();
    ok
}

fn set_route_active_on_main(
    app: &AppHandle,
    window: &WebviewWindow,
    sessions: &Arc<TerminalSessions>,
    surface: &Arc<SurfaceHub>,
    prefs: &Arc<Mutex<TerminalPrefs>>,
    active: bool,
) -> bool {
    let show = active;
    ROUTE_ACTIVE.store(active, Ordering::Release);

    let Ok(content_ptr) = window.ns_view() else {
        return false;
    };
    if content_ptr.is_null() {
        return false;
    }
    let content = unsafe { &*(content_ptr as *const NSView) };
    let Some(mtm) = objc2::MainThreadMarker::new() else {
        return false;
    };

    if WORKBENCH.load(Ordering::Acquire).is_null() {
        let view = WorkbenchView::create(mtm);
        view.ivars()
            .app
            .set(Box::into_raw(Box::new(app.clone())) as *mut _);
        view.ivars()
            .sessions
            .set(Box::into_raw(Box::new(Arc::clone(sessions))) as *mut _);
        view.ivars()
            .surface
            .set(Box::into_raw(Box::new(Arc::clone(surface))) as *mut _);
        view.ivars()
            .prefs
            .set(Box::into_raw(Box::new(Arc::clone(prefs))) as *mut _);
        view.build_chrome(mtm);
        content.addSubview(view.ns());
        WORKBENCH.store(Retained::as_ptr(&view) as *mut _, Ordering::Release);
        std::mem::forget(view);
    }

    let wb_ptr = WORKBENCH.load(Ordering::Acquire);
    if wb_ptr.is_null() {
        return false;
    }
    let wb = unsafe { &*(wb_ptr as *const WorkbenchView) };

    if show {
        // Hide WKWebView entirely — opaque workbench owns the route.
        if let Some(wv) = find_webview(content) {
            wv.setHidden(true);
        }
        wb.ns().setHidden(false);
        wb.ns().setFrame(content.bounds());
        content.addSubview(wb.ns());
        wb.sync_from_prefs();
        if sessions.list().is_empty() {
            wb.create_tab();
        } else if wb.active_session_id().is_none() {
            if let Some(first) = sessions.list().first() {
                wb.set_active_session_id(Some(first.id.clone()));
            }
            wb.rebuild_tabs(mtm);
            wb.layout_chrome();
        } else {
            wb.rebuild_tabs(mtm);
            wb.layout_chrome();
        }
        wb.ns().setNeedsLayout(true);
        wb.ns().layoutSubtreeIfNeeded();
    } else {
        wb.hide_update_screen();
        #[cfg(ghostty_kit)]
        surface.hide_ghostty();
        wb.ns().setHidden(true);
        if let Some(wv) = find_webview(content) {
            wv.setHidden(false);
            content.addSubview(&wv);
        } else if content_is_webview(content) {
            content.setHidden(false);
        }
    }
    true
}

fn content_is_webview(content: &NSView) -> bool {
    content
        .class()
        .name()
        .to_string_lossy()
        .contains("WebView")
}

pub fn is_route_active() -> bool {
    ROUTE_ACTIVE.load(Ordering::Acquire)
}

pub fn refresh_workspace(prefs: &Arc<Mutex<TerminalPrefs>>, sessions: &Arc<TerminalSessions>) {
    let ptr = WORKBENCH.load(Ordering::Acquire);
    if ptr.is_null() || !ROUTE_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let wb = unsafe { &*(ptr as *const WorkbenchView) };
    *TREE_REL_CWD.lock() = String::new();
    if let Some(cwd) = prefs.lock().workspace_cwd.clone() {
        if let Some(id) = wb.active_session_id() {
            let _ = sessions.cd(&id, Some(Path::new(&cwd)));
        }
    }
    wb.sync_from_prefs();
}

/// Open the native preferences alert (menu Preferences… while Terminal is active).
pub fn open_preferences() {
    let Some(wb) = workbench_ref() else {
        return;
    };
    if !ROUTE_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    wb.show_preferences();
}

/// Native Update screen over the workbench (keeps Ghostty visible underneath).
pub fn open_update_screen() {
    let open = || {
        let Some(wb) = workbench_ref() else {
            return false;
        };
        if !ROUTE_ACTIVE.load(Ordering::Acquire) {
            return false;
        }
        wb.show_update_screen();
        true
    };
    if objc2::MainThreadMarker::new().is_some() {
        let _ = open();
        return;
    }
    DispatchQueue::main().exec_async(move || {
        let _ = open();
    });
}

/// True when the native Update screen handled the request.
pub fn try_open_update_screen() -> bool {
    if !ROUTE_ACTIVE.load(Ordering::Acquire) || WORKBENCH.load(Ordering::Acquire).is_null() {
        return false;
    }
    if objc2::MainThreadMarker::new().is_some() {
        if let Some(wb) = workbench_ref() {
            wb.show_update_screen();
            return true;
        }
        return false;
    }
    let opened = Arc::new(Mutex::new(false));
    let opened_main = Arc::clone(&opened);
    DispatchQueue::main().exec_sync(move || {
        if let Some(wb) = workbench_ref() {
            wb.show_update_screen();
            *opened_main.lock() = true;
        }
    });
    let ok = *opened.lock();
    ok
}

const THEME_CYCLE: &[&str] = &[
    "paiku-soft",
    "light-plus",
    "quiet-light",
    "dark-plus",
    "solarized-dark",
    "monokai",
];

fn next_theme_preset(current: &str) -> terminal_prefs::TerminalTheme {
    let idx = THEME_CYCLE.iter().position(|id| *id == current).unwrap_or(0);
    let next = THEME_CYCLE[(idx + 1) % THEME_CYCLE.len()];
    terminal_prefs::preset_theme(next).unwrap_or_else(|| {
        terminal_prefs::preset_theme("paiku-soft").expect("paiku-soft")
    })
}

/// Respect clipboard prefs for Ghostty paste / OSC-52. Returns whether to allow.
pub fn allow_clipboard_read() -> bool {
    let ptr = WORKBENCH.load(Ordering::Acquire);
    let mode = if ptr.is_null() {
        "ask".to_string()
    } else {
        let wb = unsafe { &*(ptr as *const WorkbenchView) };
        wb.prefs_arc()
            .map(|p| p.lock().clipboard_access.clone())
            .unwrap_or_else(|| "ask".into())
    };
    match mode.as_str() {
        "allow" => true,
        "deny" => false,
        _ => prompt_clipboard_ask(),
    }
}

fn prompt_clipboard_ask() -> bool {
    let Some(mtm) = objc2::MainThreadMarker::new() else {
        return false;
    };
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str("Paste into the terminal?"));
    alert.setInformativeText(&NSString::from_str(
        "A program or paste wants to read the clipboard.",
    ));
    alert.addButtonWithTitle(&NSString::from_str("Allow once"));
    alert.addButtonWithTitle(&NSString::from_str("Always allow"));
    alert.addButtonWithTitle(&NSString::from_str("Don’t allow"));
    let response = alert.runModal();
    if response == NSAlertFirstButtonReturn {
        return true;
    }
    if response == NSAlertSecondButtonReturn {
        let ptr = WORKBENCH.load(Ordering::Acquire);
        if !ptr.is_null() {
            let wb = unsafe { &*(ptr as *const WorkbenchView) };
            if let Some(prefs_arc) = wb.prefs_arc() {
                let mut prefs = prefs_arc.lock().clone();
                prefs.clipboard_access = "allow".into();
                let _ = terminal_prefs::save_prefs(&prefs);
                *prefs_arc.lock() = prefs;
            }
        }
        return true;
    }
    false
}
