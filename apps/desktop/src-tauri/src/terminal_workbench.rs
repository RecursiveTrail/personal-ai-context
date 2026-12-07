//! Native AppKit Terminal workbench (macOS).
//!
//! When `#/terminal` is active, WKWebView is hidden and this view owns tabs,
//! workspace tree/preview, and Ghostty in a dedicated pane (no overlay war).

#![cfg(target_os = "macos")]

use crate::terminal::TerminalSessions;
use crate::terminal_prefs::{self, TerminalPrefs};
use crate::terminal_surface::{SurfaceBounds, SurfaceHub, DEFAULT_ANSI};
use crate::workspace_fs::{self, EntryKind, FileContent};
use objc2::rc::Retained;
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadOnly};
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSAlertStyle,
    NSAlertThirdButtonReturn, NSBezelStyle, NSButton, NSControlSize, NSScrollView, NSSplitView,
    NSSplitViewDividerStyle, NSTextField, NSTextView, NSView,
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

struct WorkbenchIvars {
    app: Cell<*mut std::ffi::c_void>,
    sessions: Cell<*mut std::ffi::c_void>,
    surface: Cell<*mut std::ffi::c_void>,
    prefs: Cell<*mut std::ffi::c_void>,
    nav_bar: Cell<*mut NSView>,
    tab_bar: Cell<*mut NSView>,
    split: Cell<*mut NSSplitView>,
    tree_scroll: Cell<*mut NSScrollView>,
    tree_stack: Cell<*mut NSView>,
    term_pane: Cell<*mut NSView>,
    preview_scroll: Cell<*mut NSScrollView>,
    preview: Cell<*mut NSTextView>,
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
            split: Cell::new(ptr::null_mut()),
            tree_scroll: Cell::new(ptr::null_mut()),
            tree_stack: Cell::new(ptr::null_mut()),
            term_pane: Cell::new(ptr::null_mut()),
            preview_scroll: Cell::new(ptr::null_mut()),
            preview: Cell::new(ptr::null_mut()),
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
        let nav = NSView::new(mtm);
        root.addSubview(&nav);
        self.ivars()
            .nav_bar
            .set(Retained::as_ptr(&nav) as *mut NSView);

        let tab = NSView::new(mtm);
        root.addSubview(&tab);
        self.ivars()
            .tab_bar
            .set(Retained::as_ptr(&tab) as *mut NSView);

        let split = unsafe { NSSplitView::new(mtm) };
        split.setVertical(true);
        split.setDividerStyle(NSSplitViewDividerStyle::Thin);
        root.addSubview(&split);
        self.ivars()
            .split
            .set(Retained::as_ptr(&split) as *mut NSSplitView);

        let tree_scroll = unsafe { NSScrollView::new(mtm) };
        tree_scroll.setHasVerticalScroller(true);
        let tree_stack = NSView::new(mtm);
        unsafe {
            tree_scroll.setDocumentView(Some(&tree_stack));
        }
        split.addSubview(&tree_scroll);
        self.ivars()
            .tree_scroll
            .set(Retained::as_ptr(&tree_scroll) as *mut NSScrollView);
        self.ivars()
            .tree_stack
            .set(Retained::as_ptr(&tree_stack) as *mut NSView);

        let term = NSView::new(mtm);
        split.addSubview(&term);
        self.ivars()
            .term_pane
            .set(Retained::as_ptr(&term) as *mut NSView);

        let preview_scroll = unsafe { NSScrollView::new(mtm) };
        preview_scroll.setHasVerticalScroller(true);
        let preview = unsafe { NSTextView::new(mtm) };
        preview.setEditable(false);
        unsafe {
            preview_scroll.setDocumentView(Some(&preview));
        }
        split.addSubview(&preview_scroll);
        self.ivars()
            .preview_scroll
            .set(Retained::as_ptr(&preview_scroll) as *mut NSScrollView);
        self.ivars()
            .preview
            .set(Retained::as_ptr(&preview) as *mut NSTextView);

        std::mem::forget(nav);
        std::mem::forget(tab);
        std::mem::forget(split);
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
        let pw = safe_clamp(self.ivars().preview_width.get(), 120.0, w * 0.45);
        if let Some(split) = ptr_split(self.ivars().split.get()) {
            split.setFrame(NSRect {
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
        let term_w = (w - tw - pw).max(120.0);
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
            prev.setFrame(NSRect {
                origin: NSPoint {
                    x: tw + term_w,
                    y: 0.0,
                },
                size: NSSize {
                    width: pw,
                    height: body_h,
                },
            });
        }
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
        {
            let _ = bounds;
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
}

fn ptr_view(p: *mut NSView) -> Option<&'static NSView> {
    if p.is_null() {
        None
    } else {
        Some(unsafe { &*p })
    }
}

fn ptr_split(p: *mut NSSplitView) -> Option<&'static NSSplitView> {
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
/// Must run AppKit mutations on the main thread. Tauri commands often arrive
/// off-main; returning early left the workbench covering Update dialog buttons.
pub fn set_route_active(
    app: &AppHandle,
    window: &WebviewWindow,
    sessions: &Arc<TerminalSessions>,
    surface: &Arc<SurfaceHub>,
    prefs: &Arc<Mutex<TerminalPrefs>>,
    active: bool,
    chrome_obscured: bool,
) -> bool {
    if objc2::MainThreadMarker::new().is_some() {
        return set_route_active_on_main(
            app,
            window,
            sessions,
            surface,
            prefs,
            active,
            chrome_obscured,
        );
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
            chrome_obscured,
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
    chrome_obscured: bool,
) -> bool {
    let show = active && !chrome_obscured;
    // Route "active for Terminal features" even while chrome is obscured, so
    // prefs/paste helpers still know we own Terminal — but the view is hidden.
    ROUTE_ACTIVE.store(active && !chrome_obscured, Ordering::Release);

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
        // Cover the webview with the workbench.
        if let Some(wv) = find_webview(content) {
            wv.setHidden(false);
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
    } else {
        // Update dialog / leave Terminal: Ghostty + workbench must not eat clicks.
        #[cfg(ghostty_kit)]
        surface.hide_ghostty();
        wb.ns().setHidden(true);
        // Bring WKWebView above any leftover native siblings for modal hit-testing.
        if let Some(wv) = find_webview(content) {
            wv.setHidden(false);
            content.addSubview(&wv);
        } else if content_is_webview(content) {
            // ns_view() is the WKWebView itself — just keep workbench hidden under it.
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
    let ptr = WORKBENCH.load(Ordering::Acquire);
    if ptr.is_null() || !ROUTE_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let wb = unsafe { &*(ptr as *const WorkbenchView) };
    wb.show_preferences();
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
