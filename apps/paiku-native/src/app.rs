//! Native Paiku application — single AppKit window, no WKWebView.

use crate::state::{AppState, Route};
use crate::ui::connect::ConnectController;
use crate::ui::menus::{self, MenuActions};
use crate::ui::prefs::PrefsController;
use crate::ui::shelves::ShelvesController;
use crate::ui::skills::SkillsController;
use crate::ui::terminal::TerminalController;
use crate::ui::widgets::{paint_cream, rounded_button};
use paiku_host::terminal_prefs;
use crate::updater;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{
    define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSButton, NSOpenPanel,
    NSView, NSWindow, NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{
    NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL,
};
use paiku_host::{resolve_startup_pack, Host, DEFAULT_HTTP_ADDR};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::Arc;

struct AppIvars {
    state: RefCell<Option<Arc<AppState>>>,
    window: RefCell<Option<Retained<NSWindow>>>,
    content: RefCell<Option<Retained<NSView>>>,
    nav: RefCell<Option<Retained<NSView>>>,
    terminal: RefCell<Option<TerminalController>>,
    shelves: RefCell<Option<ShelvesController>>,
    skills: RefCell<Option<SkillsController>>,
    connect: RefCell<Option<ConnectController>>,
    prefs: RefCell<Option<PrefsController>>,
    runtime: RefCell<Option<tokio::runtime::Runtime>>,
    /// Prevents RefCell panic when setFrame → windowDidResize re-enters layout.
    layouting: Cell<bool>,
    bootstrapping: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PaikuAppDelegate"]
    #[ivars = AppIvars]
    struct AppDelegate;

    unsafe impl NSObjectProtocol for AppDelegate {}

    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &NSNotification) {
            self.bootstrap();
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _notification: &NSNotification) {
            if let Some(state) = self.ivars().state.borrow().clone() {
                state.save_session();
            }
        }

        #[unsafe(method(applicationSupportsSecureRestorableState:))]
        fn supports_secure_restorable_state(&self, _app: &NSApplication) -> bool {
            true
        }
    }

    unsafe impl NSWindowDelegate for AppDelegate {
        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _notification: &NSNotification) {
            if self.ivars().bootstrapping.get() || self.ivars().layouting.get() {
                return;
            }
            self.layout_chrome();
        }
    }

    impl AppDelegate {
        #[unsafe(method(changePackFolder:))]
        fn change_pack_folder(&self, _sender: Option<&AnyObject>) {
            self.pick_directory(|this, path| {
                if let Some(state) = this.ivars().state.borrow().clone() {
                    let _ = state.host.set_pack_path(&path.display().to_string());
                    let _ = paiku_host::paiku_config::set_pack_path_persisted(&path);
                    if let Some(connect) = this.ivars().connect.borrow_mut().as_mut() {
                        connect.reload();
                    }
                }
            });
        }

        #[unsafe(method(openTerminalFolder:))]
        fn open_terminal_folder(&self, _sender: Option<&AnyObject>) {
            self.pick_directory(|this, path| {
                if let Some(term) = this.ivars().terminal.borrow_mut().as_mut() {
                    term.set_workspace(path);
                }
                this.show_route(Route::Terminal);
            });
        }

        #[unsafe(method(openPackFolder:))]
        fn open_pack_folder(&self, _sender: Option<&AnyObject>) {
            if let Some(state) = self.ivars().state.borrow().clone() {
                let path = state.host.pack_path();
                let _ = std::process::Command::new("open").arg(&path).status();
            }
        }

        #[unsafe(method(checkForUpdates:))]
        fn check_for_updates(&self, _sender: Option<&AnyObject>) {
            let runtime = self.ivars().runtime.borrow();
            let Some(rt) = runtime.as_ref() else { return };
            // Snapshot tab titles/cwds for restart state if we download.
            let snapshot = self.ivars().state.borrow().as_ref().map(|s| {
                let tabs: Vec<(String, Option<String>)> = s
                    .tabs
                    .lock()
                    .iter()
                    .map(|t| (t.title.clone(), Some(t.cwd.display().to_string())))
                    .collect();
                let route = s.route.lock().as_str().to_string();
                let active = s
                    .focused_tab_id
                    .lock()
                    .as_ref()
                    .and_then(|id| {
                        s.tabs
                            .lock()
                            .iter()
                            .position(|t| &t.id == id)
                    })
                    .unwrap_or(0);
                (tabs, route, active)
            });
            rt.spawn(async move {
                match updater::check_for_updates().await {
                    Ok(result) => {
                        if result.newer {
                            if let Some(url) = result.dmg_url.clone() {
                                match updater::download_dmg(&url).await {
                                    Ok(dmg) => {
                                        DispatchQueue::main().exec_async(move || {
                                            if let Some((tabs, route, active)) = snapshot {
                                                match updater::prepare_install_and_restart(
                                                    &dmg, tabs, &route, active,
                                                ) {
                                                    Ok(()) => {
                                                        // Helper installs after exit.
                                                    }
                                                    Err(err) => {
                                                        let _ = updater::open_path(&dmg);
                                                        show_alert(
                                                            "Updates",
                                                            &format!(
                                                                "Downloaded {} but auto-install failed ({err}).
Opened the DMG — drag Paiku to Applications, then relaunch.",
                                                                result.tag
                                                            ),
                                                        );
                                                    }
                                                }
                                            } else {
                                                let _ = updater::open_path(&dmg);
                                                show_alert(
                                                    "Updates",
                                                    &format!(
                                                        "Downloaded {}.
Opened the DMG — drag Paiku to Applications, then relaunch.",
                                                        result.tag
                                                    ),
                                                );
                                            }
                                        });
                                    }
                                    Err(err) => {
                                        let page = result.html_url.clone();
                                        DispatchQueue::main().exec_async(move || {
                                            let _ = updater::open_url(&page);
                                            show_alert(
                                                "Updates",
                                                &format!(
                                                    "Update {} available but download failed: {err}
Opened release page.",
                                                    result.tag
                                                ),
                                            );
                                        });
                                    }
                                }
                            } else {
                                let page = result.html_url.clone();
                                DispatchQueue::main().exec_async(move || {
                                    let _ = updater::open_url(&page);
                                    show_alert(
                                        "Updates",
                                        &format!(
                                            "Update {} available (no matching DMG for this arch).
Opened release page.",
                                            result.tag
                                        ),
                                    );
                                });
                            }
                        } else {
                            DispatchQueue::main().exec_async(move || {
                                show_alert(
                                    "Updates",
                                    &format!("Paiku {} is up to date.", updater::current_version()),
                                );
                            });
                        }
                    }
                    Err(err) => {
                        DispatchQueue::main().exec_async(move || {
                            show_alert("Updates", &format!("Check failed: {err}"));
                        });
                    }
                }
            });
        }

        #[unsafe(method(showPreferences:))]
        fn show_preferences(&self, _sender: Option<&AnyObject>) {
            let prefs = terminal_prefs::load_prefs();
            let auto = self
                .ivars()
                .state
                .borrow()
                .as_ref()
                .map(|s| *s.auto_resume.lock())
                .unwrap_or(true);
            if let Some(panel) = self.ivars().prefs.borrow().as_ref() {
                panel.show(&prefs, auto);
            }
        }

        #[unsafe(method(restorePreviousSession:))]
        fn restore_previous_session(&self, _sender: Option<&AnyObject>) {
            if let Some(term) = self.ivars().terminal.borrow_mut().as_mut() {
                term.restore_previous_session();
            }
            self.show_route(Route::Terminal);
        }

        #[unsafe(method(navTerminal:))]
        fn nav_terminal(&self, _sender: Option<&AnyObject>) {
            self.show_route(Route::Terminal);
        }
        #[unsafe(method(navShelves:))]
        fn nav_shelves(&self, _sender: Option<&AnyObject>) {
            self.show_route(Route::Shelves);
        }
        #[unsafe(method(navSkills:))]
        fn nav_skills(&self, _sender: Option<&AnyObject>) {
            self.show_route(Route::Skills);
        }
        #[unsafe(method(navConnect:))]
        fn nav_connect(&self, _sender: Option<&AnyObject>) {
            self.show_route(Route::Connect);
        }

        #[unsafe(method(termOpen:))]
        fn term_open(&self, _sender: Option<&AnyObject>) {
            self.pick_directory(|this, path| {
                if let Some(term) = this.ivars().terminal.borrow_mut().as_mut() {
                    term.set_workspace(path);
                }
                this.show_route(crate::state::Route::Terminal);
            });
        }
        #[unsafe(method(termClear:))]
        fn term_clear(&self, _sender: Option<&AnyObject>) {
            if let Some(term) = self.ivars().terminal.borrow_mut().as_mut() {
                term.clear_workspace();
            }
        }
        #[unsafe(method(termTree:))]
        fn term_tree(&self, _sender: Option<&AnyObject>) {
            if let Some(term) = self.ivars().terminal.borrow_mut().as_mut() {
                term.toggle_tree();
            }
        }
        #[unsafe(method(termAddTab:))]
        fn term_add_tab(&self, _sender: Option<&AnyObject>) {
            if let Some(term) = self.ivars().terminal.borrow_mut().as_mut() {
                term.add_tab();
            }
        }
        #[unsafe(method(shelvesCreate:))]
        fn shelves_create(&self, _sender: Option<&AnyObject>) {
            if let Some(s) = self.ivars().shelves.borrow_mut().as_mut() {
                s.create_note("personal");
            }
        }
        #[unsafe(method(shelvesSave:))]
        fn shelves_save(&self, _sender: Option<&AnyObject>) {
            if let Some(s) = self.ivars().shelves.borrow_mut().as_mut() {
                s.save_current();
            }
        }
        #[unsafe(method(skillsCreate:))]
        fn skills_create(&self, _sender: Option<&AnyObject>) {
            if let Some(s) = self.ivars().skills.borrow_mut().as_mut() {
                s.create_skill();
            }
        }
        #[unsafe(method(skillsSave:))]
        fn skills_save(&self, _sender: Option<&AnyObject>) {
            if let Some(s) = self.ivars().skills.borrow_mut().as_mut() {
                s.save_current();
            }
        }
        #[unsafe(method(connectCopyPrompt:))]
        fn connect_copy_prompt(&self, _sender: Option<&AnyObject>) {
            if let Some(c) = self.ivars().connect.borrow().as_ref() {
                c.copy_prompt();
            }
        }
        #[unsafe(method(connectCopyJson:))]
        fn connect_copy_json(&self, _sender: Option<&AnyObject>) {
            if let Some(c) = self.ivars().connect.borrow().as_ref() {
                c.copy_json();
            }
        }
        #[unsafe(method(shelvesNewShelf:))]
        fn shelves_new_shelf(&self, _sender: Option<&AnyObject>) {
            if let Some(s) = self.ivars().shelves.borrow_mut().as_mut() {
                s.create_in_new_shelf();
            }
        }
        #[unsafe(method(shelvesOpenSelected:))]
        fn shelves_open_selected(&self, _sender: Option<&AnyObject>) {
            if let Some(s) = self.ivars().shelves.borrow_mut().as_mut() {
                s.open_selected_line();
            }
        }
        #[unsafe(method(shelvesOpenShelf:))]
        fn shelves_open_shelf(&self, _sender: Option<&AnyObject>) {
            if let Some(s) = self.ivars().shelves.borrow_mut().as_mut() {
                s.open_selected_shelf();
            }
        }
        #[unsafe(method(shelvesDelete:))]
        fn shelves_delete(&self, _sender: Option<&AnyObject>) {
            if let Some(s) = self.ivars().shelves.borrow_mut().as_mut() {
                s.delete_current();
            }
        }
        #[unsafe(method(skillsDelete:))]
        fn skills_delete(&self, _sender: Option<&AnyObject>) {
            if let Some(s) = self.ivars().skills.borrow_mut().as_mut() {
                s.delete_current();
            }
        }
        #[unsafe(method(skillsOpenSelected:))]
        fn skills_open_selected(&self, _sender: Option<&AnyObject>) {
            if let Some(s) = self.ivars().skills.borrow_mut().as_mut() {
                s.open_selected_line();
            }
        }
        #[unsafe(method(skillsLink:))]
        fn skills_link(&self, _sender: Option<&AnyObject>) {
            self.pick_directory(|this, path| {
                if let Some(s) = this.ivars().skills.borrow_mut().as_mut() {
                    match s.link_to(&path.display().to_string()) {
                        Ok(link) => show_alert("Link to…", &format!("Linked:\n{link}")),
                        Err(err) => show_alert("Link to…", &err),
                    }
                }
            });
        }
        #[unsafe(method(skillsUnlink:))]
        fn skills_unlink(&self, _sender: Option<&AnyObject>) {
            if let Some(s) = self.ivars().skills.borrow_mut().as_mut() {
                match s.unlink_last() {
                    Ok(true) => show_alert("Unlink", "Removed skill link."),
                    Ok(false) => show_alert("Unlink", "Nothing to unlink."),
                    Err(err) => show_alert("Unlink", &err),
                }
            }
        }
        #[unsafe(method(termAddRef:))]
        fn term_add_ref(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow().as_ref() {
                t.add_ref_selected();
            }
        }
        #[unsafe(method(termBindAgent:))]
        fn term_bind_agent(&self, _sender: Option<&AnyObject>) {
            // selected_path field format: "claude:<session-id>" or "codex:<id>" or "cursor:<id>"
            let raw = self
                .ivars()
                .terminal
                .borrow()
                .as_ref()
                .map(|t| t.selected_path_text())
                .unwrap_or_default();
            let Some((kind, id)) = raw.split_once(':') else {
                show_alert(
                    "Bind agent",
                    "Type kind:sessionId in the path field (claude:… / codex:… / cursor:…) then Bind agent.",
                );
                return;
            };
            let kind = kind.trim();
            let id = id.trim();
            if !matches!(kind, "claude" | "codex" | "cursor") || id.is_empty() {
                show_alert("Bind agent", "Use claude:, codex:, or cursor: followed by the session id.");
                return;
            }
            if let Some(state) = self.ivars().state.borrow().as_ref() {
                if let Some(tab_id) = state.focused_tab_id.lock().clone() {
                    state.record_agent_session(&tab_id, kind, id);
                    show_alert("Bind agent", &format!("Bound {kind} session on focused tab."));
                }
            }
        }
        #[unsafe(method(termCloseTab:))]
        fn term_close_tab(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow_mut().as_mut() {
                t.close_focused_tab();
            }
        }
        #[unsafe(method(termFocusTab:))]
        fn term_focus_tab(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow_mut().as_mut() {
                t.focus_tab_number();
            }
        }
        #[unsafe(method(termSelectTab:))]
        fn term_select_tab(&self, sender: Option<&AnyObject>) {
            let idx = sender
                .map(|s| unsafe { objc2::msg_send![s, tag] })
                .unwrap_or(0isize);
            if let Some(t) = self.ivars().terminal.borrow_mut().as_mut() {
                t.focus_tab_at(idx as usize);
            }
        }
        #[unsafe(method(termTreeNarrow:))]
        fn term_tree_narrow(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow_mut().as_mut() {
                t.bump_tree_width(-40.0);
            }
        }
        #[unsafe(method(termTreeWider:))]
        fn term_tree_wider(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow_mut().as_mut() {
                t.bump_tree_width(40.0);
            }
        }
        #[unsafe(method(termPrevNarrow:))]
        fn term_prev_narrow(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow_mut().as_mut() {
                t.bump_preview_width(-40.0);
            }
        }
        #[unsafe(method(termPrevWider:))]
        fn term_prev_wider(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow_mut().as_mut() {
                t.bump_preview_width(40.0);
            }
        }
        #[unsafe(method(termCopyPath:))]
        fn term_copy_path(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow().as_ref() {
                t.copy_selected_path(false);
            }
        }
        #[unsafe(method(termCopyAbs:))]
        fn term_copy_abs(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow().as_ref() {
                t.copy_selected_path(true);
            }
        }
        #[unsafe(method(termReveal:))]
        fn term_reveal(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow().as_ref() {
                t.reveal_selected();
            }
        }
        #[unsafe(method(termOpenFile:))]
        fn term_open_file(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow_mut().as_mut() {
                t.open_selected_file();
            }
        }
        #[unsafe(method(termPreviewAdd:))]
        fn term_preview_add(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow().as_ref() {
                t.preview_add_to_terminal();
            }
        }
        #[unsafe(method(termPreviewCopy:))]
        fn term_preview_copy(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow().as_ref() {
                t.preview_copy_ref();
            }
        }
        #[unsafe(method(prefsSave:))]
        fn prefs_save(&self, _sender: Option<&AnyObject>) {
            if let Some(panel) = self.ivars().prefs.borrow().as_ref() {
                match panel.save_prefs() {
                    Ok(_) => {
                        if let Some(state) = self.ivars().state.borrow().as_ref() {
                            *state.auto_resume.lock() = panel.read_auto_resume();
                            state.save_session();
                        }
                        show_alert("Preferences", "Saved.");
                    }
                    Err(err) => show_alert("Preferences", &err),
                }
            }
        }
        #[unsafe(method(prefsClose:))]
        fn prefs_close(&self, _sender: Option<&AnyObject>) {
            if let Some(panel) = self.ivars().prefs.borrow().as_ref() {
                panel.hide();
            }
        }
    }
);

impl AppDelegate {
    fn bootstrap(&self) {
        self.ivars().bootstrapping.set(true);
        let mtm = MainThreadMarker::from(self);
        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(err) => {
                show_alert("Paiku", &format!("Failed to start runtime: {err}"));
                self.ivars().bootstrapping.set(false);
                return;
            }
        };

        let pack = resolve_startup_pack().unwrap_or_else(|_| {
            paiku_host::default_pack_dir().unwrap_or_else(|_| PathBuf::from("Paiku"))
        });
        let preferred: std::net::SocketAddr = DEFAULT_HTTP_ADDR
            .parse()
            .unwrap_or_else(|_| "127.0.0.1:8787".parse().expect("literal"));
        let (host, bind_warning) = match runtime.block_on(Host::start_preferring(pack, preferred)) {
            Ok(pair) => pair,
            Err(err) => {
                show_alert(
                    "Paiku",
                    &format!(
                        "Could not start the local Capture sync server.\n\n{err}\n\nQuit any other Paiku instance and try again."
                    ),
                );
                self.ivars().bootstrapping.set(false);
                return;
            }
        };
        let state = AppState::new(Arc::new(host));

        let app = NSApplication::sharedApplication(mtm);
        unsafe {
            app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        }
        menus::install_menus(&app, mtm, &MenuActions::standard());

        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable;
        let frame = NSRect::new(NSPoint::new(120.0, 80.0), NSSize::new(1280.0, 800.0));
        let window = unsafe {
            let w = NSWindow::alloc(mtm);
            let w: Retained<NSWindow> = msg_send![
                w,
                initWithContentRect: frame,
                styleMask: style,
                backing: 2usize, // NSBackingStoreBuffered
                defer: false
            ];
            w.setTitle(&NSString::from_str("Paiku"));
            w.setMinSize(NSSize::new(900.0, 560.0));
            w
        };

        let content = unsafe {
            let v = NSView::alloc(mtm);
            let bounds = window
                .contentView()
                .map(|cv| cv.bounds())
                .unwrap_or(frame);
            let v: Retained<NSView> = msg_send![v, initWithFrame: bounds];
            paint_cream(&v);
            window.setContentView(Some(&v));
            v
        };

        let nav = build_nav(mtm, self);
        unsafe {
            content.addSubview(&nav);
        }

        let body = content_body_frame(&content);
        let terminal = TerminalController::new(mtm, state.clone(), body);
        let shelves = ShelvesController::new(mtm, state.clone(), body);
        let skills = SkillsController::new(mtm, state.clone(), body);
        let connect = ConnectController::new(mtm, state.clone(), body);

        unsafe {
            content.addSubview(terminal.view());
            content.addSubview(shelves.view());
            content.addSubview(skills.view());
            content.addSubview(connect.view());
        }

        let prefs = PrefsController::new(mtm);

        *self.ivars().runtime.borrow_mut() = Some(runtime);
        *self.ivars().state.borrow_mut() = Some(state.clone());
        *self.ivars().window.borrow_mut() = Some(window.clone());
        *self.ivars().content.borrow_mut() = Some(content);
        *self.ivars().nav.borrow_mut() = Some(nav);
        *self.ivars().terminal.borrow_mut() = Some(terminal);
        *self.ivars().shelves.borrow_mut() = Some(shelves);
        *self.ivars().skills.borrow_mut() = Some(skills);
        *self.ivars().connect.borrow_mut() = Some(connect);
        *self.ivars().prefs.borrow_mut() = Some(prefs);

        // Wire button targets to this delegate
        let this = self as *const AppDelegate as *const AnyObject;
        unsafe {
            let target = &*this;
            if let Some(t) = self.ivars().terminal.borrow_mut().as_mut() {
                t.wire_actions(target);
            }
            if let Some(s) = self.ivars().shelves.borrow().as_ref() {
                s.wire_actions(target);
            }
            if let Some(s) = self.ivars().skills.borrow().as_ref() {
                s.wire_actions(target);
            }
            if let Some(c) = self.ivars().connect.borrow().as_ref() {
                c.wire_actions(target);
            }
            if let Some(p) = self.ivars().prefs.borrow().as_ref() {
                p.wire_actions(target);
            }
        }

        self.layout_chrome();
        // Drop the route lock before show_route — parking_lot Mutex is not reentrant,
        // and show_route locks route again (held-guard-across-call = launch deadlock / ANR).
        let initial_route = *state.route.lock();
        self.show_route(initial_route);

        // Attach resize delegate only after first layout (avoids setFrame → DidResize re-entry).
        unsafe {
            window.setDelegate(Some(ProtocolObject::from_ref(self)));
            window.makeKeyAndOrderFront(None);
            let _: () = msg_send![&*app, activateIgnoringOtherApps: true];
        }
        self.ivars().bootstrapping.set(false);

        if let Some(warning) = bind_warning {
            show_alert("Capture sync", &warning);
        }
    }

    fn layout_chrome(&self) {
        if self.ivars().layouting.replace(true) {
            return;
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(content) = self.ivars().content.borrow().clone() else {
                return;
            };
            let bounds = content.bounds();
            let nav_h = 44.0;
            let body = NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(bounds.size.width, (bounds.size.height - nav_h).max(100.0)),
            );
            if let Some(nav) = self.ivars().nav.borrow().as_ref() {
                nav.setFrame(NSRect::new(
                    NSPoint::new(0.0, (bounds.size.height - nav_h).max(0.0)),
                    NSSize::new(bounds.size.width, nav_h),
                ));
            }
            // try_borrow_mut: never panic if a nested resize re-enters.
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.set_frame(body);
                }
            }
            if let Ok(mut slot) = self.ivars().shelves.try_borrow_mut() {
                if let Some(s) = slot.as_mut() {
                    s.set_frame(body);
                }
            }
            if let Ok(mut slot) = self.ivars().skills.try_borrow_mut() {
                if let Some(s) = slot.as_mut() {
                    s.set_frame(body);
                }
            }
            if let Ok(mut slot) = self.ivars().connect.try_borrow_mut() {
                if let Some(c) = slot.as_mut() {
                    c.set_frame(body);
                }
            }
        }));
        self.ivars().layouting.set(false);
        if let Err(err) = result {
            let msg = panic_payload_string(err);
            eprintln!("layout_chrome panic: {msg}");
            log_crash(&format!("layout_chrome panic: {msg}"));
        }
    }

    fn show_route(&self, route: Route) {
        if let Some(state) = self.ivars().state.borrow().clone() {
            *state.route.lock() = route;
            state.save_session();
        }
        self.layout_chrome();
        let term = self.ivars().terminal.borrow();
        let shelves = self.ivars().shelves.borrow();
        let skills = self.ivars().skills.borrow();
        let connect = self.ivars().connect.borrow();
        unsafe {
            if let Some(t) = term.as_ref() {
                t.view().setHidden(route != Route::Terminal);
            }
            if let Some(s) = shelves.as_ref() {
                s.view().setHidden(route != Route::Shelves);
            }
            if let Some(s) = skills.as_ref() {
                s.view().setHidden(route != Route::Skills);
            }
            if let Some(c) = connect.as_ref() {
                c.view().setHidden(route != Route::Connect);
            }
        }
        if let Some(nav) = self.ivars().nav.borrow().as_ref() {
            rebuild_nav_highlight(nav, route, MainThreadMarker::from(self), self);
        }
    }

    fn pick_directory(&self, then: impl FnOnce(&AppDelegate, PathBuf) + 'static) {
        let mtm = MainThreadMarker::from(self);
        let panel = unsafe { NSOpenPanel::openPanel(mtm) };
        unsafe {
            panel.setCanChooseFiles(false);
            panel.setCanChooseDirectories(true);
            panel.setAllowsMultipleSelection(false);
            let result = panel.runModal();
            if result == 1 {
                // NSModalResponseOK
                if let Some(url) = panel.URL() {
                    if let Some(path) = url.path() {
                        then(self, PathBuf::from(path.to_string()));
                    }
                }
            }
        }
    }
}

fn content_body_frame(content: &NSView) -> NSRect {
    let bounds = unsafe { content.bounds() };
    NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(bounds.size.width, (bounds.size.height - 44.0).max(100.0)),
    )
}

fn build_nav(mtm: MainThreadMarker, delegate: &AppDelegate) -> Retained<NSView> {
    let nav = unsafe {
        let v = NSView::alloc(mtm);
        let v: Retained<NSView> =
            msg_send![v, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1280.0, 44.0))];
        paint_cream(&v);
        v
    };
    // Top nav = route labels only. Terminal owns Open…/Clear/Tree/Prefs/tabs.
    let labels = ["Terminal", "Shelves", "Skills", "MCP"];
    let sels = [
        sel!(navTerminal:),
        sel!(navShelves:),
        sel!(navSkills:),
        sel!(navConnect:),
    ];
    let mut x = 16.0;
    for (i, label) in labels.iter().enumerate() {
        let btn = rounded_button(
            mtm,
            label,
            NSRect::new(NSPoint::new(x, 8.0), NSSize::new(90.0, 28.0)),
        );
        unsafe {
            btn.setTarget(Some(delegate));
            btn.setAction(Some(sels[i]));
            nav.addSubview(&btn);
        }
        x += 100.0;
    }
    let _ = x;
    nav
}

fn rebuild_nav_highlight(
    nav: &NSView,
    route: Route,
    mtm: MainThreadMarker,
    delegate: &AppDelegate,
) {
    // Rebuild nav to refresh labels (simple parity approach).
    unsafe {
        for v in nav.subviews().iter() {
            v.removeFromSuperview();
        }
    }
    let rebuilt = build_nav(mtm, delegate);
    let _ = route;
    unsafe {
        // Copy buttons from rebuilt into nav — easier: just replace frame children by re-adding.
        for v in rebuilt.subviews().iter() {
            nav.addSubview(&v);
        }
    }
}

fn show_alert(title: &str, message: &str) {
    let Some(mtm) = MainThreadMarker::new() else {
        eprintln!("{title}: {message}");
        return;
    };
    let alert = objc2_app_kit::NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(message));
    alert.runModal();
}

fn crash_log_path() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join(".paiku")
        .join("paiku-crash.log")
}

fn log_crash(message: &str) {
    let path = crash_log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let line = format!(
        "{} {}\n",
        chrono::Utc::now().to_rfc3339(),
        message.replace('\n', " | ")
    );
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut f| {
            use std::io::Write;
            f.write_all(line.as_bytes())
        });
}

fn panic_payload_string(err: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = err.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = err.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".into()
    }
}

fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".into());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "panic".into()
        };
        let msg = format!("panic at {loc}: {payload}");
        eprintln!("{msg}");
        log_crash(&msg);
        prev(info);
    }));
}

pub fn run() {
    install_panic_hook();
    let mtm = MainThreadMarker::new().expect("Paiku must start on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    let delegate = AppDelegate::alloc(mtm).set_ivars(AppIvars {
        state: RefCell::new(None),
        window: RefCell::new(None),
        content: RefCell::new(None),
        nav: RefCell::new(None),
        terminal: RefCell::new(None),
        shelves: RefCell::new(None),
        skills: RefCell::new(None),
        connect: RefCell::new(None),
        prefs: RefCell::new(None),
        runtime: RefCell::new(None),
        layouting: Cell::new(false),
        bootstrapping: Cell::new(false),
    });
    let delegate: Retained<AppDelegate> = unsafe { msg_send![super(delegate), init] };
    let delegate = Box::leak(Box::new(delegate));
    unsafe {
        app.setDelegate(Some(ProtocolObject::from_ref(&**delegate)));
        app.run();
    }
}
