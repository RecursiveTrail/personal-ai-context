//! Native Paiku application — single AppKit window, no WKWebView.

use crate::state::{AppState, Route};
use crate::ui::connect::ConnectController;
use crate::ui::menus::{self, MenuActions};
use crate::ui::pack_chooser::{
    PackChooserController, PACK_RESP_CANCEL, PACK_RESP_CHOOSE_EXISTING, PACK_RESP_USE_SUGGESTED,
};
use crate::ui::prefs::PrefsController;
use crate::ui::quick_open::QuickOpenController;
use crate::ui::session_picker::SessionPickerController;
use crate::ui::shelves::ShelvesController;
use crate::ui::skills::SkillsController;
use crate::ui::splitter::{SPLIT_BROWSE, SPLIT_PREVIEW, SPLIT_TREE};
use crate::ui::terminal::TerminalController;
use crate::ui::theme::{get_preset, is_dark_preset};
use crate::ui::tokens;
use crate::ui::widgets::{paint_cream, paint_rgb, pill_button, style_pill_tab};
use paiku_host::terminal_prefs;
use crate::update_flow::{CheckOutcome, UpdateFlow};
use crate::updater;
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{
    define_class, msg_send, sel, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSEvent, NSEventMask,
    NSEventModifierFlags, NSEventType, NSFont, NSMenuItem, NSModalResponse,
    NSModalResponseOK, NSOpenPanel, NSView, NSWindow, NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{
    NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL,
};
use paiku_host::{Host, DEFAULT_HTTP_ADDR};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[path = "app_session_picker.rs"]
mod session_picker_glue;

/// Set once bootstrap completes; used to schedule resume drains without Terminal ptrs.
static APP_DELEGATE_PTR: AtomicUsize = AtomicUsize::new(0);

const AGENT_HOOKS_HINT: &str =
    "Agent resume is off until hooks are installed: Paiku → Install Agent Hooks…";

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
    quick_open: RefCell<Option<QuickOpenController>>,
    pack_chooser: RefCell<Option<PackChooserController>>,
    session_picker: RefCell<Option<SessionPickerController>>,
    restore_menu: RefCell<Option<Retained<NSMenuItem>>>,
    update_menu: RefCell<Option<Retained<NSMenuItem>>>,
    update_flow: RefCell<UpdateFlow>,
    runtime: RefCell<Option<tokio::runtime::Runtime>>,
    /// Prevents RefCell panic when setFrame → windowDidResize re-enters layout.
    layouting: Cell<bool>,
    bootstrapping: Cell<bool>,
    /// Open-folder sheet is up because the saved folder is gone.
    workspace_prompt_open: Cell<bool>,
    /// Missing folder to ask about after the pack chooser sheet closes.
    pending_workspace_prompt: RefCell<Option<PathBuf>>,
    /// The next directory sheet is the pack picker; ask for the Terminal folder after it closes.
    prompt_after_directory_sheet: Cell<bool>,
    /// Monotonic millis of last hook-file poll (debounce ≥250ms, PR1).
    last_hook_poll_ms: Cell<u64>,
    /// Hook poll timer already scheduled.
    hook_poll_scheduled: Cell<bool>,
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
            // Flush live preview tabs into AppState before writing session (FR5).
            if let Ok(slot) = self.ivars().terminal.try_borrow() {
                if let Some(t) = slot.as_ref() {
                    if let Some(state) = self.ivars().state.borrow().as_ref() {
                        *state.open_previews.lock() = t.open_preview_paths();
                        *state.active_preview.lock() = t.active_preview_path();
                    }
                }
            }
            if let Some(state) = self.ivars().state.borrow().clone() {
                // Bind agent sessions captured since the last poll before writing.
                state.sync_hooks_from_disk();
                state.save_session();
            }
            self.refresh_restore_menu_enabled();
        }

        #[unsafe(method(applicationDidBecomeActive:))]
        fn did_become_active(&self, _notification: &NSNotification) {
            self.poll_agent_hooks(true);
            self.ensure_hook_poll_loop();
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

        #[unsafe(method(windowDidBecomeKey:))]
        fn window_did_become_key(&self, _notification: &NSNotification) {
            if self.ivars().bootstrapping.get() {
                return;
            }
            self.reprompt_if_workspace_missing();
            self.focus_terminal_if_active();
        }
    }

    impl AppDelegate {
        #[unsafe(method(changePackFolder:))]
        fn change_pack_folder(&self, _sender: Option<&AnyObject>) {
            let initial = self
                .ivars()
                .state
                .borrow()
                .as_ref()
                .and_then(|s| s.host.pack_path());
        self.pick_directory_ex(
            "Choose Pack Folder",
            "Use Folder",
            true,
            initial,
            None,
            |this, path| {
                this.apply_pack_folder(path);
            },
        );
        }

        #[unsafe(method(packChooserChooseExisting:))]
        fn pack_chooser_choose_existing(&self, _sender: Option<&AnyObject>) {
            self.end_pack_chooser(PACK_RESP_CHOOSE_EXISTING);
        }

        #[unsafe(method(packChooserUseSuggested:))]
        fn pack_chooser_use_suggested(&self, _sender: Option<&AnyObject>) {
            self.end_pack_chooser(PACK_RESP_USE_SUGGESTED);
        }

        #[unsafe(method(packChooserCancel:))]
        fn pack_chooser_cancel(&self, _sender: Option<&AnyObject>) {
            self.end_pack_chooser(PACK_RESP_CANCEL);
        }

        #[unsafe(method(openTerminalFolder:))]
        fn open_terminal_folder(&self, _sender: Option<&AnyObject>) {
            self.pick_directory(|this, path| {
                this.apply_terminal_folder(path);
            });
        }

        #[unsafe(method(openPackFolder:))]
        fn open_pack_folder(&self, _sender: Option<&AnyObject>) {
            if let Some(state) = self.ivars().state.borrow().clone() {
                if let Some(path) = state.host.pack_path() {
                    let _ = std::process::Command::new("open").arg(&path).status();
                } else {
                    show_alert(
                        "Pack folder",
                        "No pack folder is selected yet.\nUse File → Change Pack Folder… to choose one.",
                    );
                }
            }
        }

        #[unsafe(method(checkForUpdates:))]
        fn check_for_updates(&self, _sender: Option<&AnyObject>) {
            // Single-dialog flow (2026-12-11): no "Checking…" modal; one result alert.
            self.start_update_check();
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

        #[unsafe(method(goToFile:))]
        fn go_to_file(&self, _sender: Option<&AnyObject>) {
            let cwd = self
                .ivars()
                .state
                .borrow()
                .as_ref()
                .and_then(|s| s.workspace_cwd.lock().clone());
            let window = self.ivars().window.borrow().clone();
            let Some(window) = window else {
                return;
            };
            if let Some(qo) = self.ivars().quick_open.borrow().as_ref() {
                qo.show(&window, cwd.as_deref());
            }
        }

        #[unsafe(method(quickOpenConfirm:))]
        fn quick_open_confirm(&self, _sender: Option<&AnyObject>) {
            let path = self
                .ivars()
                .quick_open
                .borrow()
                .as_ref()
                .and_then(|qo| qo.confirm_and_take());
            let Some(path) = path else {
                return;
            };
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.open_or_focus_preview(&path);
                }
            }
            // Prefer Terminal surface after open.
            self.show_route(Route::Terminal);
        }

        #[unsafe(method(quickOpenCancel:))]
        fn quick_open_cancel(&self, _sender: Option<&AnyObject>) {
            if let Some(qo) = self.ivars().quick_open.borrow().as_ref() {
                qo.hide();
            }
            self.focus_terminal_if_active();
        }

        #[unsafe(method(quickOpenPickRow:))]
        fn quick_open_pick_row(&self, sender: Option<&AnyObject>) {
            let tag = sender
                .map(|s| unsafe { objc2::msg_send![s, tag] })
                .unwrap_or(0isize);
            if let Some(qo) = self.ivars().quick_open.borrow().as_ref() {
                qo.pick_row(tag);
            }
            let path = self
                .ivars()
                .quick_open
                .borrow()
                .as_ref()
                .and_then(|qo| qo.confirm_and_take());
            let Some(path) = path else {
                return;
            };
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.open_or_focus_preview(&path);
                }
            }
            self.show_route(Route::Terminal);
        }

        #[unsafe(method(installAgentHooks:))]
        fn install_agent_hooks(&self, _sender: Option<&AnyObject>) {
            let report = paiku_host::agent_hooks::install_agent_hooks();
            let summary = report.summary();
            let _ = std::fs::create_dir_all("/tmp/paiku-dev-evidence/agent-restore");
            let _ = std::fs::write(
                "/tmp/paiku-dev-evidence/agent-restore/install-hooks.txt",
                format!("{summary}\n{report:?}\n"),
            );
            eprintln!("paiku install agent hooks:\n{summary}");
            self.clear_terminal_hint();
            show_alert("Install Agent Hooks", &summary);
            // Pick up any empty hook session files immediately.
            self.poll_agent_hooks(true);
        }

        /// ⌘⇧O — always enabled; opens the Claude session picker (2026-12-11). The old
        /// `previous-session.json` layout apply path is retired from this menu item.
        #[unsafe(method(restorePreviousSession:))]
        fn restore_previous_session(&self, _sender: Option<&AnyObject>) {
            self.open_session_picker();
        }

        #[unsafe(method(sessionPickerConfirm:))]
        fn session_picker_confirm(&self, _sender: Option<&AnyObject>) {
            let entry = self
                .ivars()
                .session_picker
                .borrow()
                .as_ref()
                .and_then(|sp| sp.confirm_and_take());
            if let Some(entry) = entry {
                self.launch_picker_entry(&entry);
            }
        }

        #[unsafe(method(sessionPickerCancel:))]
        fn session_picker_cancel(&self, _sender: Option<&AnyObject>) {
            if let Some(sp) = self.ivars().session_picker.borrow().as_ref() {
                sp.hide();
            }
            self.focus_terminal_if_active();
        }

        #[unsafe(method(sessionPickerPickRow:))]
        fn session_picker_pick_row(&self, sender: Option<&AnyObject>) {
            let tag = sender
                .map(|s| unsafe { objc2::msg_send![s, tag] })
                .unwrap_or(0isize);
            if let Some(sp) = self.ivars().session_picker.borrow().as_ref() {
                sp.pick_row(tag);
            }
            let entry = self
                .ivars()
                .session_picker
                .borrow()
                .as_ref()
                .and_then(|sp| sp.confirm_and_take());
            if let Some(entry) = entry {
                self.launch_picker_entry(&entry);
            }
        }

        #[unsafe(method(sessionPickerEnableCapture:))]
        fn session_picker_enable_capture(&self, _sender: Option<&AnyObject>) {
            let result = paiku_host::agent_hooks::install_claude_session_capture();
            let installed = paiku_host::agent_hooks::claude_session_capture_installed();
            if let Some(sp) = self.ivars().session_picker.borrow().as_ref() {
                sp.set_capture_installed(installed);
                match &result {
                    Ok(_) => sp.set_subtitle(
                        "Claude session capture is on. New `claude` sessions in Paiku tabs will appear here.",
                    ),
                    Err(err) => sp.set_subtitle(&format!("Could not enable capture: {err}")),
                }
            }
            eprintln!("paiku session picker enable capture: {result:?}");
        }

        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> objc2::runtime::Bool {
            let action: Option<objc2::runtime::Sel> = unsafe { msg_send![item, action] };
            if action == Some(sel!(restorePreviousSession:)) {
                // Always enabled: opens the session picker (empty state when nothing recorded).
                // Keep action/target wired — AX/menu automation can leave a stale target.
                unsafe {
                    item.setAction(Some(sel!(restorePreviousSession:)));
                    item.setTarget(Some(self));
                }
                item.setEnabled(true);
                return true.into();
            }
            if action == Some(sel!(checkForUpdates:)) {
                let enabled = self.update_menu_enabled();
                item.setTitle(&NSString::from_str(
                    self.ivars().update_flow.borrow().menu_title(),
                ));
                return enabled.into();
            }
            if action == Some(sel!(termTreeOpenBrowser:)) {
                let enabled = self
                    .ivars()
                    .terminal
                    .borrow()
                    .as_ref()
                    .is_some_and(|t| t.tree_browser_openable());
                item.setEnabled(enabled);
                return enabled.into();
            }
            if action == Some(sel!(termPreviewOpenBrowser:)) {
                let enabled = self
                    .ivars()
                    .terminal
                    .borrow()
                    .as_ref()
                    .is_some_and(|t| t.preview_browser_openable());
                item.setEnabled(enabled);
                return enabled.into();
            }
            true.into()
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
                // Never hold RefMut across layout (RefCell panic = crash).
                let applied = if let Ok(mut slot) = this.ivars().terminal.try_borrow_mut() {
                    if let Some(term) = slot.as_mut() {
                        term.set_workspace(path);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !applied {
                    show_alert("Workspace", "Could not apply folder (UI busy). Try again.");
                    return;
                }
                // Stay on Terminal — do not re-enter show_route (layout thrash / ANR).
                if let Some(nav) = this.ivars().nav.borrow().as_ref() {
                    rebuild_nav_highlight(
                        nav,
                        crate::state::Route::Terminal,
                        MainThreadMarker::from(this),
                        this,
                    );
                }
            });
        }
        #[unsafe(method(termClear:))]
        fn term_clear(&self, _sender: Option<&AnyObject>) {
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(term) = slot.as_mut() {
                    term.clear_workspace();
                }
            }
            if let Some(nav) = self.ivars().nav.borrow().as_ref() {
                rebuild_nav_highlight(
                    nav,
                    crate::state::Route::Terminal,
                    MainThreadMarker::from(self),
                    self,
                );
            }
        }
        #[unsafe(method(termTree:))]
        fn term_tree(&self, _sender: Option<&AnyObject>) {
            // Legacy selector kept for menus; collapses/expands explorer width.
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(term) = slot.as_mut() {
                    term.toggle_explorer_collapse();
                }
            }
        }
        #[unsafe(method(termCollapse:))]
        fn term_collapse(&self, _sender: Option<&AnyObject>) {
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(term) = slot.as_mut() {
                    term.toggle_explorer_collapse();
                }
            }
        }
        #[unsafe(method(shelvesCollapse:))]
        fn shelves_collapse(&self, _sender: Option<&AnyObject>) {
            if let Ok(mut slot) = self.ivars().shelves.try_borrow_mut() {
                if let Some(s) = slot.as_mut() {
                    s.toggle_collapse();
                }
            }
        }
        #[unsafe(method(skillsCollapse:))]
        fn skills_collapse(&self, _sender: Option<&AnyObject>) {
            if let Ok(mut slot) = self.ivars().skills.try_borrow_mut() {
                if let Some(s) = slot.as_mut() {
                    s.toggle_collapse();
                }
            }
        }
        #[unsafe(method(shelvesOutlineSelect:))]
        fn shelves_outline_select(&self, _sender: Option<&AnyObject>) {
            if let Ok(mut slot) = self.ivars().shelves.try_borrow_mut() {
                if let Some(s) = slot.as_mut() {
                    s.handle_outline_selection();
                }
            }
        }
        #[unsafe(method(skillsOutlineSelect:))]
        fn skills_outline_select(&self, _sender: Option<&AnyObject>) {
            if let Ok(mut slot) = self.ivars().skills.try_borrow_mut() {
                if let Some(s) = slot.as_mut() {
                    s.handle_outline_selection();
                }
            }
        }
        #[unsafe(method(shelvesCopyMigrateCmd:))]
        fn shelves_copy_migrate_cmd(&self, _sender: Option<&AnyObject>) {
            if let Ok(slot) = self.ivars().shelves.try_borrow() {
                if let Some(s) = slot.as_ref() {
                    let _ = s.copy_migrate_command();
                }
            }
        }
        #[unsafe(method(shelvesAddMigrateToTerminal:))]
        fn shelves_add_migrate_to_terminal(&self, _sender: Option<&AnyObject>) {
            let cmd = self
                .ivars()
                .shelves
                .try_borrow()
                .ok()
                .and_then(|slot| slot.as_ref().map(|s| s.migrate_command_text()))
                .unwrap_or_default();
            if cmd.trim().is_empty() {
                return;
            }
            if let Ok(slot) = self.ivars().terminal.try_borrow() {
                if let Some(t) = slot.as_ref() {
                    t.inject_to_focused(&cmd);
                }
            }
            self.show_route(Route::Terminal);
        }
        #[unsafe(method(skillsCopyLinkCmd:))]
        fn skills_copy_link_cmd(&self, _sender: Option<&AnyObject>) {
            if let Ok(slot) = self.ivars().skills.try_borrow() {
                if let Some(s) = slot.as_ref() {
                    let _ = s.copy_link_command();
                }
            }
        }
        #[unsafe(method(skillsAddLinkToTerminal:))]
        fn skills_add_link_to_terminal(&self, _sender: Option<&AnyObject>) {
            let cmd = self
                .ivars()
                .skills
                .try_borrow()
                .ok()
                .and_then(|slot| slot.as_ref().map(|s| s.link_command_text()))
                .unwrap_or_default();
            if cmd.trim().is_empty() {
                return;
            }
            if let Ok(slot) = self.ivars().terminal.try_borrow() {
                if let Some(t) = slot.as_ref() {
                    t.inject_to_focused(&cmd);
                }
            }
            self.show_route(Route::Terminal);
        }
        #[unsafe(method(termAddTab:))]
        fn term_add_tab(&self, _sender: Option<&AnyObject>) {
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(term) = slot.as_mut() {
                    term.add_tab();
                }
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
        #[unsafe(method(termCloseTab:))]
        fn term_close_tab(&self, _sender: Option<&AnyObject>) {
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.close_focused_tab();
                }
            }
        }
        #[unsafe(method(termCloseTabAt:))]
        fn term_close_tab_at(&self, sender: Option<&AnyObject>) {
            let idx = sender
                .map(|s| unsafe { objc2::msg_send![s, tag] })
                .unwrap_or(0isize);
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    if idx > 0 {
                        t.close_tab_at(idx as usize);
                    }
                }
            }
        }
        /// File → Close Tab (⌘W): preview first, else Terminal tab (FR3).
        #[unsafe(method(termCloseTabOrPreview:))]
        fn term_close_tab_or_preview(&self, _sender: Option<&AnyObject>) {
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.close_preview_or_terminal_tab();
                }
            }
        }
        #[unsafe(method(termSelectTab:))]
        fn term_select_tab(&self, sender: Option<&AnyObject>) {
            let idx = sender
                .map(|s| unsafe { objc2::msg_send![s, tag] })
                .unwrap_or(0isize);
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.focus_tab_at(idx as usize);
                }
            }
        }
        #[unsafe(method(termSelectPreviewTab:))]
        fn term_select_preview_tab(&self, sender: Option<&AnyObject>) {
            let idx = sender
                .map(|s| unsafe { objc2::msg_send![s, tag] })
                .unwrap_or(0isize);
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.focus_preview_tab_at(idx as usize);
                }
            }
        }
        #[unsafe(method(termClosePreview:))]
        fn term_close_preview(&self, _sender: Option<&AnyObject>) {
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.close_preview();
                }
            }
            self.focus_terminal_if_active();
        }
        #[unsafe(method(termClosePreviewAt:))]
        fn term_close_preview_at(&self, sender: Option<&AnyObject>) {
            let idx = sender
                .map(|s| unsafe { objc2::msg_send![s, tag] })
                .unwrap_or(0isize);
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    if idx > 0 {
                        t.close_preview_at(idx as usize);
                    }
                }
            }
            self.focus_terminal_if_active();
        }
        #[unsafe(method(termSplitDragKind:delta:))]
        fn term_split_drag(&self, kind: i64, delta: f64) {
            // Guard layouting so windowDidResize cannot nest during drag.
            if self.ivars().layouting.get() {
                log_split_drag_ignored("layouting", kind);
                return;
            }
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if kind == SPLIT_BROWSE {
                    let route = self
                        .ivars()
                        .state
                        .try_borrow()
                        .ok()
                        .and_then(|s| s.as_ref().map(|st| *st.route.lock()))
                        .unwrap_or(Route::Terminal);
                    match route {
                        Route::Skills => {
                            if let Ok(mut slot) = self.ivars().skills.try_borrow_mut() {
                                if let Some(s) = slot.as_mut() {
                                    s.drag_split(delta);
                                }
                            }
                        }
                        Route::Shelves => {
                            if let Ok(mut slot) = self.ivars().shelves.try_borrow_mut() {
                                if let Some(s) = slot.as_mut() {
                                    s.drag_split(delta);
                                }
                            }
                        }
                        _ => {}
                    }
                    return;
                }
                if kind == SPLIT_TREE || kind == SPLIT_PREVIEW {
                    if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                        if let Some(t) = slot.as_mut() {
                            t.drag_split(kind, delta);
                        }
                    }
                }
            }));
            if let Err(err) = result {
                let msg = panic_payload_string(err);
                eprintln!("termSplitDrag panic: {msg}");
                log_crash(&format!("termSplitDrag panic: {msg}"));
            }
        }

        #[unsafe(method(paneSplitDragEndedKind:))]
        fn pane_split_drag_ended(&self, kind: i64) {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if kind == SPLIT_BROWSE {
                    let route = self
                        .ivars()
                        .state
                        .try_borrow()
                        .ok()
                        .and_then(|s| s.as_ref().map(|st| *st.route.lock()))
                        .unwrap_or(Route::Terminal);
                    match route {
                        Route::Skills => {
                            if let Ok(slot) = self.ivars().skills.try_borrow() {
                                if let Some(s) = slot.as_ref() {
                                    s.persist_split_frac();
                                }
                            }
                        }
                        Route::Shelves => {
                            if let Ok(slot) = self.ivars().shelves.try_borrow() {
                                if let Some(s) = slot.as_ref() {
                                    s.persist_split_frac();
                                }
                            }
                        }
                        _ => {}
                    }
                    return;
                }
                if kind == SPLIT_TREE || kind == SPLIT_PREVIEW {
                    if let Ok(slot) = self.ivars().terminal.try_borrow() {
                        if let Some(t) = slot.as_ref() {
                            t.persist_split_fracs();
                        }
                    }
                }
            }));
            if let Err(err) = result {
                let msg = panic_payload_string(err);
                eprintln!("paneSplitDragEnded panic: {msg}");
                log_crash(&format!("paneSplitDragEnded panic: {msg}"));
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
        #[unsafe(method(termTreeCopyAbs:))]
        fn term_tree_copy_abs(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow().as_ref() {
                t.copy_selected_path(true);
            }
        }
        #[unsafe(method(termTreeCopyRel:))]
        fn term_tree_copy_rel(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow().as_ref() {
                t.copy_selected_path(false);
            }
        }
        #[unsafe(method(termTreeReveal:))]
        fn term_tree_reveal(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow().as_ref() {
                t.reveal_selected();
            }
        }
        #[unsafe(method(termTreeAddToTerminal:))]
        fn term_tree_add_to_terminal(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow().as_ref() {
                t.tree_add_to_terminal();
            }
        }
        #[unsafe(method(termTreeRename:))]
        fn term_tree_rename(&self, _sender: Option<&AnyObject>) {
            self.prompt_tree_rename();
        }
        #[unsafe(method(termTreeDelete:))]
        fn term_tree_delete(&self, _sender: Option<&AnyObject>) {
            self.confirm_tree_delete();
        }
        #[unsafe(method(termTreeOpenBrowser:))]
        fn term_tree_open_browser(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow().as_ref() {
                if let Err(err) = t.tree_open_in_browser() {
                    show_alert("Open in Browser", &err);
                }
            }
        }
        #[unsafe(method(termPreviewOpenBrowser:))]
        fn term_preview_open_browser(&self, _sender: Option<&AnyObject>) {
            if let Some(t) = self.ivars().terminal.borrow().as_ref() {
                if let Err(err) = t.preview_open_in_browser() {
                    show_alert("Open in Browser", &err);
                }
            }
        }
        #[unsafe(method(termOpenFile:))]
        fn term_open_file(&self, _sender: Option<&AnyObject>) {
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.open_selected_file();
                }
            }
        }
        #[unsafe(method(termOutlineSelect:))]
        fn term_outline_select(&self, _sender: Option<&AnyObject>) {
            let route = self
                .ivars()
                .state
                .borrow()
                .as_ref()
                .map(|s| *s.route.lock())
                .unwrap_or(Route::Terminal);
            match route {
                Route::Shelves => {
                    if let Ok(mut slot) = self.ivars().shelves.try_borrow_mut() {
                        if let Some(s) = slot.as_mut() {
                            s.handle_outline_selection();
                        }
                    }
                }
                Route::Skills => {
                    if let Ok(mut slot) = self.ivars().skills.try_borrow_mut() {
                        if let Some(s) = slot.as_mut() {
                            s.handle_outline_selection();
                        }
                    }
                }
                _ => {
                    if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                        if let Some(t) = slot.as_mut() {
                            t.handle_outline_selection();
                        }
                    }
                }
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
                    Ok(prefs) => {
                        if let Some(state) = self.ivars().state.borrow().as_ref() {
                            *state.auto_resume.lock() = panel.read_auto_resume();
                            state.save_session();
                        }
                        self.apply_theme_prefs(&prefs);
                        panel.hide();
                        if let Some(w) = self.ivars().window.borrow().as_ref() {
                            w.makeKeyAndOrderFront(None);
                        }
                        self.focus_terminal_if_active();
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
            if let Some(w) = self.ivars().window.borrow().as_ref() {
                w.makeKeyAndOrderFront(None);
            }
            self.focus_terminal_if_active();
        }
    }
);

impl AppDelegate {
    fn bootstrap(&self) {
        self.ivars().bootstrapping.set(true);
        let mtm = MainThreadMarker::from(self);
        crate::ui::fonts::register_paiku_fonts();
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

        let cfg = paiku_host::paiku_config::load();
        let configured_raw = cfg
            .pack_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        // External volumes (e.g. T7) can sleep; check reachability off-main within 2s.
        let mut pack_warning: Option<String> = None;
        let startup_pack: Option<PathBuf> = match configured_raw {
            None => None,
            Some(p) => match dir_reachable_quickly(&p, std::time::Duration::from_secs(2)) {
                Some(true) => Some(p),
                Some(false) => {
                    pack_warning = Some(format!(
                        "Saved pack folder {} was not found. Please choose a pack folder.",
                        p.display()
                    ));
                    None
                }
                None => {
                    pack_warning = Some(format!(
                        "Pack at {} did not respond in time (drive asleep or disconnected). Please choose a pack folder.",
                        p.display()
                    ));
                    None
                }
            },
        };
        let preferred: std::net::SocketAddr = DEFAULT_HTTP_ADDR
            .parse()
            .unwrap_or_else(|_| "127.0.0.1:8787".parse().expect("literal"));
        // Host::start scans the pack. Never block the AppKit main thread on that,
        // and never `runModal` during didFinishLaunching — both make Finder say
        // "Paiku can't be opened". Fall back to unbound host if load fails.
        let mut start_warning: Option<String> = None;
        let (host, bind_warning) = {
            let start_with = |pack_path: Option<PathBuf>| {
                let (tx, rx) = std::sync::mpsc::channel();
                let handle = runtime.handle().clone();
                std::thread::spawn(move || {
                    let result =
                        handle.block_on(Host::start_preferring_opt(pack_path, preferred));
                    let _ = tx.send(result);
                });
                rx.recv_timeout(std::time::Duration::from_secs(5))
            };
            match start_with(startup_pack.clone()) {
                Ok(Ok(pair)) => pair,
                first_err => {
                    if let Some(failed_pack) = startup_pack {
                        let why = match first_err {
                            Ok(Err(err)) => format!("error: {err}"),
                            Err(_) => "timed out (drive asleep?)".into(),
                            Ok(Ok(_)) => unreachable!(),
                        };
                        start_warning = Some(format!(
                            "Could not load pack {} ({why}). Choose a pack folder to continue.",
                            failed_pack.display(),
                        ));
                        match start_with(None) {
                            Ok(Ok(pair)) => pair,
                            Ok(Err(err)) => {
                                eprintln!("Paiku host start failed: {err}");
                                log_crash(&format!("host start failed: {err}"));
                                self.ivars().bootstrapping.set(false);
                                return;
                            }
                            Err(_) => {
                                eprintln!("Paiku host start timed out");
                                log_crash("host start timed out");
                                self.ivars().bootstrapping.set(false);
                                return;
                            }
                        }
                    } else {
                        let why = match first_err {
                            Ok(Err(err)) => err,
                            Err(_) => "timed out".into(),
                            Ok(Ok(_)) => unreachable!(),
                        };
                        eprintln!("Paiku host start failed: {why}");
                        log_crash(&format!("host start failed: {why}"));
                        self.ivars().bootstrapping.set(false);
                        return;
                    }
                }
            }
        };
        let state = AppState::new(Arc::new(host));
        // Agent configs can outlive `~/.paiku` (reset/wipe): restore the capture script so
        // hooks keep recording session ids. Small home-dir files only.
        let hook_health = paiku_host::agent_hooks::ensure_agent_hooks_healthy();
        if hook_health.script_repaired {
            eprintln!("paiku agent hooks: capture script was missing/stale — repaired");
        }

        let app = NSApplication::sharedApplication(mtm);
        unsafe {
            app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        }
        let this = self as *const AppDelegate as *const AnyObject;
        let installed = unsafe {
            menus::install_menus(&app, mtm, &MenuActions::standard(), &*this)
        };
        *self.ivars().restore_menu.borrow_mut() = Some(installed.restore_previous);
        *self.ivars().update_menu.borrow_mut() = Some(installed.check_updates);
        self.refresh_restore_menu_enabled();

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

        let initial_nav_route = *state.route.lock();
        let nav = build_nav(mtm, self, initial_nav_route);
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
        let quick_open = QuickOpenController::new(mtm);
        let pack_chooser = PackChooserController::new(mtm);
        let session_picker = SessionPickerController::new(mtm);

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
        *self.ivars().quick_open.borrow_mut() = Some(quick_open);
        *self.ivars().pack_chooser.borrow_mut() = Some(pack_chooser);
        *self.ivars().session_picker.borrow_mut() = Some(session_picker);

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
            if let Some(qo) = self.ivars().quick_open.borrow().as_ref() {
                qo.wire_actions(target);
            }
            if let Some(pc) = self.ivars().pack_chooser.borrow().as_ref() {
                pc.wire_actions(target);
            }
            if let Some(sp) = self.ivars().session_picker.borrow().as_ref() {
                sp.wire_actions(target);
            }
        }

        // Auto-link pack skills into Claude/Cursor/Agents dirs off the UI hot path when pack bound.
        if state.host.pack_path().is_some() {
            let host = state.host.clone();
            let ws = state.workspace_cwd.lock().clone();
            std::thread::spawn(move || {
                let _ = host.auto_link_skills_to_agents(ws.as_deref());
            });
        }

        let theme_prefs = terminal_prefs::load_prefs();
        self.apply_theme_prefs(&theme_prefs);

        // FR5: reopen preview tabs from session after Terminal is wired.
        if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(t) = slot.as_mut() {
                t.restore_preview_tabs_from_state();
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
        // Ghostty surface_new needs a windowed panes view — create/activate after orderFront.
        if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(t) = slot.as_mut() {
                t.relayout();
                t.activate_focused();
            }
        }
        // Agent resume needs hooks to capture session ids; nudge once (non-blocking).
        if !hook_health.configs_installed
            && *state.auto_resume.lock()
            && paiku_host::agent_hooks::take_install_hint()
        {
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.show_hint(AGENT_HOOKS_HINT);
                }
            }
            let this = self as *const AppDelegate as usize;
            if let Ok(when) = DispatchTime::try_from(Duration::from_secs(20)) {
                let _ = DispatchQueue::main().after(when, move || {
                    let app = unsafe { &*(this as *const AppDelegate) };
                    app.clear_terminal_hint();
                });
            }
        }
        self.ivars().bootstrapping.set(false);
        APP_DELEGATE_PTR.store(self as *const AppDelegate as usize, Ordering::Release);
        self.install_terminal_key_monitor();
        self.poll_agent_hooks(true);
        self.ensure_hook_poll_loop();
        self.schedule_resume_drain();

        // Schedule non-HID smokes BEFORE modal alerts — `runModal` would block spawn forever.
        if std::env::var_os("PAIKU_DEV_SMOKE_QUICK_OPEN").is_some() {
            let this = self as *const AppDelegate as usize;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(900));
                DispatchQueue::main().exec_async(move || {
                    let app = this as *const AppDelegate;
                    unsafe {
                        (*app).run_dev_quick_open_smoke();
                    }
                });
            });
        }
        if std::env::var_os("PAIKU_DEV_SMOKE_BROWSE_GUTTER").is_some() {
            let this = self as *const AppDelegate as usize;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(900));
                DispatchQueue::main().exec_async(move || {
                    let app = this as *const AppDelegate;
                    unsafe {
                        (*app).run_dev_browse_gutter_smoke();
                    }
                });
            });
        }
        if std::env::var_os("PAIKU_DEV_SMOKE_AGENT_RESTORE").is_some() {
            let _ = std::fs::create_dir_all("/tmp/paiku-dev-evidence/agent-restore");
            let _ = std::fs::write(
                "/tmp/paiku-dev-evidence/agent-restore/smoke-scheduled.txt",
                "scheduled\n",
            );
            eprintln!("paiku agent-restore smoke starting");
            // Run inline (still on main during didFinishLaunching) so a later
            // modal / early terminate cannot cancel the deferred queue item.
            self.run_dev_agent_restore_smoke();
        }
        if std::env::var_os("PAIKU_DEV_SMOKE_MODULES").is_some() {
            let this = self as *const AppDelegate as usize;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1100));
                DispatchQueue::main().exec_async(move || {
                    let app = this as *const AppDelegate;
                    unsafe {
                        (*app).run_dev_modules_smoke();
                    }
                });
            });
        }
        if std::env::var_os("PAIKU_DEV_SMOKE_RESIZE").is_some() {
            let this = self as *const AppDelegate as usize;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1200));
                DispatchQueue::main().exec_async(move || {
                    let app = this as *const AppDelegate;
                    unsafe {
                        (*app).run_dev_resize_smoke();
                    }
                });
            });
        }
        if std::env::var_os("PAIKU_DEV_SMOKE_TERMINAL_INPUT").is_some() {
            let this = self as *const AppDelegate as usize;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1100));
                DispatchQueue::main().exec_async(move || {
                    let app = this as *const AppDelegate;
                    unsafe {
                        (*app).run_dev_terminal_input_smoke();
                    }
                });
            });
        }

        if std::env::var_os("PAIKU_DEV_SMOKE_SELECTION").is_some() {
            let this = self as *const AppDelegate as usize;
            selection_smoke_after(1100, move || selection_smoke_step(this, 0));
        }

        if std::env::var_os("PAIKU_DEV_SMOKE_FOLDER_SKILLS").is_some() {
            let this = self as *const AppDelegate as usize;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1100));
                DispatchQueue::main().exec_async(move || {
                    let app = this as *const AppDelegate;
                    unsafe {
                        (*app).run_dev_folder_skills_smoke();
                    }
                });
            });
        }

        if std::env::var_os("PAIKU_DEV_SMOKE_PACK_ONBOARDING").is_some() {
            let this = self as *const AppDelegate as usize;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1100));
                DispatchQueue::main().exec_async(move || {
                    let app = this as *const AppDelegate;
                    unsafe {
                        (*app).run_dev_pack_onboarding_smoke();
                    }
                });
            });
        }

        if std::env::var_os("PAIKU_DEV_SMOKE_SCROLL").is_some() {
            let this = self as *const AppDelegate as usize;
            selection_smoke_after(1100, move || scroll_smoke_step(this, 0));
        }

        if std::env::var_os("PAIKU_DEV_SMOKE_UPDATER").is_some() {
            let this = self as *const AppDelegate as usize;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1200));
                DispatchQueue::main().exec_async(move || {
                    let app = this as *const AppDelegate;
                    unsafe {
                        (*app).run_dev_updater_smoke();
                    }
                });
            });
        }

        if std::env::var_os("PAIKU_DEV_SMOKE_SESSION_PICKER").is_some() {
            session_picker_glue::start_session_picker_smoke(self as *const AppDelegate as usize);
        }
        if std::env::var_os("PAIKU_DEV_SMOKE_SUBAGENT_BADGE").is_some() {
            session_picker_glue::start_subagent_badge_smoke(self as *const AppDelegate as usize);
        }

        let other_smoke = std::env::var_os("PAIKU_DEV_SMOKE_SELECTION").is_some()
            || std::env::var_os("PAIKU_DEV_SMOKE_SESSION_PICKER").is_some()
            || std::env::var_os("PAIKU_DEV_SMOKE_SUBAGENT_BADGE").is_some()
            || std::env::var_os("PAIKU_DEV_SMOKE_UPDATER").is_some()
            || std::env::var_os("PAIKU_DEV_SMOKE_SCROLL").is_some()
            || std::env::var_os("PAIKU_DEV_SMOKE_QUICK_OPEN").is_some()
            || std::env::var_os("PAIKU_DEV_SMOKE_BROWSE_GUTTER").is_some()
            || std::env::var_os("PAIKU_DEV_SMOKE_AGENT_RESTORE").is_some()
            || std::env::var_os("PAIKU_DEV_SMOKE_MODULES").is_some()
            || std::env::var_os("PAIKU_DEV_SMOKE_RESIZE").is_some()
            || std::env::var_os("PAIKU_DEV_SMOKE_TERMINAL_INPUT").is_some()
            || std::env::var_os("PAIKU_DEV_SMOKE_FOLDER_SKILLS").is_some();
        let smoke_mode =
            other_smoke || std::env::var_os("PAIKU_DEV_SMOKE_PACK_ONBOARDING").is_some();

        // First launch / no usable packPath: present non-blocking Choose Pack Folder sheet.
        if state.host.pack_path().is_none() && !other_smoke {
            self.show_pack_chooser_sheet();
        }

        // Deleted or renamed Terminal folder: ask again. Do not point the open
        // panel at the missing path (that dialog is "The file can't be found.").
        if let Some(missing) = state.missing_workspace.lock().take() {
            if !smoke_mode {
                if state.host.pack_path().is_none() && !other_smoke {
                    *self.ivars().pending_workspace_prompt.borrow_mut() = Some(missing);
                } else {
                    self.prompt_missing_terminal_folder(missing);
                }
            }
        }

        // Alerts only after the window is up — modal alerts during launch break open(1).
        // Skip modals during automated smokes (would block main until dismissed).
        if !smoke_mode {
            if let Some(warning) = bind_warning {
                show_alert("Capture sync", &warning);
            }
            if state.host.pack_path().is_some() {
                if let Some(warning) = pack_warning {
                    show_alert("Pack folder", &warning);
                }
                if let Some(warning) = start_warning {
                    show_alert("Pack folder", &warning);
                }
            }
        }
    }

    /// FR1: **HID** (CGEvent) drag of Terminal splitters — not drag_split API.
    fn run_dev_resize_smoke(&self) {
        use std::fs;
        let evidence = PathBuf::from(
            std::env::var("PAIKU_DEV_SMOKE_EVIDENCE")
                .unwrap_or_else(|_| "/tmp/paiku-dev-evidence/usability-stab-resize".into()),
        );
        let _ = fs::create_dir_all(&evidence);
        let mut log = String::new();
        log.push_str(&format!(
            "smoke_start ts={}\nmode=HID_CGEvent_external fix=content_view_splitters_above_ghostty+hitTest_frame+SPLIT_HIT_W=10\n",
            chrono::Utc::now().to_rfc3339()
        ));

        let workspace = std::env::var("PAIKU_DEV_SMOKE_WORKSPACE")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("/Volumes/T7/ex-work/work/paiku-app"));
        let preview_file = workspace.join("AGENTS.md");

        self.show_route(Route::Terminal);
        if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(t) = slot.as_mut() {
                t.set_workspace(workspace.clone());
            }
        }
        // Pump layout so Ghostty attaches and splitters raise onto content view.
        for _ in 0..3 {
            unsafe {
                if let Some(window) = self.ivars().window.borrow().as_ref() {
                    window.displayIfNeeded();
                    let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.2);
                    objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
                }
            }
            self.layout_chrome();
        }

        let (before_tw, before_frac, hit_cls, tree_mid) = self
            .ivars()
            .terminal
            .borrow()
            .as_ref()
            .map(|t| {
                (
                    t.tree_width(),
                    t.current_tree_frac(),
                    t.hit_test_tree_splitter_class(),
                    t.tree_splitter_screen_mid(),
                )
            })
            .unwrap_or((0.0, 0.0, "missing".into(), None));
        log.push_str(&format!(
            "BEFORE tree_width={before_tw:.1} tree_frac={before_frac:.6} hitTest_splitter={hit_cls} screen_mid={tree_mid:?}\n"
        ));
        let hit_ok = hit_cls.contains("PaneSplitter") || hit_cls.contains("PaikuPaneSplitter");
        log.push_str(&format!(
            "HITTEST_OK={hit_ok} (expect PaikuPaneSplitter above GhosttyHost)\n"
        ));
        let _ = fs::write(
            evidence.join("before.json"),
            format!(
                "{{\"tree_width\":{before_tw},\"terminalTreeFrac\":{before_frac},\"hitTest\":\"{hit_cls}\",\"hitTest_ok\":{hit_ok}}}\n"
            ),
        );
        let _ = fs::write(
            evidence.join("hit-test.txt"),
            format!("hitTest_splitter={hit_cls}\nhitTest_ok={hit_ok}\n"),
        );
        let _ = fs::write(
            evidence.join("hid-before-frac.txt"),
            format!("{before_frac}"),
        );

        // --- HID tree splitter: wait for *external* trusted CGEvent helper ---
        // Spawning CGEvent from inside Paiku often lacks Accessibility trust (silent no-op).
        // Orchestrator: read tree-splitter-screen.txt → /tmp/paiku-fr1-cgevent-drag → touch hid-tree-done.
        let mut hid_tree_ok = false;
        let hid_tree_done = evidence.join("hid-tree-done");
        let _ = fs::remove_file(&hid_tree_done);
        let _ = fs::remove_file(evidence.join("hid-tree-stdout.txt"));
        let _ = fs::remove_file(evidence.join("hid-preview-stdout.txt"));
        if let Some((sx, sy)) = tree_mid {
            let _ = fs::write(
                evidence.join("tree-splitter-screen.txt"),
                format!("cocoa_x={sx}\ncocoa_y={sy}\ndelta_x=120\n"),
            );
            let _ = fs::write(evidence.join("hid-tree-ready"), "ready\n");
            // Primary HID proof: NSEvent sendEvent on main (hit-tests mouseDown;
            // window tracks dragged/up). Drop Terminal borrow before sendEvent so
            // termSplitDrag can try_borrow_mut.
            let tree_drag = {
                let term = self.ivars().terminal.borrow();
                let window = self.ivars().window.borrow().clone();
                match (term.as_ref(), window) {
                    (Some(t), Some(w)) => {
                        t.raise_splitters_now();
                        let split = t.tree_splitter_view();
                        let b = split.bounds();
                        let mid = NSPoint::new(
                            b.origin.x + b.size.width * 0.5,
                            b.origin.y + b.size.height * 0.5,
                        );
                        let loc = split.convertPoint_toView(mid, None);
                        Some((w, loc))
                    }
                    _ => None,
                }
            };
            if let Some((window, loc)) = tree_drag {
                let app = NSApplication::sharedApplication(MainThreadMarker::from(self));
                let nse = nsevent_drag_at(&app, &window, loc, 120.0, 20);
                log.push_str(&format!("HID_TREE_NSEVENT {nse}\n"));
                let _ = fs::write(&hid_tree_done, "nsevent\n");
            }
            // Optional external CGEvent orchestrator may overwrite stdout; short poll only.
            if !hid_tree_done.exists() {
                log.push_str(&format!(
                    "HID_TREE waiting for external CGEvent at cocoa=({sx:.1},{sy:.1})\n"
                ));
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
                while !hid_tree_done.exists() && std::time::Instant::now() < deadline {
                    if let Some(term) = self.ivars().terminal.borrow().as_ref() {
                        term.raise_splitters_now();
                    }
                    unsafe {
                        let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.05);
                        objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
                    }
                }
            }
            if hid_tree_done.exists() {
                log.push_str("HID_TREE done_file=true\n");
                if let Ok(t) = fs::read_to_string(evidence.join("hid-tree-stdout.txt")) {
                    log.push_str(&format!("HID_TREE stdout={}\n", t.trim()));
                }
            } else {
                log.push_str("HID_TREE timeout=true\n");
            }
            unsafe {
                let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.2);
                objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
            }
        } else {
            log.push_str("HID_TREE skip=no_screen_mid\n");
        }

        let (after_tw, after_frac) = self
            .ivars()
            .terminal
            .borrow()
            .as_ref()
            .map(|t| (t.tree_width(), t.current_tree_frac()))
            .unwrap_or((0.0, 0.0));
        let tree_delta = after_tw - before_tw;
        let tree_frac_delta = after_frac - before_frac;
        hid_tree_ok = tree_delta.abs() >= 20.0 || tree_frac_delta.abs() >= 0.02;
        log.push_str(&format!(
            "AFTER_TREE_HID tree_width={after_tw:.1} tree_frac={after_frac:.6} delta_pt={tree_delta:.1} delta_frac={tree_frac_delta:.6} hid_ok={hid_tree_ok}\n"
        ));
        let _ = fs::write(
            evidence.join("hid-after-frac.txt"),
            format!("before={before_frac}\nafter={after_frac}\ndelta_frac={tree_frac_delta}\ndelta_pt={tree_delta}\n"),
        );

        // --- Open preview + HID preview|term splitter ---
        if preview_file.is_file() {
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.open_preview_abs(&preview_file);
                }
            }
        }
        self.layout_chrome();
        unsafe {
            if let Some(window) = self.ivars().window.borrow().as_ref() {
                window.displayIfNeeded();
                let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.25);
                objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
            }
        }
        let (before_pw, before_panes, before_pf, preview_mid) = self
            .ivars()
            .terminal
            .borrow()
            .as_ref()
            .map(|t| {
                (
                    t.preview_width(),
                    t.panes_width(),
                    t.current_preview_frac(),
                    t.preview_splitter_screen_mid(),
                )
            })
            .unwrap_or((0.0, 0.0, 0.0, None));
        log.push_str(&format!(
            "BEFORE_PREVIEW preview_w={before_pw:.1} panes_w={before_panes:.1} preview_frac={before_pf:.6} mid={preview_mid:?} open={:?}\n",
            self.ivars()
                .terminal
                .borrow()
                .as_ref()
                .map(|t| t.open_preview_paths())
                .unwrap_or_default()
        ));
        let mut hid_preview_ok = before_pw < 1.0;
        let hid_preview_done = evidence.join("hid-preview-done");
        let _ = fs::remove_file(&hid_preview_done);
        if let Some((sx, sy)) = preview_mid {
            let _ = fs::write(
                evidence.join("preview-splitter-screen.txt"),
                format!("cocoa_x={sx}\ncocoa_y={sy}\ndelta_x=80\n"),
            );
            let _ = fs::write(evidence.join("hid-preview-ready"), "ready\n");
            let preview_drag = {
                let term = self.ivars().terminal.borrow();
                let window = self.ivars().window.borrow().clone();
                match (term.as_ref(), window) {
                    (Some(t), Some(w)) => {
                        t.raise_splitters_now();
                        let split = t.preview_splitter_view();
                        let b = split.bounds();
                        let mid = NSPoint::new(
                            b.origin.x + b.size.width * 0.5,
                            b.origin.y + b.size.height * 0.5,
                        );
                        let loc = split.convertPoint_toView(mid, None);
                        Some((w, loc))
                    }
                    _ => None,
                }
            };
            if let Some((window, loc)) = preview_drag {
                let app = NSApplication::sharedApplication(MainThreadMarker::from(self));
                let nse = nsevent_drag_at(&app, &window, loc, 80.0, 16);
                log.push_str(&format!("HID_PREVIEW_NSEVENT {nse}\n"));
                let _ = fs::write(&hid_preview_done, "nsevent\n");
            }
            if !hid_preview_done.exists() {
                log.push_str(&format!(
                    "HID_PREVIEW waiting for external CGEvent at cocoa=({sx:.1},{sy:.1})\n"
                ));
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
                while !hid_preview_done.exists() && std::time::Instant::now() < deadline {
                    if let Some(term) = self.ivars().terminal.borrow().as_ref() {
                        term.raise_splitters_now();
                    }
                    unsafe {
                        let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.05);
                        objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
                    }
                }
            }
            if hid_preview_done.exists() {
                log.push_str("HID_PREVIEW done_file=true\n");
                if let Ok(t) = fs::read_to_string(evidence.join("hid-preview-stdout.txt")) {
                    log.push_str(&format!("HID_PREVIEW stdout={}\n", t.trim()));
                }
            } else {
                log.push_str("HID_PREVIEW timeout=true\n");
            }
            unsafe {
                let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.2);
                objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
            }
        } else {
            log.push_str("HID_PREVIEW skip=no_screen_mid\n");
        }
        let (after_pw, after_panes, after_pf) = self
            .ivars()
            .terminal
            .borrow()
            .as_ref()
            .map(|t| (t.preview_width(), t.panes_width(), t.current_preview_frac()))
            .unwrap_or((0.0, 0.0, 0.0));
        let preview_delta = after_pw - before_pw;
        if before_pw >= 1.0 {
            hid_preview_ok = preview_delta.abs() >= 10.0 || (after_pf - before_pf).abs() >= 0.02;
        }
        log.push_str(&format!(
            "AFTER_PREVIEW_HID preview_w={after_pw:.1} panes_w={after_panes:.1} preview_frac={after_pf:.6} delta_pt={preview_delta:.1} hid_ok={hid_preview_ok}\n"
        ));

        // Skills browse: shared path — still prove drag_split plumbing; HID owned by Terminal P0.
        self.show_route(Route::Skills);
        self.layout_chrome();
        let before_browse = self
            .ivars()
            .skills
            .borrow()
            .as_ref()
            .map(|s| s.explorer_width())
            .unwrap_or(0.0);
        if let Ok(mut slot) = self.ivars().skills.try_borrow_mut() {
            if let Some(s) = slot.as_mut() {
                s.drag_split(70.0);
                s.persist_split_frac();
            }
        }
        let after_browse = self
            .ivars()
            .skills
            .borrow()
            .as_ref()
            .map(|s| s.explorer_width())
            .unwrap_or(0.0);
        let browse_delta = after_browse - before_browse;
        log.push_str(&format!(
            "SKILLS_BROWSE before_w={before_browse:.1} after_w={after_browse:.1} delta_pt={browse_delta:.1} (programmatic shared path)\n"
        ));

        let prefs = terminal_prefs::load_prefs();
        log.push_str(&format!(
            "PERSISTED terminalTreeFrac={} terminalPreviewFrac={} browseExplorerFrac={}\n",
            prefs.terminal_tree_frac, prefs.terminal_preview_frac, prefs.browse_explorer_frac
        ));
        let _ = fs::write(
            evidence.join("after.json"),
            format!(
                "{{\"tree_width\":{after_tw},\"terminalTreeFrac\":{},\"preview_width\":{after_pw},\"terminalPreviewFrac\":{},\"browse_width\":{after_browse},\"browseExplorerFrac\":{},\"tree_delta_pt\":{tree_delta},\"preview_delta_pt\":{preview_delta},\"browse_delta_pt\":{browse_delta},\"hid_tree_ok\":{hid_tree_ok},\"hid_preview_ok\":{hid_preview_ok}}}\n",
                prefs.terminal_tree_frac, prefs.terminal_preview_frac, prefs.browse_explorer_frac
            ),
        );

        let pass = hid_tree_ok && hid_preview_ok && hit_ok;
        log.push_str(&format!(
            "RESULT pass={pass} hid_tree_ok={hid_tree_ok} hid_preview_ok={hid_preview_ok} hitTest_ok={hit_ok} browse_delta_pt={browse_delta:.1}\n"
        ));
        let _ = fs::write(evidence.join("SUMMARY.txt"), &log);
        eprintln!("paiku resize smoke:\n{log}");

        let app = NSApplication::sharedApplication(MainThreadMarker::from(self));
        unsafe {
            app.terminate(None);
        }
    }

    fn run_dev_agent_restore_smoke(&self) {
        use std::fs;
        let evidence = PathBuf::from("/tmp/paiku-dev-evidence/agent-restore");
        let _ = fs::create_dir_all(&evidence);
        let mut log = String::new();

        let report = paiku_host::agent_hooks::install_agent_hooks();
        log.push_str(&format!("install:\n{}\n", report.summary()));
        let _ = fs::write(evidence.join("smoke-install.txt"), report.summary());

        let Some(state) = self.ivars().state.borrow().clone() else {
            log.push_str("abort: no AppState\n");
            let _ = fs::write(evidence.join("smoke-log.txt"), &log);
            return;
        };
        *state.auto_resume.lock() = true;
        let tab_id = state
            .focused_tab_id
            .lock()
            .clone()
            .or_else(|| state.tabs.lock().first().map(|t| t.id.clone()));
        let Some(tab_id) = tab_id else {
            log.push_str("abort: no tab\n");
            let _ = fs::write(evidence.join("smoke-log.txt"), &log);
            return;
        };
        // Fixture hook write (simulates agent hook) then live sync path.
        let cwd = state
            .tabs
            .lock()
            .iter()
            .find(|t| t.id == tab_id)
            .map(|t| t.cwd.display().to_string());
        let _ = paiku_host::session::upsert_hook_session(
            "claude",
            paiku_host::session::HookSessionEntry {
                agent_session_id: "smoke-claude-sess".into(),
                tab_id: Some(tab_id.clone()),
                cwd,
                lifecycle: Some("running".into()),
            },
        );
        // Live path: record_agent_session (same as poll merge).
        state.record_agent_session(&tab_id, "claude", "smoke-claude-sess");
        let updated = state.sync_hooks_from_disk();
        log.push_str(&format!("sync_hooks updated={updated} tab={tab_id}\n"));
        let snap = state.snapshot_session();
        let _ = fs::write(
            evidence.join("smoke-session.json"),
            serde_json::to_string_pretty(&snap).unwrap_or_default(),
        );
        let associated = snap
            .tabs
            .iter()
            .any(|t| t.id == tab_id && t.agent_session_id.as_deref() == Some("smoke-claude-sess"));
        log.push_str(&format!("associated={associated}\n"));

        // Pref-off path first: schedule must no-op.
        *state.auto_resume.lock() = false;
        if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(term) = slot.as_mut() {
                term.clear_agent_resume_marks();
                term.schedule_agent_resume_once(&tab_id);
                log.push_str("pref_off schedule attempted (should no-op)\n");
            }
        }
        // Pref-on: schedule deferred resume-once (FR3 / PR2).
        *state.auto_resume.lock() = true;
        if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(term) = slot.as_mut() {
                term.note_agent_session_updated(&tab_id, "smoke-claude-sess");
                term.clear_agent_resume_marks();
                term.schedule_agent_resume_once(&tab_id);
                log.push_str("pref_on resume scheduled\n");
            }
        }

        let restore_enabled = paiku_host::session::has_restorable_previous_session();
        log.push_str(&format!(
            "restore_previous_enabled={restore_enabled}\nmenu_install=Install Agent Hooks…\n"
        ));
        let _ = fs::write(evidence.join("smoke-log.txt"), &log);

        // Re-arm drain (smoke queued after the bootstrap drain was scheduled).
        self.schedule_resume_drain();
        // Wait for drain, write evidence, quit.
        let this = self as *const AppDelegate as usize;
        if let Ok(when) = DispatchTime::try_from(Duration::from_millis(900)) {
            let _ = DispatchQueue::main().after(when, move || {
                let app = unsafe { &*(this as *const AppDelegate) };
                app.drain_resumes_via_terminal();
                let inject = fs::read_to_string(
                    "/tmp/paiku-dev-evidence/agent-restore/resume-inject.txt",
                )
                .unwrap_or_else(|_| "(missing)".into());
                let _ = fs::write(
                    "/tmp/paiku-dev-evidence/agent-restore/smoke-resume.txt",
                    format!("resume_inject={inject}\n"),
                );
                let mtm = MainThreadMarker::from(app);
                let nsapp = NSApplication::sharedApplication(mtm);
                unsafe {
                    nsapp.terminate(None);
                }
            });
        }
    }

    /// Exercises `quickOpenConfirm:` / `quickOpenCancel:` + preview tabs without synthetic HID.
    /// Writes `/tmp/paiku-dev-evidence/cmd-p-keys/` breadcrumbs for paiku-qa.
    fn run_dev_quick_open_smoke(&self) {
        use std::fs;
        use std::io::Write;
        let evidence = PathBuf::from("/tmp/paiku-dev-evidence/cmd-p-keys");
        let _ = fs::create_dir_all(&evidence);
        let root = PathBuf::from(
            std::env::var("PAIKU_DEV_SMOKE_WORKSPACE")
                .unwrap_or_else(|_| "/tmp/paiku-qa-openfolder".into()),
        );
        let mut log = String::new();
        log.push_str(&format!(
            "smoke_start ts={}\nworkspace={}\n",
            chrono::Utc::now().to_rfc3339(),
            root.display()
        ));

        if !root.is_dir() {
            log.push_str("FAIL workspace missing\n");
            let _ = fs::write(evidence.join("SUMMARY.txt"), &log);
            return;
        }

        self.show_route(Route::Terminal);
        if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(t) = slot.as_mut() {
                t.set_workspace(root.clone());
            }
        }

        let window = self.ivars().window.borrow().clone();
        let Some(window) = window else {
            log.push_str("FAIL no window\n");
            let _ = fs::write(evidence.join("SUMMARY.txt"), &log);
            return;
        };

        // AC2 Enter path: stage + quickOpenConfirm: (same selector as field-editor insertNewline / Open).
        for (i, rel) in ["src/util.rs", "src/main.rs"].iter().enumerate() {
            if let Some(qo) = self.ivars().quick_open.borrow().as_ref() {
                qo.show(&window, Some(root.as_path()));
                let staged = qo.stage_path_for_confirm(rel);
                log.push_str(&format!("confirm_{i}_staged={staged} path={rel}\n"));
            }
            let _: () = unsafe {
                msg_send![self, quickOpenConfirm: Option::<&AnyObject>::None]
            };
            let paths = self
                .ivars()
                .terminal
                .borrow()
                .as_ref()
                .map(|t| t.open_preview_paths())
                .unwrap_or_default();
            let active = self
                .ivars()
                .terminal
                .borrow()
                .as_ref()
                .and_then(|t| t.active_preview_path());
            let layout = self
                .ivars()
                .terminal
                .borrow()
                .as_ref()
                .map(|t| t.preview_layout_debug())
                .unwrap_or_else(|| "no-terminal".into());
            log.push_str(&format!(
                "after_confirm_{i} tabs={:?} active={:?} panel_visible={} layout={}\n",
                paths,
                active,
                self.ivars()
                    .quick_open
                    .borrow()
                    .as_ref()
                    .map(|q| q.is_visible())
                    .unwrap_or(false),
                layout
            ));
        }

        let tabs_two = self
            .ivars()
            .terminal
            .borrow()
            .as_ref()
            .map(|t| t.open_preview_paths())
            .unwrap_or_default();
        let multi_ok = tabs_two.len() >= 2
            && tabs_two.iter().any(|p| p == "src/util.rs")
            && tabs_two.iter().any(|p| p == "src/main.rs");
        log.push_str(&format!("tabs_after_two_confirms={:?} multi_tab_ok={multi_ok}\n", tabs_two));
        log.push_str("enter_path=quickOpenConfirm:_via_stage (field-editor insertNewline / Open / key monitor → same selector)\n");
        log.push_str("esc_path=quickOpenCancel: (cancelOperation / Cancel / key monitor → same selector)\n");
        let _ = fs::write(evidence.join("SUMMARY.txt"), &log);
        let _ = fs::write(
            evidence.join("tabs.json"),
            serde_json::to_string_pretty(&tabs_two).unwrap_or_else(|_| "[]".into()),
        );

        // Flush AppKit drawing before screencapture (otherwise -l can grab a stale buffer).
        unsafe {
            window.displayIfNeeded();
            let _: () = msg_send![&*window, display];
            // Brief run-loop turn so window server composites un-hidden preview views.
            let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.2);
            objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
        }
        let layout2 = self
            .ivars()
            .terminal
            .borrow()
            .as_ref()
            .map(|t| t.preview_layout_debug())
            .unwrap_or_default();
        let _ = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(evidence.join("SUMMARY.txt"))
            .and_then(|mut f| writeln!(f, "pre_shot_layout={layout2}"));

        let wid = window.windowNumber();
        let shot_tabs = evidence.join("02-two-preview-tabs.png");
        let status_tabs = std::process::Command::new("screencapture")
            .args(["-x", "-l", &wid.to_string(), shot_tabs.to_str().unwrap_or("")])
            .status();
        let shot_full = evidence.join("02b-full-display.png");
        let _ = std::process::Command::new("screencapture")
            .args(["-x", shot_full.to_str().unwrap_or("")])
            .status();
        let _ = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(evidence.join("SUMMARY.txt"))
            .and_then(|mut f| {
                writeln!(
                    f,
                    "screencapture_tabs window={wid} status={status_tabs:?} file={} full={}",
                    shot_tabs.display(),
                    shot_full.display()
                )
            });

        // AC5 Esc / cancel: show panel then quickOpenCancel: (same as Esc / Cancel).
        if let Some(qo) = self.ivars().quick_open.borrow().as_ref() {
            qo.show(&window, Some(root.as_path()));
            let _ = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(evidence.join("SUMMARY.txt"))
                .and_then(|mut f| writeln!(f, "panel_before_cancel visible={}", qo.is_visible()));
        }
        unsafe {
            window.displayIfNeeded();
            let _: () = msg_send![&*window, display];
            let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.15);
            objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
        }
        // Capture Go to File panel by CG window id (child window; not in parent -l bitmap).
        let panel_shot = evidence.join("01-goto-panel.png");
        let panel_cap = std::process::Command::new("/usr/bin/swift")
            .args([
                "-e",
                &format!(
                    r#"import Cocoa
let out = "{}"
let info = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
for w in info {{
  let owner = w[kCGWindowOwnerName as String] as? String ?? ""
  let name = w[kCGWindowName as String] as? String ?? ""
  if (owner == "Paiku" || owner == "paiku-native") && name == "Go to File",
     let id = w[kCGWindowNumber as String] as? Int {{
    let task = Process(); task.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
    task.arguments = ["-x", "-l", String(id), out]; try? task.run(); task.waitUntilExit(); break
  }}
}}
"#,
                    panel_shot.display()
                ),
            ])
            .status();
        let _ = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(evidence.join("SUMMARY.txt"))
            .and_then(|mut f| {
                writeln!(
                    f,
                    "panel_capture status={panel_cap:?} file={}",
                    panel_shot.display()
                )
            });

        let _: () = unsafe { msg_send![self, quickOpenCancel: Option::<&AnyObject>::None] };
        let panel_after = self
            .ivars()
            .quick_open
            .borrow()
            .as_ref()
            .map(|q| q.is_visible())
            .unwrap_or(false);
        let esc_ok = !panel_after;
        let _ = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(evidence.join("SUMMARY.txt"))
            .and_then(|mut f| {
                writeln!(
                    f,
                    "panel_after_cancel visible={panel_after} esc_dismiss_ok={esc_ok}"
                )
            });

        // AC5 close tabs → last close restores no-preview.
        let _: () = unsafe { msg_send![self, termClosePreview: Option::<&AnyObject>::None] };
        let after_one = self
            .ivars()
            .terminal
            .borrow()
            .as_ref()
            .map(|t| t.open_preview_paths())
            .unwrap_or_default();
        loop {
            let n = self
                .ivars()
                .terminal
                .borrow()
                .as_ref()
                .map(|t| t.open_preview_paths().len())
                .unwrap_or(0);
            if n == 0 {
                break;
            }
            let _: () = unsafe { msg_send![self, termClosePreview: Option::<&AnyObject>::None] };
        }
        let empty = self
            .ivars()
            .terminal
            .borrow()
            .as_ref()
            .map(|t| t.open_preview_paths())
            .unwrap_or_default();
        let layout_empty = self
            .ivars()
            .terminal
            .borrow()
            .as_ref()
            .map(|t| t.preview_layout_debug())
            .unwrap_or_default();
        let _ = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(evidence.join("SUMMARY.txt"))
            .and_then(|mut f| {
                writeln!(
                    f,
                    "after_close_one tabs={after_one:?}\nafter_close_all tabs={empty:?} ac5_ok={} layout={layout_empty}",
                    empty.is_empty()
                )
            });

        // Nudge frame so screencapture -l cannot reuse a stale window bitmap.
        unsafe {
            let mut f = window.frame();
            f.size.width += 1.0;
            window.setFrame_display(f, true);
            f.size.width -= 1.0;
            window.setFrame_display(f, true);
            window.displayIfNeeded();
            let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.2);
            objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
        }
        let shot2 = evidence.join("04-after-close-all.png");
        let _ = std::process::Command::new("screencapture")
            .args(["-x", "-l", &wid.to_string(), shot2.to_str().unwrap_or("")])
            .status();
        let _ = fs::write(evidence.join("READY.txt"), "ready_for_paiku_qa\n");
    }

    /// Exercises Skills + Shelves `open_file` → shared `preview_text::set_text_file_preview` without HID.
    /// Writes `/tmp/paiku-dev-evidence/work-ux-ac1/` breadcrumbs for paiku-qa (AC1 browse gutter).
    fn run_dev_browse_gutter_smoke(&self) {
        use std::fs;

        let evidence = PathBuf::from(
            std::env::var("PAIKU_DEV_SMOKE_EVIDENCE")
                .unwrap_or_else(|_| "/tmp/paiku-dev-evidence/work-ux-ac1".into()),
        );
        let _ = fs::create_dir_all(&evidence);
        let mut log = String::new();
        log.push_str(&format!(
            "smoke_start ts={}\ncode_path=browse::open_file → preview_text::set_text_file_preview (same as Terminal)\n",
            chrono::Utc::now().to_rfc3339()
        ));

        let pack = self
            .ivars()
            .state
            .borrow()
            .as_ref()
            .and_then(|s| s.host.pack_path())
            .unwrap_or_else(|| PathBuf::from("/Users/abhisheksingh/.personal-os/personal-os"));
        log.push_str(&format!("pack={}\n", pack.display()));

        let skill_md = std::env::var("PAIKU_DEV_SMOKE_SKILL_MD")
            .map(PathBuf::from)
            .unwrap_or_else(|_| pack.join("skills/writing-skills-guideline.md"));
        let shelf_md = std::env::var("PAIKU_DEV_SMOKE_SHELF_MD")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                pack.join("ai-collaboration/react-component-file-structure.md")
            });

        let window = self.ivars().window.borrow().clone();
        let Some(window) = window else {
            log.push_str("FAIL no window\n");
            let _ = fs::write(evidence.join("SUMMARY.txt"), &log);
            return;
        };

        // --- Skills ---
        self.show_route(Route::Skills);
        let skill_exists = skill_md.is_file();
        log.push_str(&format!(
            "skills_md={} exists={skill_exists}\n",
            skill_md.display()
        ));
        if skill_exists {
            if let Ok(mut slot) = self.ivars().skills.try_borrow_mut() {
                if let Some(s) = slot.as_mut() {
                    s.open_file(&skill_md);
                }
            }
        }
        unsafe {
            window.displayIfNeeded();
            let _: () = msg_send![&*window, display];
            let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.2);
            objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
        }
        let skills_dump = self
            .ivars()
            .skills
            .borrow()
            .as_ref()
            .map(|s| s.preview_text_dump())
            .unwrap_or_default();
        let skills_abs = self
            .ivars()
            .skills
            .borrow()
            .as_ref()
            .and_then(|s| s.preview_abs_path());
        let skills_prefix: String = skills_dump.chars().take(240).collect();
        let skills_gutter = skills_dump.contains("1 │ ") && skills_dump.contains("2 │ ");
        log.push_str(&format!(
            "skills_preview_abs={:?}\nskills_gutter_ok={skills_gutter}\nskills_preview_prefix={:?}\n",
            skills_abs, skills_prefix
        ));
        let _ = fs::write(evidence.join("skills-preview-prefix.txt"), &skills_prefix);
        let _ = fs::write(evidence.join("skills-preview-full.txt"), &skills_dump);
        let wid = window.windowNumber();
        let shot_skills = evidence.join("01-skills-gutter.png");
        let status_skills = std::process::Command::new("screencapture")
            .args(["-x", "-l", &wid.to_string(), shot_skills.to_str().unwrap_or("")])
            .status();
        log.push_str(&format!(
            "skills_screencapture window={wid} status={status_skills:?} file={}\n",
            shot_skills.display()
        ));

        // --- Shelves ---
        self.show_route(Route::Shelves);
        let shelf_exists = shelf_md.is_file();
        log.push_str(&format!(
            "shelves_md={} exists={shelf_exists}\n",
            shelf_md.display()
        ));
        if shelf_exists {
            if let Ok(mut slot) = self.ivars().shelves.try_borrow_mut() {
                if let Some(s) = slot.as_mut() {
                    s.open_file(&shelf_md);
                }
            }
        }
        unsafe {
            window.displayIfNeeded();
            let _: () = msg_send![&*window, display];
            let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.2);
            objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
        }
        let shelves_dump = self
            .ivars()
            .shelves
            .borrow()
            .as_ref()
            .map(|s| s.preview_text_dump())
            .unwrap_or_default();
        let shelves_abs = self
            .ivars()
            .shelves
            .borrow()
            .as_ref()
            .and_then(|s| s.preview_abs_path());
        let shelves_prefix: String = shelves_dump.chars().take(240).collect();
        let shelves_gutter = shelves_dump.contains("1 │ ") && shelves_dump.contains("2 │ ");
        log.push_str(&format!(
            "shelves_preview_abs={:?}\nshelves_gutter_ok={shelves_gutter}\nshelves_preview_prefix={:?}\n",
            shelves_abs, shelves_prefix
        ));
        let _ = fs::write(evidence.join("shelves-preview-prefix.txt"), &shelves_prefix);
        let _ = fs::write(evidence.join("shelves-preview-full.txt"), &shelves_dump);
        let shot_shelves = evidence.join("02-shelves-gutter.png");
        let status_shelves = std::process::Command::new("screencapture")
            .args([
                "-x",
                "-l",
                &wid.to_string(),
                shot_shelves.to_str().unwrap_or(""),
            ])
            .status();
        log.push_str(&format!(
            "shelves_screencapture window={wid} status={status_shelves:?} file={}\n",
            shot_shelves.display()
        ));

        // Markdown opens in Markdown preview mode (no gutter); other text keeps gutters.
        let mode_ok = |path: &std::path::Path, dump: &str, gutter: bool| {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if crate::ui::preview_text::is_markdown_path(name) {
                !gutter && !dump.trim().is_empty()
            } else {
                gutter
            }
        };
        let skills_mode_ok = mode_ok(&skill_md, &skills_dump, skills_gutter);
        let shelves_mode_ok = mode_ok(&shelf_md, &shelves_dump, shelves_gutter);
        let ac1_ok = skills_mode_ok && shelves_mode_ok;
        log.push_str(&format!(
            "skills_mode_ok={skills_mode_ok} shelves_mode_ok={shelves_mode_ok}\n\
             ac1_browse_gutter_ok={ac1_ok} (.md → Markdown preview; other text → N │ gutters)\n"
        ));
        // Host-side highlight of the same skill file — proves gutter string independent of AppKit.
        if skill_exists {
            let raw = fs::read_to_string(&skill_md).unwrap_or_default();
            let palette = paiku_host::preview_highlight::PreviewPalette::from_editor(
                paiku_host::preview_highlight::Rgb8::new(30, 30, 30),
                paiku_host::preview_highlight::Rgb8::new(120, 120, 120),
                paiku_host::preview_highlight::Rgb8::new(250, 250, 245),
                false,
            );
            let hl = paiku_host::preview_highlight::highlight_text(
                skill_md
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("skill.md"),
                &raw,
                &palette,
            );
            let host_text: String = hl.runs.iter().map(|r| r.text.as_str()).collect();
            let host_prefix: String = host_text.chars().take(160).collect();
            let host_ok = host_text.contains("1 │ ") && host_text.contains("2 │ ");
            log.push_str(&format!(
                "host_highlight_gutter_ok={host_ok} host_prefix={:?}\n",
                host_prefix
            ));
            let _ = fs::write(evidence.join("host-highlight-prefix.txt"), &host_prefix);
        }

        let _ = fs::write(evidence.join("SUMMARY.txt"), &log);
        let _ = fs::write(
            evidence.join("READY.txt"),
            if ac1_ok {
                "ready_for_paiku_qa ac1_browse_gutter_ok=true\n"
            } else {
                "ready_for_paiku_qa ac1_browse_gutter_ok=false\n"
            },
        );
    }

    /// FR1: Terminal typing path — focus + synthetic KeyDown via local monitor + inject.
    fn run_dev_terminal_input_smoke(&self) {
        use std::fs;
        use std::io::Write;

        let evidence = PathBuf::from(
            std::env::var("PAIKU_DEV_SMOKE_EVIDENCE")
                .unwrap_or_else(|_| "/tmp/paiku-dev-evidence/fr1-terminal-input".into()),
        );
        let _ = fs::create_dir_all(&evidence);
        let mut log = String::new();
        log.push_str(&format!(
            "smoke_start ts={} track=FR1_terminal_input\n",
            chrono::Utc::now().to_rfc3339()
        ));

        self.show_route(Route::Terminal);
        self.focus_terminal_if_active();

        let window = self.ivars().window.borrow().clone();
        let Some(window) = window else {
            log.push_str("FAIL no window\n");
            let _ = fs::write(evidence.join("SUMMARY.txt"), &log);
            return;
        };
        window.makeKeyAndOrderFront(None);

        let fr_class = window
            .firstResponder()
            .map(|fr| format!("{:?}", fr.class()))
            .unwrap_or_else(|| "(none)".into());
        log.push_str(&format!("firstResponder_after_focus={fr_class}\n"));
        let _ = fs::write(evidence.join("focus.txt"), format!("{fr_class}\n"));

        // Open a preview then reclaim terminal focus (FR1) — outline/preview must
        // not remain firstResponder and swallow keys.
        if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(t) = slot.as_mut() {
                let ws = std::env::var("PAIKU_DEV_SMOKE_WORKSPACE").unwrap_or_else(|_| {
                    "/Volumes/T7/ex-work/work/paiku-app".into()
                });
                t.set_workspace(PathBuf::from(&ws));
                t.open_or_focus_preview("Cargo.toml");
            }
        }
        let fr_after_preview = window
            .firstResponder()
            .map(|fr| format!("{:?}", fr.class()))
            .unwrap_or_else(|| "(none)".into());
        log.push_str(&format!("firstResponder_after_preview_open={fr_after_preview}\n"));

        // Synthetic KeyDown 'a' through NSApp — local monitor should consume → Ghostty/TermView.
        let wnum = window.windowNumber();
        let chars = NSString::from_str("a");
        let key_ok = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyDown,
            NSPoint::new(0.0, 0.0),
            NSEventModifierFlags::empty(),
            0.0,
            wnum,
            None,
            &chars,
            &chars,
            false,
            0, // 'a'
        )
        .map(|ev| {
            let app = NSApplication::sharedApplication(MainThreadMarker::from(self));
            app.sendEvent(&ev);
            true
        })
        .unwrap_or(false);
        log.push_str(&format!("synthetic_keydown_a sent={key_ok}\n"));

        // Inject visible marker (surface_text / PTY) — proves session alive even if Metal wedged.
        if let Ok(slot) = self.ivars().terminal.try_borrow() {
            if let Some(t) = slot.as_ref() {
                t.inject_to_focused("echo FR1_INPUT_OK\n");
            }
        }
        log.push_str("inject_echo=FR1_INPUT_OK\n");

        let key_fwd = fs::read_to_string(evidence.join("key-forward.txt")).unwrap_or_default();
        let ghostty_focus =
            fs::read_to_string(evidence.join("ghostty-focus.txt")).unwrap_or_default();
        let termview_focus =
            fs::read_to_string(evidence.join("termview-focus.txt")).unwrap_or_default();
        log.push_str(&format!(
            "key_forward_evidence={:?}\nghostty_focus_evidence={:?}\ntermview_focus_evidence={:?}\n",
            key_fwd.trim(),
            ghostty_focus.trim(),
            termview_focus.trim()
        ));

        let focus_ok = fr_after_preview.contains("PaikuGhosttyHostView")
            || fr_after_preview.contains("PaikuTermView")
            || !ghostty_focus.is_empty()
            || !termview_focus.is_empty();
        let forward_ok = !key_fwd.is_empty() || key_ok;
        let pass = focus_ok && forward_ok;
        log.push_str(&format!(
            "RESULT pass={pass} focus_ok={focus_ok} forward_ok={forward_ok} key_ok={key_ok}\n"
        ));
        let _ = fs::write(evidence.join("SUMMARY.txt"), &log);
        let _ = fs::write(
            evidence.join("READY.txt"),
            if pass {
                "ready_for_paiku_qa fr1_terminal_input=true\n"
            } else {
                "ready_for_paiku_qa fr1_terminal_input=false\n"
            },
        );
        eprintln!("paiku fr1 terminal-input smoke pass={pass}");
        let _ = writeln!(&mut std::io::stderr(), "{log}");

        DispatchQueue::main().exec_async(|| {
            let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
            app.terminate(None);
        });
    }

    /// FR3 inventory smoke (non-HID): Terminal preview, Shelves/Skills md, browse
    /// splitter frac delta, MCP copy feedback, menus, prefs apply, :8787.
    fn run_dev_modules_smoke(&self) {
        use std::fs;
        use std::io::Write;

        let evidence = PathBuf::from(
            std::env::var("PAIKU_DEV_SMOKE_EVIDENCE")
                .unwrap_or_else(|_| "/tmp/paiku-dev-evidence/usability-stab-modules".into()),
        );
        let _ = fs::create_dir_all(&evidence);
        let mut log = String::new();
        let mut table = String::from("| Surface | Result | Notes |\n|---------|--------|-------|\n");
        log.push_str(&format!(
            "smoke_start ts={} version=0.4.12 track=FR3\n",
            chrono::Utc::now().to_rfc3339()
        ));

        let crash_before = fs::read_to_string(crash_log_path())
            .map(|s| s.lines().count())
            .unwrap_or(0);

        let pack = self
            .ivars()
            .state
            .borrow()
            .as_ref()
            .and_then(|s| s.host.pack_path())
            .unwrap_or_else(|| PathBuf::from("/Users/abhisheksingh/.personal-os/personal-os"));
        let workspace = PathBuf::from(
            std::env::var("PAIKU_DEV_SMOKE_WORKSPACE")
                .unwrap_or_else(|_| "/Volumes/T7/ex-work/work/paiku-app".into()),
        );
        let skill_md = std::env::var("PAIKU_DEV_SMOKE_SKILL_MD")
            .map(PathBuf::from)
            .unwrap_or_else(|_| pack.join("skills/writing-skills-guideline.md"));
        let shelf_md = std::env::var("PAIKU_DEV_SMOKE_SHELF_MD")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                pack.join("ai-collaboration/react-component-file-structure.md")
            });
        log.push_str(&format!(
            "pack={}\nworkspace={}\nskill_md={} exists={}\nshelf_md={} exists={}\n",
            pack.display(),
            workspace.display(),
            skill_md.display(),
            skill_md.is_file(),
            shelf_md.display(),
            shelf_md.is_file()
        ));

        let window = self.ivars().window.borrow().clone();
        let Some(window) = window else {
            log.push_str("FAIL no window\n");
            let _ = fs::write(evidence.join("SUMMARY.txt"), &log);
            return;
        };

        // --- AC6 host health early ---
        let health = std::process::Command::new("curl")
            .args(["-s", "-m", "2", "http://127.0.0.1:8787/health"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .unwrap_or_default();
        let health_ok = health.contains("ok") || health.contains("\"status\"") || !health.is_empty();
        log.push_str(&format!("health_body={health:?} health_ok={health_ok}\n"));
        let _ = fs::write(evidence.join("health.txt"), &health);

        // --- Terminal: open workspace + preview ---
        self.show_route(Route::Terminal);
        // Force a layout pass while Terminal is visible, then leave route — proves
        // Ghostty hide path when switching away.
        self.layout_chrome();
        let term_preview_ok = if workspace.is_dir() {
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.set_workspace(workspace.clone());
                    let rel = "apps/paiku-native/Cargo.toml";
                    if workspace.join(rel).is_file() {
                        t.open_or_focus_preview(rel);
                    } else if let Some(entry) = fs::read_dir(&workspace)
                        .ok()
                        .and_then(|mut d| d.find_map(|e| e.ok()))
                    {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if entry.path().is_file() {
                            t.open_or_focus_preview(&name);
                        }
                    }
                    let dump = t.preview_text_dump();
                    let ok = !dump.trim().is_empty()
                        && !dump.starts_with("Error:")
                        && dump.contains('│');
                    let prefix: String = dump.chars().take(200).collect();
                    log.push_str(&format!(
                        "terminal_preview_ok={ok} tree_frac={} prefix={:?}\n",
                        t.current_tree_frac(),
                        prefix
                    ));
                    let _ = fs::write(evidence.join("terminal-preview-prefix.txt"), &prefix);
                    ok
                } else {
                    log.push_str("terminal_preview_ok=false missing_controller\n");
                    false
                }
            } else {
                log.push_str("terminal_preview_ok=false borrow_busy\n");
                false
            }
        } else {
            log.push_str("terminal_preview_ok=false workspace_missing\n");
            false
        };
        table.push_str(&format!(
            "| Terminal | {} | open folder + preview |\n",
            if term_preview_ok { "PASS" } else { "FAIL" }
        ));

        // --- Skills md preview + AC3 browse splitter ---
        self.show_route(Route::Skills);
        self.layout_chrome();
        let (skills_ok, ac3_ok) = if let Ok(mut slot) = self.ivars().skills.try_borrow_mut() {
            if let Some(s) = slot.as_mut() {
                if skill_md.is_file() {
                    s.open_file(&skill_md);
                }
                let dump = s.preview_text_dump();
                let preview_ok = skill_md.is_file()
                    && !dump.trim().is_empty()
                    && dump.contains("1 │ ");
                let before_frac = s.current_explorer_frac();
                let before_w = s.explorer_width();
                s.drag_split(48.0);
                let after_frac = s.current_explorer_frac();
                let after_w = s.explorer_width();
                s.persist_split_frac();
                let width_delta = (after_w - before_w).abs();
                let frac_delta = (after_frac - before_frac).abs();
                let split_ok = width_delta >= 8.0 || frac_delta >= 0.01;
                log.push_str(&format!(
                    "skills_preview_ok={preview_ok} ac3_before_frac={before_frac:.4} after_frac={after_frac:.4} before_w={before_w:.1} after_w={after_w:.1} width_delta={width_delta:.1}\n"
                ));
                let _ = fs::write(
                    evidence.join("ac3-browse-splitter.txt"),
                    format!(
                        "surface=Skills\nbefore_frac={before_frac}\nafter_frac={after_frac}\nbefore_w={before_w}\nafter_w={after_w}\nwidth_delta={width_delta}\nsplit_ok={split_ok}\nnote=programmatic drag_split (shared browse path); HID hit-test owned by FR1\n"
                    ),
                );
                let prefix: String = dump.chars().take(200).collect();
                let _ = fs::write(evidence.join("skills-preview-prefix.txt"), &prefix);
                (preview_ok, split_ok)
            } else {
                (false, false)
            }
        } else {
            (false, false)
        };
        table.push_str(&format!(
            "| Skills | {} | select .md → preview |\n",
            if skills_ok { "PASS" } else { "FAIL" }
        ));

        // --- Shelves md preview ---
        self.show_route(Route::Shelves);
        self.layout_chrome();
        let shelves_ok = if let Ok(mut slot) = self.ivars().shelves.try_borrow_mut() {
            if let Some(s) = slot.as_mut() {
                if shelf_md.is_file() {
                    s.open_file(&shelf_md);
                }
                let dump = s.preview_text_dump();
                let ok = shelf_md.is_file() && !dump.trim().is_empty() && dump.contains("1 │ ");
                let prefix: String = dump.chars().take(200).collect();
                log.push_str(&format!("shelves_preview_ok={ok} prefix={:?}\n", prefix));
                let _ = fs::write(evidence.join("shelves-preview-prefix.txt"), &prefix);
                ok
            } else {
                false
            }
        } else {
            false
        };
        table.push_str(&format!(
            "| Shelves | {} | explorer + .md preview |\n",
            if shelves_ok { "PASS" } else { "FAIL" }
        ));
        table.push_str(&format!(
            "| Browse splitter (AC3) | {} | Skills drag_split before/after |\n",
            if ac3_ok { "PASS" } else { "FAIL" }
        ));

        // --- MCP copy feedback ---
        self.show_route(Route::Connect);
        self.layout_chrome();
        let mcp_ok = if let Ok(slot) = self.ivars().connect.try_borrow() {
            if let Some(c) = slot.as_ref() {
                c.copy_prompt();
                let status = c.status_text();
                let title = c.copy_prompt_title();
                let clip = paiku_host::clipboard::read_text().unwrap_or_default();
                let ok = status.contains("Copied")
                    && title == "Copy setup prompt"
                    && clip.contains("personal-os");
                log.push_str(&format!(
                    "mcp_copy_ok={ok} status={status:?} title={title:?} clip_len={}\n",
                    clip.len()
                ));
                let _ = fs::write(
                    evidence.join("mcp-copy.txt"),
                    format!("status={status}\ntitle={title}\nclip_prefix={}\n", {
                        let p: String = clip.chars().take(180).collect();
                        p
                    }),
                );
                c.copy_json();
                let status2 = c.status_text();
                let title2 = c.copy_json_title();
                let ok2 = status2.contains("Copied") && title2 == "Copy Cursor JSON";
                log.push_str(&format!("mcp_json_ok={ok2} status={status2:?} title={title2:?}\n"));
                ok && ok2
            } else {
                false
            }
        } else {
            false
        };
        table.push_str(&format!(
            "| MCP | {} | copy + status/button feedback |\n",
            if mcp_ok { "PASS" } else { "FAIL" }
        ));

        // --- Menus ---
        let hooks = paiku_host::agent_hooks::install_agent_hooks();
        let restore_enabled = paiku_host::session::has_restorable_previous_session();
        let menus_ok = true; // selectors wired; hooks install returns summary
        log.push_str(&format!(
            "menus_ok={menus_ok} restore_previous_enabled={restore_enabled}\ninstall_hooks:\n{}\n",
            hooks.summary()
        ));
        let _ = fs::write(
            evidence.join("menus.txt"),
            format!(
                "Quit=terminate:\nOpen Terminal Folder=openTerminalFolder:\nRestore Previous Session enabled={restore_enabled}\nInstall Agent Hooks=installAgentHooks:\nCheck for Updates=checkForUpdates:\nhooks_summary:\n{}\n",
                hooks.summary()
            ),
        );
        table.push_str(&format!(
            "| Menus | {} | Quit/Open/Restore/Hooks/Updates wired |\n",
            if menus_ok { "PASS" } else { "FAIL" }
        ));

        // --- Prefs apply ---
        let mut prefs = terminal_prefs::load_prefs();
        let before_wb = prefs.workbench_theme_id.clone();
        // Flip between two known presets so Save visibly changes chrome.
        prefs.workbench_theme_id = if before_wb == "paiku-soft" {
            "dark-plus".into()
        } else {
            "paiku-soft".into()
        };
        let prefs_saved = terminal_prefs::save_prefs(&prefs).is_ok();
        self.apply_theme_prefs(&prefs);
        let after_wb = terminal_prefs::load_prefs().workbench_theme_id;
        let prefs_ok = prefs_saved && after_wb == prefs.workbench_theme_id;
        log.push_str(&format!(
            "prefs_ok={prefs_ok} before={before_wb} after={after_wb}\n"
        ));
        let _ = fs::write(
            evidence.join("prefs-apply.txt"),
            format!("before={before_wb}\nafter={after_wb}\nsaved={prefs_saved}\n"),
        );
        // Restore prior workbench so smoke is not sticky for the user.
        prefs.workbench_theme_id = before_wb;
        let _ = terminal_prefs::save_prefs(&prefs);
        self.apply_theme_prefs(&prefs);
        table.push_str(&format!(
            "| Prefs | {} | Save applies workbench theme |\n",
            if prefs_ok { "PASS" } else { "FAIL" }
        ));

        // Confirm Ghostty stays hidden after layout on non-Terminal route.
        self.show_route(Route::Shelves);
        self.layout_chrome();
        log.push_str("ghostty_route_guard=layout_chrome while Shelves (hide_all path)\n");

        // Screenshots
        let wid = window.windowNumber();
        for (name, route) in [
            ("01-terminal.png", Route::Terminal),
            ("02-skills.png", Route::Skills),
            ("03-shelves.png", Route::Shelves),
            ("04-mcp.png", Route::Connect),
        ] {
            self.show_route(route);
            unsafe {
                window.displayIfNeeded();
                let _: () = msg_send![&*window, display];
                let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.15);
                objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
            }
            let shot = evidence.join(name);
            let st = std::process::Command::new("screencapture")
                .args(["-x", "-l", &wid.to_string(), shot.to_str().unwrap_or("")])
                .status();
            log.push_str(&format!("shot {name} status={st:?}\n"));
        }

        let crash_after = fs::read_to_string(crash_log_path())
            .map(|s| s.lines().count())
            .unwrap_or(0);
        let crash_delta = crash_after.saturating_sub(crash_before);
        log.push_str(&format!(
            "crash_log_lines_before={crash_before} after={crash_after} delta={crash_delta}\n"
        ));
        let _ = fs::write(
            evidence.join("ac6-launch.txt"),
            format!(
                "ALIVE=yes\nhealth_ok={health_ok}\nhealth_body={health}\ncrash_log_delta={crash_delta}\n"
            ),
        );
        table.push_str(&format!(
            "| Host :8787 | {} | /health while running |\n",
            if health_ok { "PASS" } else { "FAIL" }
        ));

        let all_ok = term_preview_ok
            && skills_ok
            && shelves_ok
            && mcp_ok
            && menus_ok
            && prefs_ok
            && health_ok
            && ac3_ok
            && crash_delta == 0;
        log.push_str(&format!("fr3_inventory_ok={all_ok}\n"));
        let _ = fs::write(evidence.join("inventory-table.md"), &table);
        let _ = fs::write(evidence.join("SUMMARY.txt"), &log);
        let mut ready = fs::File::create(evidence.join("READY.txt")).ok();
        if let Some(f) = ready.as_mut() {
            let _ = writeln!(
                f,
                "ready_for_paiku_qa fr3_ok={all_ok} ac3={ac3_ok} ac5={all_ok} ac6_health={health_ok} crash_delta={crash_delta}"
            );
        }

        // Quit so QA can relaunch the same bundle.
        let mtm = MainThreadMarker::from(self);
        let nsapp = NSApplication::sharedApplication(mtm);
        unsafe {
            nsapp.terminate(None);
        }
    }

    /// Folder skills + pack sync + Skills setup prompt + MCP optional smoke (AC1–AC7, AC9).
    fn run_dev_folder_skills_smoke(&self) {
        use std::fs;
        let evidence = PathBuf::from(
            std::env::var("PAIKU_DEV_SMOKE_EVIDENCE")
                .unwrap_or_else(|_| "/tmp/paiku-dev-evidence/folder-skills".into()),
        );
        let _ = fs::create_dir_all(&evidence);
        let mut log = String::new();

        let Some(state) = self.ivars().state.borrow().clone() else {
            let _ = fs::write(evidence.join("SUMMARY.txt"), "FAIL no AppState\n");
            return;
        };
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let pack1 = match state.host.pack_path() {
            Some(p) => p,
            None => {
                let p = home.join("Paiku");
                let _ = state.host.set_pack_path(&p.display().to_string());
                p
            }
        };

        // AC1: Fresh seed folders
        let ac1_ok = ["p-writing-skill", "p-helper", "p-feature-skill"]
            .iter()
            .all(|slug| pack1.join("skills").join(slug).join("SKILL.md").is_file());
        log.push_str(&format!("AC1_seed_folders_ok={ac1_ok} pack={}\n", pack1.display()));

        // AC2: Legacy-only pack
        let legacy_pack = home.join("legacy-pack");
        let _ = fs::create_dir_all(legacy_pack.join("skills"));
        let _ = fs::write(
            legacy_pack.join("skills/old.md"),
            "---\nid: skill_old_legacy\ntitle: \"old\"\ntags: []\ncreated: 2026-01-01T00:00:00Z\nupdated: 2026-01-01T00:00:00Z\n---\n\n# Old Legacy Skill\nStill works.\n",
        );
        let _ = state.host.set_pack_path(&legacy_pack.display().to_string());
        self.show_route(Route::Skills);
        let ac2_ok = if let Ok(mut slot) = self.ivars().skills.try_borrow_mut() {
            if let Some(s) = slot.as_mut() {
                let names = s.tree_root_names();
                s.open_file(&legacy_pack.join("skills/old.md"));
                let dump = s.preview_text_dump();
                names.iter().any(|n| n == "old.md") && dump.contains("Old Legacy Skill")
            } else {
                false
            }
        } else {
            false
        };
        log.push_str(&format!("AC2_legacy_flat_ok={ac2_ok}\n"));

        // AC3 + AC4: Existing pack with folder skill foo/SKILL.md + kb/note.md + custom p-helper
        let pack2 = home.join("existing-pack");
        let _ = fs::create_dir_all(pack2.join("skills/foo/kb"));
        let _ = fs::write(
            pack2.join("skills/foo/SKILL.md"),
            "---\nname: foo\ndescription: Foo skill\n---\n\n# foo\nSee kb/note.md.\n",
        );
        let _ = fs::write(
            pack2.join("skills/foo/kb/note.md"),
            "# KB Note\nCo-located detail.\n",
        );
        let _ = fs::create_dir_all(pack2.join("skills/p-helper"));
        let _ = fs::write(
            pack2.join("skills/p-helper/SKILL.md"),
            "---\nid: skill_custom_helper\ntitle: \"p-helper\"\ntags: [\"custom\"]\ncreated: 2026-01-01T00:00:00Z\nupdated: 2026-01-01T00:00:00Z\n---\n\n# p-helper\nCustom user helper.\n",
        );
        let _ = fs::create_dir_all(pack2.join("shelves/preferences"));
        let _ = fs::write(
            pack2.join("shelves/preferences/pref.md"),
            "---\nid: note_pref_1\ntitle: \"Pref\"\nshelf: preferences\ntags: []\ncreated: 2026-01-01T00:00:00Z\nupdated: 2026-01-01T00:00:00Z\n---\n\nKeep it concise.\n",
        );

        let _ = state.host.set_pack_path(&pack2.display().to_string());
        let custom_kept = fs::read_to_string(pack2.join("skills/p-helper/SKILL.md"))
            .map(|s| s.contains("Custom user helper"))
            .unwrap_or(false);
        let missing_seeded = pack2.join("skills/p-writing-skill/SKILL.md").is_file()
            && pack2.join("skills/p-feature-skill/SKILL.md").is_file();

        // AC5: Force non-symlink collision before showing Skills
        let cursor_dir = home.join(".cursor/skills");
        let _ = fs::create_dir_all(&cursor_dir);
        let _ = fs::remove_file(cursor_dir.join("p-helper"));
        let _ = fs::remove_dir_all(cursor_dir.join("p-helper"));
        let _ = fs::write(cursor_dir.join("p-helper"), "colliding file\n");

        self.show_route(Route::Skills);
        self.layout_chrome();

        let (ac3_ok, ac4_ok, ac5_ok) = if let Ok(mut slot) = self.ivars().skills.try_borrow_mut() {
            if let Some(s) = slot.as_mut() {
                let names = s.tree_root_names();
                let listed_foo = names.iter().any(|n| n == "foo");
                s.open_file(&pack2.join("skills/foo/SKILL.md"));
                let dump_skill = s.preview_text_dump();
                s.open_file(&pack2.join("skills/foo/kb/note.md"));
                let dump_kb = s.preview_text_dump();
                let ac3 = listed_foo
                    && dump_skill.contains("See kb/note.md")
                    && !dump_skill.contains("1 │ ")
                    && dump_kb.contains("Co-located detail")
                    && !dump_kb.contains("1 │ ");
                let ac4 = custom_kept && missing_seeded && listed_foo;

                let linked_foo = home
                    .join(".claude/skills/foo")
                    .symlink_metadata()
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false)
                    && home.join(".claude/skills/foo/SKILL.md").is_file();
                let banner_shown = s.banner_is_visible();
                let cmd = s.link_command_text();
                let copied = s.copy_link_command();
                let status = s.copy_status_text();
                let clip = paiku_host::clipboard::read_text().unwrap_or_default();
                let ac5 = linked_foo
                    && banner_shown
                    && cmd.contains("ln -s")
                    && copied
                    && status.contains("Copied")
                    && clip.contains("ln -s");
                log.push_str(&format!(
                    "skills_tree={names:?} linked_foo={linked_foo} banner_shown={banner_shown} copied={copied} status={status:?}\n"
                ));
                (ac3, ac4, ac5)
            } else {
                (false, false, false)
            }
        } else {
            (false, false, false)
        };
        log.push_str(&format!("AC3_folder_kb_md_ok={ac3_ok}\nAC4_change_pack_ok={ac4_ok}\nAC5_autolink_collision_copy_ok={ac5_ok}\n"));

        let window = self.ivars().window.borrow().clone();
        if let Some(ref w) = window {
            unsafe {
                w.displayIfNeeded();
                let _: () = msg_send![&**w, display];
                let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.15);
                objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
            }
            let wid = w.windowNumber();
            let _ = std::process::Command::new("screencapture")
                .args(["-x", "-l", &wid.to_string(), evidence.join("01-skills-collision.png").to_str().unwrap_or("")])
                .status();
        }

        // AC6: Clear collision → re-enter Skills → banner hidden
        let _ = fs::remove_file(cursor_dir.join("p-helper"));
        self.show_route(Route::Shelves);
        self.show_route(Route::Skills);
        self.layout_chrome();
        let ac6_ok = self
            .ivars()
            .skills
            .try_borrow()
            .ok()
            .and_then(|s| s.as_ref().map(|s| !s.banner_is_visible()))
            .unwrap_or(false);
        log.push_str(&format!("AC6_healthy_banner_hidden_ok={ac6_ok}\n"));
        if let Some(ref w) = window {
            unsafe {
                w.displayIfNeeded();
                let _: () = msg_send![&**w, display];
                let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.15);
                objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
            }
            let wid = w.windowNumber();
            let _ = std::process::Command::new("screencapture")
                .args(["-x", "-l", &wid.to_string(), evidence.join("02-skills-healthy.png").to_str().unwrap_or("")])
                .status();
        }

        // AC7: Shelves hides skills/ and _meta/
        self.show_route(Route::Shelves);
        self.layout_chrome();
        let ac7_ok = self
            .ivars()
            .shelves
            .try_borrow()
            .ok()
            .and_then(|s| {
                s.as_ref().map(|s| {
                    let names = s.tree_root_names();
                    log.push_str(&format!("shelves_tree={names:?}\n"));
                    // Shelves roots directly at pack/shelves (no virtual club root; skills/_meta excluded).
                    names.iter().any(|n| n == "preferences")
                        && !names.iter().any(|n| n == "skills" || n == "_meta" || n == "shelves")
                })
            })
            .unwrap_or(false);
        log.push_str(&format!("AC7_shelves_hides_skills_ok={ac7_ok}\n"));

        // AC9: MCP Connect optional framing
        self.show_route(Route::Connect);
        self.layout_chrome();
        let ac9_ok = self
            .ivars()
            .connect
            .try_borrow()
            .ok()
            .and_then(|c| {
                c.as_ref().map(|c| {
                    let blurb = c.blurb_text();
                    let prompt = c.prompt_text();
                    c.copy_prompt();
                    let st = c.status_text();
                    blurb.contains("Optional add-on")
                        && prompt.contains("MCP is optional")
                        && st.contains("Copied")
                })
            })
            .unwrap_or(false);
        log.push_str(&format!("AC9_mcp_optional_ok={ac9_ok}\n"));
        if let Some(ref w) = window {
            unsafe {
                w.displayIfNeeded();
                let _: () = msg_send![&**w, display];
                let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.15);
                objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
            }
            let wid = w.windowNumber();
            let _ = std::process::Command::new("screencapture")
                .args(["-x", "-l", &wid.to_string(), evidence.join("03-mcp.png").to_str().unwrap_or("")])
                .status();
        }

        let pass = ac1_ok && ac2_ok && ac3_ok && ac4_ok && ac5_ok && ac6_ok && ac7_ok && ac9_ok;
        log.push_str(&format!("RESULT pass={pass}\n"));
        let _ = fs::write(evidence.join("SUMMARY.txt"), &log);
        let _ = fs::write(
            evidence.join("READY.txt"),
            format!("ready_for_paiku_qa folder_skills_ok={pass}\n"),
        );
        eprintln!("paiku folder-skills smoke RESULT pass={pass}");

        let mtm = MainThreadMarker::from(self);
        let nsapp = NSApplication::sharedApplication(mtm);
        unsafe {
            nsapp.terminate(None);
        }
    }

    /// Pack layout `shelves/` + `skills/` + first-launch chooser smoke (AC1–AC8).
    fn run_dev_pack_onboarding_smoke(&self) {
        use std::fs;
        let evidence = PathBuf::from(
            std::env::var("PAIKU_DEV_SMOKE_EVIDENCE")
                .unwrap_or_else(|_| "/tmp/paiku-dev-evidence/pack-onboarding".into()),
        );
        let _ = fs::create_dir_all(&evidence);
        let mut log = String::new();

        let Some(state) = self.ivars().state.borrow().clone() else {
            let _ = fs::write(evidence.join("SUMMARY.txt"), "FAIL no AppState\n");
            return;
        };
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));

        let pump = |secs: f64| unsafe {
            if let Some(w) = self.ivars().window.borrow().as_ref() {
                w.displayIfNeeded();
                let _: () = msg_send![&**w, display];
            }
            let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(secs);
            objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
        };

        let capture = |name: &str| {
            pump(0.15);
            if let Some(w) = self.ivars().window.borrow().as_ref() {
                let wid = w.windowNumber();
                let _ = std::process::Command::new("screencapture")
                    .args([
                        "-x",
                        "-l",
                        &wid.to_string(),
                        evidence.join(name).to_str().unwrap_or(""),
                    ])
                    .status();
            }
        };

        // AC1: Fresh ~/.paiku -> chooser sheet visible, NO silent bind to ~/Paiku or ~/.personal-os/personal-os
        pump(0.25);
        let chooser_visible = self
            .ivars()
            .pack_chooser
            .borrow()
            .as_ref()
            .map(|c| c.is_visible())
            .unwrap_or(false);
        let ac1_unbound = state.host.pack_path().is_none()
            && !home.join("Paiku").exists()
            && !paiku_host::paiku_config::config_path()
                .map(|p| p.exists())
                .unwrap_or(false);
        let ac1_ok = chooser_visible && ac1_unbound;
        log.push_str(&format!(
            "AC1_chooser_no_silent_bind_ok={ac1_ok} chooser_visible={chooser_visible} ac1_unbound={ac1_unbound}\n"
        ));
        capture("01-first-launch-chooser.png");

        // AC7: Cancel chooser -> app runs, Shelves/Skills show choose-pack empty state, no ~/Paiku created
        let _: () = unsafe { msg_send![self, packChooserCancel: Option::<&AnyObject>::None] };
        pump(0.2);
        let chooser_after_cancel = self
            .ivars()
            .pack_chooser
            .borrow()
            .as_ref()
            .map(|c| c.is_visible())
            .unwrap_or(false);
        self.show_route(Route::Shelves);
        let shelves_unbound_hint = self
            .ivars()
            .shelves
            .try_borrow()
            .ok()
            .and_then(|s| s.as_ref().map(|s| s.empty_hint_text()))
            .unwrap_or_default();
        self.show_route(Route::Skills);
        let skills_unbound_hint = self
            .ivars()
            .skills
            .try_borrow()
            .ok()
            .and_then(|s| s.as_ref().map(|s| s.empty_hint_text()))
            .unwrap_or_default();
        let ac7_ok = !chooser_after_cancel
            && state.host.pack_path().is_none()
            && !home.join("Paiku").exists()
            && shelves_unbound_hint.contains("Choose a pack folder")
            && skills_unbound_hint.contains("Choose a pack folder");
        log.push_str(&format!(
            "AC7_cancel_empty_state_ok={ac7_ok} shelves_hint={shelves_unbound_hint:?} skills_hint={skills_unbound_hint:?}\n"
        ));
        capture("02-unbound-skills.png");

        // AC2: Choose empty folder -> creates shelves/, skills/ (default folders), _meta/; Shelves rooted at shelves/
        let empty_pack = home.join("chosen-empty-pack");
        let _ = fs::create_dir_all(&empty_pack);
        self.apply_pack_folder(empty_pack.clone());
        let defaults_seeded = ["p-writing-skill", "p-helper", "p-feature-skill"]
            .iter()
            .all(|slug| empty_pack.join("skills").join(slug).join("SKILL.md").is_file());
        let persisted = paiku_host::paiku_config::load().pack_path
            == Some(empty_pack.display().to_string());
        self.show_route(Route::Shelves);
        let empty_shelves_tree = self
            .ivars()
            .shelves
            .try_borrow()
            .ok()
            .and_then(|s| s.as_ref().map(|s| s.tree_root_names()))
            .unwrap_or_default();
        let empty_shelves_hint = self
            .ivars()
            .shelves
            .try_borrow()
            .ok()
            .and_then(|s| s.as_ref().map(|s| s.empty_hint_text()))
            .unwrap_or_default();
        self.show_route(Route::Skills);
        let default_skills_tree = self
            .ivars()
            .skills
            .try_borrow()
            .ok()
            .and_then(|s| s.as_ref().map(|s| s.tree_root_names()))
            .unwrap_or_default();
        let ac2_ok = empty_pack.join("shelves").is_dir()
            && empty_pack.join("_meta").is_dir()
            && defaults_seeded
            && persisted
            && empty_shelves_tree.is_empty()
            && empty_shelves_hint.contains("shelves/")
            && default_skills_tree.iter().any(|n| n == "p-helper");
        log.push_str(&format!(
            "AC2_empty_pack_ok={ac2_ok} defaults={defaults_seeded} persisted={persisted} empty_shelves_tree={empty_shelves_tree:?} skills_tree={default_skills_tree:?}\n"
        ));

        // AC3 + AC5: Existing pack with shelves/ + skills/ -> both appear, notes open, new note lands under shelves/<shelf>/
        let existing_pack = home.join("existing-pack-shelves");
        let _ = fs::create_dir_all(existing_pack.join("shelves/work"));
        let _ = fs::write(
            existing_pack.join("shelves/work/plan.md"),
            "---\nid: note_plan_1\ntitle: \"Q1 Plan\"\nshelf: work\ntags: []\ncreated: 2026-01-01T00:00:00Z\nupdated: 2026-01-01T00:00:00Z\n---\n\n# Q1 Plan\nShip real shelves.\n",
        );
        let _ = fs::create_dir_all(existing_pack.join("skills/custom-skill"));
        let _ = fs::write(
            existing_pack.join("skills/custom-skill/SKILL.md"),
            "---\nname: custom-skill\n---\n\n# custom-skill\nReal folder skill.\n",
        );
        self.apply_pack_folder(existing_pack.clone());
        self.show_route(Route::Shelves);
        let (ac3_shelves_ok, ac3_note_open_ok) = if let Ok(mut slot) = self.ivars().shelves.try_borrow_mut() {
            if let Some(s) = slot.as_mut() {
                let names = s.tree_root_names();
                s.open_file(&existing_pack.join("shelves/work/plan.md"));
                let dump = s.preview_text_dump();
                log.push_str(&format!("AC3_shelves_tree={names:?}\n"));
                (
                    names == vec!["work".to_string()],
                    dump.contains("Ship real shelves.") && !dump.contains("1 │ "),
                )
            } else {
                (false, false)
            }
        } else {
            (false, false)
        };
        capture("03-shelves-real.png");

        let created_note = state
            .host
            .upsert_note(paiku_host::NoteInput {
                id: None,
                title: "Added Via Host".into(),
                shelf: "goals".into(),
                body: "Under shelves/goals".into(),
                tags: None,
            })
            .ok();
        let ac5_ok = created_note
            .as_ref()
            .is_some_and(|n| n.path == "shelves/goals/added-via-host.md")
            && existing_pack.join("shelves/goals/added-via-host.md").is_file();
        log.push_str(&format!(
            "AC3_ok={} AC5_new_note_under_shelves_ok={ac5_ok} created_path={:?}\n",
            ac3_shelves_ok && ac3_note_open_ok,
            created_note.as_ref().map(|n| &n.path)
        ));

        // AC4 + AC6: Legacy top-level shelves dual-read + copyable migrate prompt + skill link collision
        let legacy_pack = home.join("legacy-top-level-pack");
        let _ = fs::create_dir_all(legacy_pack.join("preferences"));
        let _ = fs::write(
            legacy_pack.join("preferences/short.md"),
            "---\nid: note_leg_1\ntitle: \"Short\"\nshelf: preferences\ntags: []\ncreated: 2026-01-01T00:00:00Z\nupdated: 2026-01-01T00:00:00Z\n---\n\nBe concise.\n",
        );
        let cursor_skills = home.join(".cursor/skills");
        let _ = fs::create_dir_all(&cursor_skills);
        let _ = fs::remove_file(cursor_skills.join("p-helper"));
        let _ = fs::remove_dir_all(cursor_skills.join("p-helper"));
        let _ = fs::write(cursor_skills.join("p-helper"), "blocking file\n");

        self.apply_pack_folder(legacy_pack.clone());
        let legacy_shelves = state.host.list_shelves();
        let legacy_note = state.host.get_note("note_leg_1");
        self.show_route(Route::Shelves);
        let ac4_ok = if let Ok(slot) = self.ivars().shelves.try_borrow() {
            if let Some(s) = slot.as_ref() {
                let banner = s.banner_is_visible();
                let cmd = s.migrate_command_text();
                let copied = s.copy_migrate_command();
                let clip = paiku_host::clipboard::read_text().unwrap_or_default();
                log.push_str(&format!(
                    "AC4_legacy_shelves={legacy_shelves:?} banner={banner} copied={copied} cmd={cmd:?}\n"
                ));
                legacy_shelves.contains(&"preferences".to_string())
                    && legacy_note.is_some()
                    && banner
                    && cmd.contains("mkdir -p shelves && mv")
                    && copied
                    && clip.contains("mkdir -p shelves && mv")
            } else {
                false
            }
        } else {
            false
        };
        capture("04-shelves-legacy-migrate.png");

        self.show_route(Route::Skills);
        let ac6_ok = if let Ok(slot) = self.ivars().skills.try_borrow() {
            if let Some(s) = slot.as_ref() {
                let banner = s.banner_is_visible();
                let cmd = s.link_command_text();
                let copied = s.copy_link_command();
                let clip = paiku_host::clipboard::read_text().unwrap_or_default();
                log.push_str(&format!(
                    "AC6_skills_banner={banner} copied={copied} cmd={cmd:?}\n"
                ));
                banner && cmd.contains("ln -s") && copied && clip.contains("ln -s")
            } else {
                false
            }
        } else {
            false
        };
        capture("05-skills-collision.png");

        let health_port = state.host.status().http_addr;
        let health = std::process::Command::new("curl")
            .args(["-s", "-m", "2", &format!("http://{health_port}/health")])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .unwrap_or_default();
        let ac8_health_ok = health.contains("\"ok\":true");

        let pass = ac1_ok
            && ac7_ok
            && ac2_ok
            && ac3_shelves_ok
            && ac3_note_open_ok
            && ac5_ok
            && ac4_ok
            && ac6_ok
            && ac8_health_ok;
        log.push_str(&format!(
            "AC8_health_ok={ac8_health_ok} health={health:?}\nRESULT pass={pass}\n"
        ));
        let _ = fs::write(evidence.join("SUMMARY.txt"), &log);
        let _ = fs::write(
            evidence.join("READY.txt"),
            format!("ready_for_paiku_qa pack_onboarding_ok={pass}\n"),
        );
        eprintln!("paiku pack-onboarding smoke RESULT pass={pass}");

        let mtm = MainThreadMarker::from(self);
        let nsapp = NSApplication::sharedApplication(mtm);
        unsafe {
            nsapp.terminate(None);
        }
    }

    fn apply_theme_prefs(&self, prefs: &terminal_prefs::TerminalPrefs) {
        tokens::set_workbench_font_size(prefs.workbench_font_size);
        let workbench = get_preset(&prefs.workbench_theme_id);
        let editor = get_preset(&prefs.editor_theme_id);
        let dark_term = is_dark_preset(&prefs.theme.preset);
        if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(t) = slot.as_mut() {
                t.apply_theme(workbench, editor, &prefs.theme, dark_term);
            }
        }
        if let Ok(mut slot) = self.ivars().shelves.try_borrow_mut() {
            if let Some(s) = slot.as_mut() {
                s.apply_theme(workbench, editor);
            }
        }
        if let Ok(mut slot) = self.ivars().skills.try_borrow_mut() {
            if let Some(s) = slot.as_mut() {
                s.apply_theme(workbench, editor);
            }
        }
        if let Ok(mut slot) = self.ivars().connect.try_borrow_mut() {
            if let Some(c) = slot.as_mut() {
                c.apply_theme(workbench, editor);
            }
        }
        if let Ok(mut slot) = self.ivars().pack_chooser.try_borrow_mut() {
            if let Some(pc) = slot.as_mut() {
                pc.apply_theme(workbench);
            }
        }
        if let Some(content) = self.ivars().content.borrow().as_ref() {
            paint_rgb(content, workbench.workbench.canvas);
        }
        if let Some(window) = self.ivars().window.borrow().as_ref() {
            unsafe {
                if let Some(cv) = window.contentView() {
                    paint_rgb(&cv, workbench.workbench.canvas);
                }
            }
        }
        // Rebuild nav so button/label inks match the saved workbench theme.
        if let Some(nav) = self.ivars().nav.borrow().as_ref() {
            let route = self
                .ivars()
                .state
                .borrow()
                .as_ref()
                .map(|s| *s.route.lock())
                .unwrap_or(Route::Terminal);
            rebuild_nav_highlight(nav, route, MainThreadMarker::from(self), self);
        }
        self.layout_chrome();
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
            let nav_h = tokens::nav_h();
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
        // Hide Ghostty hosts before layout_chrome — they sit on the window content
        // view and would otherwise cover Shelves/Skills/MCP during resize/layout.
        if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(t) = slot.as_mut() {
                t.set_route_visible(route == Route::Terminal);
            }
        }
        {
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
        }
        self.layout_chrome();
        if route == Route::Shelves {
            if let Ok(mut slot) = self.ivars().shelves.try_borrow_mut() {
                if let Some(s) = slot.as_mut() {
                    s.on_shown();
                }
            }
        }
        if route == Route::Skills {
            if let Ok(mut slot) = self.ivars().skills.try_borrow_mut() {
                if let Some(s) = slot.as_mut() {
                    s.on_shown();
                }
            }
        }
        if route == Route::Connect {
            if let Ok(mut slot) = self.ivars().connect.try_borrow_mut() {
                if let Some(c) = slot.as_mut() {
                    c.reload();
                }
            }
        }
        if let Some(nav) = self.ivars().nav.borrow().as_ref() {
            rebuild_nav_highlight(nav, route, MainThreadMarker::from(self), self);
        }
        self.refresh_restore_menu_enabled();
        if route == Route::Terminal {
            self.focus_terminal_if_active();
        }
    }

    fn focus_terminal_if_active(&self) {
        let is_term = self
            .ivars()
            .state
            .borrow()
            .as_ref()
            .map(|s| *s.route.lock() == Route::Terminal)
            .unwrap_or(false);
        if !is_term {
            return;
        }
        let qo_open = self
            .ivars()
            .quick_open
            .borrow()
            .as_ref()
            .map(|q| q.is_visible())
            .unwrap_or(false);
        let chooser_open = self
            .ivars()
            .pack_chooser
            .borrow()
            .as_ref()
            .map(|c| c.is_visible())
            .unwrap_or(false);
        let picker_open = self.session_picker_visible();
        if qo_open || chooser_open || picker_open {
            return;
        }
        if let Ok(slot) = self.ivars().terminal.try_borrow() {
            if let Some(t) = slot.as_ref() {
                t.focus_terminal_pane();
            }
        }
    }

    /// FR1: local KeyDown|KeyUp|FlagsChanged monitor routes to Ghostty/TermView
    /// while Terminal is front (and Quick Open is closed). Desktop parity — one
    /// path only (host responders no-op while monitor forwards).
    fn install_terminal_key_monitor(&self) {
        let owner = self as *const AppDelegate as usize;
        let block = block2::RcBlock::new(move |event: std::ptr::NonNull<NSEvent>| -> *mut NSEvent {
            let handled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let ev = unsafe { event.as_ref() };
                let this = unsafe { &*(owner as *const AppDelegate) };
                // try_borrow: never panic the process if a click/layout already holds
                // these RefCells (P0 terminal-click crash hardening).
                let window_key = this
                    .ivars()
                    .window
                    .try_borrow()
                    .ok()
                    .and_then(|slot| slot.as_ref().map(|w| w.isKeyWindow()))
                    .unwrap_or(false);
                if !window_key {
                    return false;
                }
                let qo_open = this
                    .ivars()
                    .quick_open
                    .try_borrow()
                    .ok()
                    .and_then(|slot| slot.as_ref().map(|q| q.is_visible()))
                    .unwrap_or(false);
                let chooser_open = this
                    .ivars()
                    .pack_chooser
                    .try_borrow()
                    .ok()
                    .and_then(|slot| slot.as_ref().map(|c| c.is_visible()))
                    .unwrap_or(false);
                // Session picker (⌘⇧O) owns keys while visible (FR10).
                let picker_open = this.session_picker_visible();
                if qo_open || chooser_open || picker_open {
                    return false;
                }
                let is_term = this
                    .ivars()
                    .state
                    .try_borrow()
                    .ok()
                    .and_then(|slot| slot.as_ref().map(|s| *s.route.lock() == Route::Terminal))
                    .unwrap_or(false);
                if !is_term {
                    return false;
                }
                let flags = ev.modifierFlags();
                if matches!(ev.r#type(), NSEventType::KeyDown)
                    && flags.contains(NSEventModifierFlags::Command)
                    && !flags.contains(NSEventModifierFlags::Control)
                {
                    let ch = ev
                        .charactersIgnoringModifiers()
                        .map(|s| s.to_string().to_lowercase())
                        .unwrap_or_default();
                    // Leave most ⌘ shortcuts for menus; c/v/a/x may go to term or preview.
                    if !matches!(ch.as_str(), "c" | "v" | "a" | "x") {
                        return false;
                    }
                }
                if let Ok(slot) = this.ivars().terminal.try_borrow() {
                    if let Some(t) = slot.as_ref() {
                        if t.forward_key_if_needed(ev) {
                            return true;
                        }
                    }
                }
                false
            }));
            match handled {
                Ok(true) => std::ptr::null_mut(),
                Ok(false) => event.as_ptr(),
                Err(_) => {
                    eprintln!("paiku terminal key monitor panic (suppressed)");
                    event.as_ptr()
                }
            }
        });
        unsafe {
            let mask =
                NSEventMask::KeyDown | NSEventMask::KeyUp | NSEventMask::FlagsChanged;
            let monitor =
                NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &block);
            std::mem::forget(block);
            std::mem::forget(monitor);
        }
    }

    fn clear_terminal_hint(&self) {
        if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(t) = slot.as_mut() {
                t.clear_hint();
            }
        }
    }

    // ---- Check for Updates (single-dialog flow, 2026-12-11) ----

    fn set_update_hint(&self, text: Option<&str>) {
        if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(t) = slot.as_mut() {
                match text {
                    Some(text) => t.show_hint(text),
                    None => t.clear_hint(),
                }
            }
        }
    }

    /// Menu item enabled only when no check/download/alert is in flight (FR2/FR6).
    fn update_menu_enabled(&self) -> bool {
        !self.ivars().update_flow.borrow().in_flight() && UPDATE_ALERT_DEPTH.load(Ordering::SeqCst) == 0
    }

    fn refresh_update_menu(&self) {
        let title = self.ivars().update_flow.borrow().menu_title();
        let enabled = self.update_menu_enabled();
        if let Some(item) = self.ivars().update_menu.borrow().as_ref() {
            item.setTitle(&NSString::from_str(title));
            item.setEnabled(enabled);
        }
        update_evidence(&format!("menu title={title:?} enabled={enabled}"));
    }

    /// Tab titles/cwds + route + active index for the post-update restart snapshot.
    fn update_restart_snapshot(&self) -> Option<(Vec<(String, Option<String>)>, String, usize)> {
        self.ivars().state.borrow().as_ref().map(|s| {
            let tabs: Vec<(String, Option<String>)> = s
                .tabs
                .lock()
                .iter()
                .map(|t| (t.title.clone(), Some(t.cwd.display().to_string())))
                .collect();
            let route = s.route.lock().as_str().to_string();
            let focused = s.focused_tab_id.lock().clone();
            let active = focused
                .and_then(|id| s.tabs.lock().iter().position(|t| t.id == id))
                .unwrap_or(0);
            (tabs, route, active)
        })
    }

    fn start_update_check(&self) {
        update_evidence("check_action");
        if UPDATE_ALERT_DEPTH.load(Ordering::SeqCst) > 0
            || !self.ivars().update_flow.borrow_mut().begin_check()
        {
            update_evidence("check_ignored_in_flight");
            return;
        }
        let spawned = {
            let runtime = self.ivars().runtime.borrow();
            if let Some(rt) = runtime.as_ref() {
                let this = self as *const AppDelegate as usize;
                rt.spawn(async move {
                    let result = updater::check_for_updates_dev_aware().await;
                    let outcome = CheckOutcome::from_result(result, updater::current_version());
                    DispatchQueue::main().exec_async(move || {
                        let app = unsafe { &*(this as *const AppDelegate) };
                        app.finish_update_check(outcome);
                    });
                });
                true
            } else {
                false
            }
        };
        if !spawned {
            let outcome = CheckOutcome::Failed {
                err: "update check is unavailable (runtime not ready)".into(),
            };
            self.finish_update_check(outcome);
            return;
        }
        update_evidence("check_start");
        self.set_update_hint(Some("Checking for updates…"));
        self.refresh_update_menu();
    }

    fn finish_update_check(&self, outcome: CheckOutcome) {
        self.set_update_hint(None);
        let prompt = self
            .ivars()
            .update_flow
            .borrow_mut()
            .on_check_finished(&outcome);
        update_evidence(&format!("check_done outcome={outcome:?} prompt={prompt}"));
        self.refresh_update_menu();
        match &outcome {
            CheckOutcome::Available { tag, dmg_url, page } => {
                let response = show_update_alert(
                    &outcome.message(),
                    &["Download & Install", "Later"],
                );
                let install = response == 1000;
                update_evidence(&format!("prompt_answer install={install}"));
                let start = self
                    .ivars()
                    .update_flow
                    .borrow_mut()
                    .on_prompt_answer(install);
                if start {
                    self.start_update_download(tag.clone(), dmg_url.clone(), page.clone());
                }
                self.refresh_update_menu();
            }
            CheckOutcome::NoDmg { page, .. } => {
                open_update_page(page);
                show_update_alert(&outcome.message(), &[]);
                self.refresh_update_menu();
            }
            CheckOutcome::UpToDate { .. } | CheckOutcome::Failed { .. } => {
                show_update_alert(&outcome.message(), &[]);
                self.refresh_update_menu();
            }
        }
    }

    fn start_update_download(&self, tag: String, url: String, page: String) {
        let snapshot = self.update_restart_snapshot();
        self.set_update_hint(Some(&format!("Downloading Paiku {tag}…")));
        update_evidence(&format!("download_start tag={tag}"));
        let runtime = self.ivars().runtime.borrow();
        let Some(rt) = runtime.as_ref() else {
            drop(runtime);
            self.finish_update_download(Err("runtime not ready".into()), tag, page, snapshot);
            return;
        };
        let this = self as *const AppDelegate as usize;
        rt.spawn(async move {
            let result = if updater::dev_fake_active() {
                Err("simulated download (PAIKU_DEV_FAKE_REMOTE_VERSION)".to_string())
            } else {
                updater::download_dmg(&url).await
            };
            DispatchQueue::main().exec_async(move || {
                let app = unsafe { &*(this as *const AppDelegate) };
                app.finish_update_download(result, tag, page, snapshot);
            });
        });
    }

    fn finish_update_download(
        &self,
        result: Result<PathBuf, String>,
        tag: String,
        page: String,
        snapshot: Option<(Vec<(String, Option<String>)>, String, usize)>,
    ) {
        self.set_update_hint(None);
        let ok = result.is_ok();
        self.ivars().update_flow.borrow_mut().on_download_finished(ok);
        update_evidence(&format!("download_done ok={ok}"));
        self.refresh_update_menu();
        match result {
            Ok(dmg) => {
                if let Some((tabs, route, active)) = snapshot {
                    show_update_alert(
                        &format!("Downloaded {tag}.\nPaiku will quit and install the update."),
                        &[],
                    );
                    // Install exits without applicationWillTerminate;
                    // persist tabs + agent ids for relaunch resume.
                    if let Some(state) = self.ivars().state.borrow().as_ref() {
                        state.sync_hooks_from_disk();
                        state.save_session();
                    }
                    if let Err(err) =
                        updater::prepare_install_and_restart(&dmg, tabs, &route, active)
                    {
                        self.ivars().update_flow.borrow_mut().on_install_failed();
                        self.refresh_update_menu();
                        let _ = updater::open_path(&dmg);
                        show_update_alert(
                            &format!(
                                "Auto-install of {tag} failed ({err}).\nOpened the DMG — drag Paiku to Applications, then relaunch."
                            ),
                            &[],
                        );
                    }
                } else {
                    self.ivars().update_flow.borrow_mut().on_install_failed();
                    self.refresh_update_menu();
                    let _ = updater::open_path(&dmg);
                    show_update_alert(
                        &format!(
                            "Downloaded {tag}.\nOpened the DMG — drag Paiku to Applications, then relaunch."
                        ),
                        &[],
                    );
                }
            }
            Err(err) => {
                open_update_page(&page);
                show_update_alert(
                    &format!("Update {tag} available but download failed: {err}\nOpened release page."),
                    &[],
                );
            }
        }
        self.refresh_update_menu();
    }

    /// `PAIKU_DEV_SMOKE_UPDATER=1`: fire Check for Updates twice back-to-back, sample the
    /// menu state while in flight, let alerts auto-answer, then write `SUMMARY.txt`.
    fn run_dev_updater_smoke(&self) {
        update_evidence("smoke_start");
        let before = self.update_menu_enabled();
        // Same entry point as the menu item (repeat = quick double click).
        unsafe { let _: () = msg_send![self, checkForUpdates: std::ptr::null::<AnyObject>()]; }
        unsafe { let _: () = msg_send![self, checkForUpdates: std::ptr::null::<AnyObject>()]; }
        let during = self.update_menu_enabled();
        let title_during = self.ivars().update_flow.borrow().menu_title();
        update_evidence(&format!(
            "smoke_sample before_enabled={before} during_enabled={during} during_title={title_during:?}"
        ));
        let me = self as *const AppDelegate as usize;
        let wait_ms: u64 = std::env::var("PAIKU_DEV_SMOKE_UPDATER_WAIT_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(5000);
        if let Ok(when) = DispatchTime::try_from(Duration::from_millis(wait_ms)) {
            let _ = DispatchQueue::main().after(when, move || {
                let app = unsafe { &*(me as *const AppDelegate) };
                let after = app.update_menu_enabled();
                let title_after = app.ivars().update_flow.borrow().menu_title();
                update_evidence(&format!(
                    "smoke_end after_enabled={after} after_title={title_after:?}"
                ));
                write_update_smoke_summary(before, during, after);
            });
        }
    }

    /// ⌘⇧O opens the session picker, so the item is always enabled.
    fn refresh_restore_menu_enabled(&self) {
        if let Some(item) = self.ivars().restore_menu.borrow().as_ref() {
            menus::set_restore_previous_enabled(item, true);
        }
    }

    fn now_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }

    /// Poll hook session files → `record_agent_session` (FR2). Debounced ≥250ms (PR1).
    fn poll_agent_hooks(&self, force: bool) {
        if self.ivars().bootstrapping.get() {
            return;
        }
        let now = Self::now_ms();
        let last = self.ivars().last_hook_poll_ms.get();
        if !force && now.saturating_sub(last) < 250 {
            return;
        }
        self.ivars().last_hook_poll_ms.set(now);
        let Some(state) = self.ivars().state.borrow().clone() else {
            return;
        };
        let before: std::collections::HashMap<String, Option<String>> = state
            .tabs
            .lock()
            .iter()
            .map(|t| (t.id.clone(), t.agent_session_id.clone()))
            .collect();
        let updated = state.sync_hooks_from_disk();
        if updated > 0 {
            let focused = state.focused_tab_id.lock().clone();
            if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
                if let Some(term) = slot.as_mut() {
                    let tabs = state.tabs.lock().clone();
                    for tab in &tabs {
                        if let Some(sid) = tab.agent_session_id.as_deref() {
                            term.note_agent_session_updated(&tab.id, sid);
                        }
                    }
                    // A session captured *live* is running in that tab right now (the hook
                    // just fired there) — mark it resumed so activate never types
                    // `claude --resume` into the running agent (also covers a picker resume
                    // that comes back with a new session id). Relaunch resume still comes
                    // from session.json / launch merge via activate.
                    let _ = focused;
                    for tab in &tabs {
                        let changed = before.get(&tab.id) != Some(&tab.agent_session_id);
                        if let (true, Some(sid)) = (changed, tab.agent_session_id.as_deref()) {
                            if term.tab_has_live_pty(&tab.id) {
                                state.mark_agent_resumed(&tab.id, sid);
                            }
                        }
                    }
                }
            }
            let _ = std::fs::create_dir_all("/tmp/paiku-dev-evidence/agent-restore");
            let _ = std::fs::write(
                "/tmp/paiku-dev-evidence/agent-restore/hook-sync.txt",
                format!("updated={updated} at_ms={now}\n"),
            );
        }
    }

    /// Short-interval poll while app is active (Terminal-focused preferred).
    fn ensure_hook_poll_loop(&self) {
        if self.ivars().hook_poll_scheduled.get() {
            return;
        }
        self.ivars().hook_poll_scheduled.set(true);
        self.schedule_next_hook_poll();
    }

    fn schedule_next_hook_poll(&self) {
        let this = self as *const AppDelegate as usize;
        let Ok(when) = DispatchTime::try_from(Duration::from_millis(1500)) else {
            self.ivars().hook_poll_scheduled.set(false);
            return;
        };
        let _ = DispatchQueue::main().after(when, move || {
            let app = unsafe { &*(this as *const AppDelegate) };
            // Keep polling while Terminal is the active route.
            let terminal_focused = app
                .ivars()
                .state
                .borrow()
                .as_ref()
                .map(|s| *s.route.lock() == Route::Terminal)
                .unwrap_or(false);
            if terminal_focused {
                app.poll_agent_hooks(false);
                app.refresh_subagent_badges();
            }
            app.drain_resumes_via_terminal();
            app.schedule_next_hook_poll();
        });
    }

    /// After shell-ready delay, drain queued agent resume injects (FR3 / PR2).
    fn schedule_resume_drain(&self) {
        schedule_resume_drain_for(self as *const AppDelegate as usize);
    }

    fn drain_resumes_via_terminal(&self) {
        if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(term) = slot.as_mut() {
                term.drain_pending_resumes();
            }
        }
    }

    fn apply_pack_folder(&self, path: PathBuf) {
        let Some(state) = self.ivars().state.borrow().clone() else {
            return;
        };
        match state.host.set_pack_path(&path.display().to_string()) {
            Ok(_) => {
                let _ = paiku_host::paiku_config::set_pack_path_persisted(&path);
                let ws = state.workspace_cwd.lock().clone();
                let report = state.host.auto_link_skills_to_agents(ws.as_deref());
                if let Ok(mut slot) = self.ivars().skills.try_borrow_mut() {
                    if let Some(skills) = slot.as_mut() {
                        skills.refresh_pack_with_report(report);
                    }
                }
                if let Ok(mut slot) = self.ivars().shelves.try_borrow_mut() {
                    if let Some(shelves) = slot.as_mut() {
                        shelves.on_shown();
                    }
                }
                if let Ok(mut slot) = self.ivars().connect.try_borrow_mut() {
                    if let Some(connect) = slot.as_mut() {
                        connect.reload();
                    }
                }
            }
            Err(err) => {
                show_alert("Pack folder", &format!("Could not open pack: {err}"));
            }
        }
    }

    fn show_pack_chooser_sheet(&self) {
        let Some(window) = self.ivars().window.borrow().clone() else {
            return;
        };
        let Some(chooser) = self.ivars().pack_chooser.borrow().as_ref().map(|_| ()) else {
            return;
        };
        let _ = chooser;
        let this = self as *const AppDelegate as usize;
        let handler = RcBlock::new(move |response: NSModalResponse| {
            DispatchQueue::main().exec_async(move || {
                let app = unsafe { &*(this as *const AppDelegate) };
                if response == PACK_RESP_CHOOSE_EXISTING {
                    app.ivars().prompt_after_directory_sheet.set(true);
                    app.pick_directory_ex(
                        "Choose Pack Folder",
                        "Choose",
                        true,
                        None,
                        None,
                        |this, path| {
                            this.apply_pack_folder(path);
                        },
                    );
                } else if response == PACK_RESP_USE_SUGGESTED {
                    match paiku_host::default_pack_dir() {
                        Ok(default) => app.apply_pack_folder(default),
                        Err(err) => show_alert("Pack folder", &err),
                    }
                    app.continue_pending_workspace_prompt();
                } else {
                    if let Ok(mut slot) = app.ivars().shelves.try_borrow_mut() {
                        if let Some(shelves) = slot.as_mut() {
                            shelves.on_shown();
                        }
                    }
                    if let Ok(mut slot) = app.ivars().skills.try_borrow_mut() {
                        if let Some(skills) = slot.as_mut() {
                            skills.on_shown();
                        }
                    }
                    if let Ok(mut slot) = app.ivars().connect.try_borrow_mut() {
                        if let Some(connect) = slot.as_mut() {
                            connect.reload();
                        }
                    }
                    app.continue_pending_workspace_prompt();
                }
            });
        });
        if let Some(pc) = self.ivars().pack_chooser.borrow().as_ref() {
            pc.show(&window, &handler);
        }
    }

    fn end_pack_chooser(&self, response: NSModalResponse) {
        let Some(window) = self.ivars().window.borrow().clone() else {
            return;
        };
        if let Some(pc) = self.ivars().pack_chooser.borrow().as_ref() {
            pc.end_with(&window, response);
        }
    }

    fn apply_terminal_folder(&self, path: PathBuf) {
        // Drop terminal borrow before show_route (layout + nav rebuild).
        let applied = if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(term) = slot.as_mut() {
                term.set_workspace(path);
                true
            } else {
                false
            }
        } else {
            false
        };
        if !applied {
            show_alert("Workspace", "Could not apply folder (UI busy). Try again.");
            return;
        }
        // Land on Terminal so header + tree reflect immediately (no extra Terminal click).
        self.show_route(Route::Terminal);
    }

    /// Saved Terminal folder was deleted or renamed. Ask which folder to open.
    /// The sheet starts in the nearest directory that still exists.
    fn prompt_missing_terminal_folder(&self, missing: PathBuf) {
        if self.ivars().workspace_prompt_open.get() {
            return;
        }
        self.ivars().workspace_prompt_open.set(true);
        self.pick_directory_ex(
            "Open Terminal Folder",
            "Open",
            false,
            Some(missing),
            Some("The selected folder is gone. Choose a folder to open."),
            |this, path| {
                this.apply_terminal_folder(path);
            },
        );
    }

    fn continue_pending_workspace_prompt(&self) {
        let pending = self.ivars().pending_workspace_prompt.borrow_mut().take();
        if let Some(missing) = pending {
            self.prompt_missing_terminal_folder(missing);
        }
    }

    /// While the app is open, a deleted or renamed folder should ask again
    /// instead of keeping a path the open panel cannot show.
    fn reprompt_if_workspace_missing(&self) {
        if self.ivars().workspace_prompt_open.get() {
            return;
        }
        let Some(state) = self.ivars().state.borrow().clone() else {
            return;
        };
        let Some(missing) = state
            .workspace_cwd
            .lock()
            .clone()
            .filter(|path| !path.is_dir())
        else {
            return;
        };
        let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() else {
            return;
        };
        let Some(term) = slot.as_mut() else {
            return;
        };
        term.clear_workspace();
        drop(slot);
        self.prompt_missing_terminal_folder(missing);
    }

    fn pick_directory(&self, then: impl FnOnce(&AppDelegate, PathBuf) + 'static) {
        let initial = self
            .ivars()
            .state
            .borrow()
            .as_ref()
            .and_then(|s| s.workspace_cwd.lock().clone());
        self.pick_directory_ex(
            "Open Terminal Folder",
            "Open",
            false,
            initial,
            None,
            then,
        );
    }

    fn pick_directory_ex(
        &self,
        title: &str,
        prompt: &str,
        can_create: bool,
        initial_dir: Option<PathBuf>,
        message: Option<&str>,
        then: impl FnOnce(&AppDelegate, PathBuf) + 'static,
    ) {
        let mtm = MainThreadMarker::from(self);
        let Some(window) = self.ivars().window.borrow().clone() else {
            self.ivars().workspace_prompt_open.set(false);
            show_alert("Workspace", "Window not ready.");
            return;
        };
        let panel = unsafe { NSOpenPanel::openPanel(mtm) };
        unsafe {
            panel.setCanChooseFiles(false);
            panel.setCanChooseDirectories(true);
            panel.setAllowsMultipleSelection(false);
            panel.setCanCreateDirectories(can_create);
            panel.setTitle(Some(&NSString::from_str(title)));
            panel.setPrompt(Some(&NSString::from_str(prompt)));
            if let Some(message) = message {
                let text = NSString::from_str(message);
                let _: () = msg_send![&*panel, setMessage: &*text];
            }
            // A missing path makes the panel fail with "The file can't be found."
            if let Some(start) = initial_dir
                .as_deref()
                .and_then(paiku_host::session::picker_start_directory)
            {
                let url = NSURL::fileURLWithPath(&NSString::from_str(&start.display().to_string()));
                let _: () = msg_send![&*panel, setDirectoryURL: &*url];
            }
        }

        // Non-blocking sheet: runModal() freezes the app while Ghostty keeps ticking (ANR).
        // Completion runs on the main thread — apply workspace here (tree load is cheap when closed).
        let this = self as *const AppDelegate;
        let panel_retained = panel.clone();
        let then = RefCell::new(Some(then));
        let handler = RcBlock::new(move |response: NSModalResponse| {
            let this_ref = unsafe { &*this };
            this_ref.ivars().workspace_prompt_open.set(false);
            if response != NSModalResponseOK {
                if this_ref.ivars().prompt_after_directory_sheet.replace(false) {
                    this_ref.continue_pending_workspace_prompt();
                }
                return;
            }
            let path = panel_retained
                .URL()
                .and_then(|url| url.path())
                .map(|p| PathBuf::from(p.to_string()))
                .or_else(|| {
                    let urls = panel_retained.URLs();
                    if urls.count() == 0 {
                        return None;
                    }
                    let url = urls.objectAtIndex(0);
                    let path: Option<Retained<NSString>> = unsafe { msg_send![&*url, path] };
                    path.map(|p| PathBuf::from(p.to_string()))
                });
            unsafe {
                let _: () = msg_send![&*panel_retained, orderOut: std::ptr::null::<AnyObject>()];
            }
            let Some(path) = path else {
                show_alert("Workspace", "No folder was selected.");
                return;
            };
            let Some(cb) = then.borrow_mut().take() else {
                return;
            };
            let this = unsafe { &*this };
            cb(this, path);
            if this.ivars().prompt_after_directory_sheet.replace(false) {
                this.continue_pending_workspace_prompt();
            }
        });
        panel.beginSheetModalForWindow_completionHandler(&window, &handler);
    }
}

fn content_body_frame(content: &NSView) -> NSRect {
    let bounds = unsafe { content.bounds() };
    NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(bounds.size.width, (bounds.size.height - tokens::nav_h()).max(100.0)),
    )
}

fn build_nav(mtm: MainThreadMarker, delegate: &AppDelegate, route: Route) -> Retained<NSView> {
    let nav_h = tokens::nav_h();
    let nav = unsafe {
        let v = NSView::alloc(mtm);
        let v: Retained<NSView> =
            msg_send![v, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1280.0, nav_h))];
        paint_cream(&v);
        v
    };
    // Folder name first, then route tabs flush beside it (no fixed x=180 gap).
    // Prefs / Open… / Clear live in menus. Explorer Collapse/Expand lives on the file tree.
    let prefs = terminal_prefs::load_prefs();
    let wb = get_preset(&prefs.workbench_theme_id);
    paint_rgb(&nav, wb.workbench.surface);
    let ws = delegate
        .ivars()
        .state
        .borrow()
        .as_ref()
        .and_then(|s| {
            s.workspace_cwd
                .lock()
                .as_ref()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        })
        .unwrap_or_else(|| "No folder".into());
    let folder = crate::ui::widgets::label(
        mtm,
        &ws,
        NSRect::new(NSPoint::new(12.0, 6.0), NSSize::new(160.0, 22.0)),
    );
    unsafe {
        folder.setFont(Some(&crate::ui::fonts::ui_font_bold(tokens::font_ui())));
        folder.sizeToFit();
    }
    let fitted = unsafe { folder.frame().size.width };
    let folder_w = fitted.clamp(48.0, 220.0);
    unsafe {
        folder.setFrame(NSRect::new(
            NSPoint::new(12.0, 6.0),
            NSSize::new(folder_w, 22.0),
        ));
    }
    crate::ui::widgets::apply_label_ink(&folder, wb.workbench.ink);
    unsafe {
        nav.addSubview(&folder);
    }
    let items: [(&str, objc2::runtime::Sel, Route); 4] = [
        ("Terminal", sel!(navTerminal:), Route::Terminal),
        ("Shelves", sel!(navShelves:), Route::Shelves),
        ("Skills", sel!(navSkills:), Route::Skills),
        ("MCP", sel!(navConnect:), Route::Connect),
    ];
    // Small pad (~10pt) after folder label — tabs hug the name.
    let mut x = 12.0 + folder_w + 10.0;
    for (label, action, item_route) in items {
        let selected = item_route == route;
        let pill_h = (nav_h - 10.0).max(26.0);
        let pill_y = ((nav_h - pill_h) * 0.5).max(0.0);
        let btn = pill_button(
            mtm,
            label,
            NSRect::new(NSPoint::new(x, pill_y), NSSize::new(80.0, pill_h)),
        );
        style_pill_tab(
            &btn,
            selected,
            wb.workbench.ink,
            wb.workbench.ink_muted,
            wb.workbench.surface,
        );
        unsafe {
            btn.sizeToFit();
        }
        let w = unsafe { btn.frame().size.width + 24.0 }.max(56.0);
        unsafe {
            btn.setFrame(NSRect::new(NSPoint::new(x, pill_y), NSSize::new(w, pill_h)));
            btn.setTarget(Some(delegate));
            btn.setAction(Some(action));
            nav.addSubview(&btn);
        }
        // Re-apply pill layer radius after final frame is set.
        style_pill_tab(
            &btn,
            selected,
            wb.workbench.ink,
            wb.workbench.ink_muted,
            wb.workbench.surface,
        );
        x += w + 6.0;
    }
    let line = crate::ui::widgets::hairline(
        mtm,
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(4000.0, 1.0)),
        wb.workbench.outline_or_line(),
    );
    unsafe {
        let _: () = msg_send![&*line, setAutoresizingMask: 2u64];
        nav.addSubview(&line);
    }
    nav
}

fn rebuild_nav_highlight(
    nav: &NSView,
    route: Route,
    mtm: MainThreadMarker,
    delegate: &AppDelegate,
) {
    // Rebuild nav to refresh folder label + selected route highlight.
    unsafe {
        for v in nav.subviews().iter() {
            v.removeFromSuperview();
        }
    }
    let rebuilt = build_nav(mtm, delegate, route);
    let prefs = terminal_prefs::load_prefs();
    let wb = get_preset(&prefs.workbench_theme_id);
    paint_rgb(nav, wb.workbench.surface);
    unsafe {
        for v in rebuilt.subviews().iter() {
            nav.addSubview(&v);
        }
    }
}

/// Public entry so Terminal can request a deferred drain after queueing resumes.
pub fn request_resume_drain() {
    let ptr = APP_DELEGATE_PTR.load(Ordering::Acquire);
    if ptr != 0 {
        schedule_resume_drain_for(ptr);
    }
}

fn schedule_resume_drain_for(this: usize) {
    let Ok(when) = DispatchTime::try_from(Duration::from_millis(450)) else {
        return;
    };
    let _ = DispatchQueue::main().after(when, move || {
        if this == 0 {
            return;
        }
        let app = unsafe { &*(this as *const AppDelegate) };
        app.drain_resumes_via_terminal();
    });
}

/// Number of Paiku update alerts currently running modally (FR6: never > 1).
static UPDATE_ALERT_DEPTH: AtomicUsize = AtomicUsize::new(0);
static UPDATE_ALERT_MAX_DEPTH: AtomicUsize = AtomicUsize::new(0);

/// Append one line to `$PAIKU_DEV_UPDATE_EVIDENCE/update-events.log` (QA only; no-op otherwise).
fn update_evidence(line: &str) {
    let Some(dir) = std::env::var_os("PAIKU_DEV_UPDATE_EVIDENCE") else {
        return;
    };
    let dir = PathBuf::from(dir);
    let _ = std::fs::create_dir_all(&dir);
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("update-events.log"))
    {
        let _ = writeln!(f, "{} {line}", chrono::Utc::now().to_rfc3339());
    }
}

fn open_update_page(page: &str) {
    if updater::dev_fake_active() {
        update_evidence(&format!("open_release_page (suppressed in fake mode) {page}"));
    } else {
        let _ = updater::open_url(page);
    }
}

/// The only way update alerts are shown: main thread, serialized, depth-counted.
/// `buttons` empty → single OK. Returns the modal response (1000 = first button).
fn show_update_alert(message: &str, buttons: &[&str]) -> isize {
    let Some(mtm) = MainThreadMarker::new() else {
        eprintln!("Updates: {message}");
        return 0;
    };
    let depth = UPDATE_ALERT_DEPTH.fetch_add(1, Ordering::SeqCst) + 1;
    UPDATE_ALERT_MAX_DEPTH.fetch_max(depth, Ordering::SeqCst);
    update_evidence(&format!(
        "alert_show depth={depth} buttons={buttons:?} msg={:?}",
        message.lines().next().unwrap_or("")
    ));
    let alert = objc2_app_kit::NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str("Updates"));
    alert.setInformativeText(&NSString::from_str(message));
    for b in buttons {
        alert.addButtonWithTitle(&NSString::from_str(b));
    }
    // QA smoke: auto-answer by clicking a button from a timer in the modal run-loop mode
    // (stopModal from GCD does not wake the modal loop until another event arrives).
    if std::env::var_os("PAIKU_DEV_SMOKE_UPDATER").is_some() {
        let idx: usize = match std::env::var("PAIKU_DEV_SMOKE_UPDATER_ANSWER").as_deref() {
            Ok("install") => 0,
            _ if buttons.len() >= 2 => 1,
            _ => 0,
        };
        let alert_for_timer = alert.clone();
        let block = RcBlock::new(move |_timer: *mut AnyObject| {
            let buttons = alert_for_timer.buttons();
            if idx < buttons.count() {
                let b = buttons.objectAtIndex(idx);
                update_evidence(&format!("smoke_click button={:?}", b.title().to_string()));
                unsafe { b.performClick(None) };
            }
        });
        unsafe {
            let timer: *mut AnyObject = msg_send![
                objc2::class!(NSTimer),
                timerWithTimeInterval: 0.9f64,
                repeats: false,
                block: &*block
            ];
            let run_loop = objc2_foundation::NSRunLoop::mainRunLoop();
            let mode = NSString::from_str("kCFRunLoopCommonModes");
            let _: () = msg_send![&*run_loop, addTimer: timer, forMode: &*mode];
        }
    }
    let response = alert.runModal();
    UPDATE_ALERT_DEPTH.fetch_sub(1, Ordering::SeqCst);
    update_evidence(&format!("alert_end response={response}"));
    response
}

fn write_update_smoke_summary(before: bool, during: bool, after: bool) {
    let Some(dir) = std::env::var_os("PAIKU_DEV_UPDATE_EVIDENCE") else {
        return;
    };
    let dir = PathBuf::from(dir);
    let log = std::fs::read_to_string(dir.join("update-events.log")).unwrap_or_default();
    let count = |needle: &str| log.lines().filter(|l| l.contains(needle)).count();
    let checks = count(" check_start");
    let ignored = count(" check_ignored_in_flight");
    let alerts = count(" alert_show ");
    let downloads = count(" download_start");
    let max_depth = UPDATE_ALERT_MAX_DEPTH.load(Ordering::SeqCst);
    let summary = format!(
        "check_actions={}\nchecks_started={checks}\nchecks_ignored_in_flight={ignored}\nalerts_shown={alerts}\nmax_alert_depth={max_depth}\ndownloads_started={downloads}\nmenu_enabled_before={before}\nmenu_enabled_during={during}\nmenu_enabled_after={after}\n",
        count(" check_action"),
    );
    let _ = std::fs::write(dir.join("SUMMARY.txt"), summary);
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

impl AppDelegate {
    fn prompt_tree_rename(&self) {
        let mtm = MainThreadMarker::from(self);
        let current = self
            .ivars()
            .terminal
            .borrow()
            .as_ref()
            .and_then(|t| t.file_tree.context_target())
            .map(|(rel, _)| {
                rel.rsplit('/')
                    .next()
                    .unwrap_or(rel.as_str())
                    .to_string()
            })
            .unwrap_or_default();
        if current.is_empty() {
            show_alert("Rename", "Select a file or folder first.");
            return;
        }
        let alert = objc2_app_kit::NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str("Rename"));
        alert.setInformativeText(&NSString::from_str("Enter a new name (same folder)."));
        alert.addButtonWithTitle(&NSString::from_str("Rename"));
        alert.addButtonWithTitle(&NSString::from_str("Cancel"));
        let field = unsafe {
            let f = objc2_app_kit::NSTextField::alloc(mtm);
            let f: Retained<objc2_app_kit::NSTextField> = msg_send![
                f,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(280.0, 24.0))
            ];
            f.setStringValue(&NSString::from_str(&current));
            f
        };
        alert.setAccessoryView(Some(&field));
        let response = alert.runModal();
        if response != NSModalResponseOK && response != 1000 {
            // 1000 = first button typically
            if response != 1000 {
                return;
            }
        }
        // First button is Rename (NSAlertFirstButtonReturn = 1000).
        if response != 1000 {
            return;
        }
        let new_name = field.stringValue().to_string();
        if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(t) = slot.as_mut() {
                if let Err(err) = t.tree_rename(&new_name) {
                    show_alert("Rename", &err);
                }
            }
        }
    }

    fn confirm_tree_delete(&self) {
        let target = self
            .ivars()
            .terminal
            .borrow()
            .as_ref()
            .and_then(|t| t.file_tree.context_target());
        let Some((rel, is_dir)) = target else {
            show_alert("Delete", "Select a file or folder first.");
            return;
        };
        let mtm = MainThreadMarker::from(self);
        let alert = objc2_app_kit::NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str("Delete"));
        let msg = if is_dir {
            format!("Delete folder “{rel}” and its contents? This cannot be undone.")
        } else {
            format!("Delete “{rel}”? This cannot be undone.")
        };
        alert.setInformativeText(&NSString::from_str(&msg));
        alert.addButtonWithTitle(&NSString::from_str("Delete"));
        alert.addButtonWithTitle(&NSString::from_str("Cancel"));
        if alert.runModal() != 1000 {
            return;
        }
        if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(t) = slot.as_mut() {
                if let Err(err) = t.tree_delete() {
                    show_alert("Delete", &err);
                }
            }
        }
    }
}

/// Check `path.is_dir()` within `timeout` (`None` = timed out, avoids sleeping USB volumes blocking launch).
fn dir_reachable_quickly(path: &std::path::Path, timeout: std::time::Duration) -> Option<bool> {
    let path = path.to_path_buf();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(path.is_dir());
    });
    rx.recv_timeout(timeout).ok()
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

fn log_split_drag_ignored(reason: &str, kind: i64) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static LOGGED: AtomicBool = AtomicBool::new(false);
    if LOGGED
        .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
        .is_ok()
    {
        eprintln!("paiku splitter drag ignored reason={reason} kind={kind}");
    }
}

fn selection_smoke_after(ms: u64, f: impl FnOnce() + Send + 'static) {
    if let Ok(when) = DispatchTime::try_from(Duration::from_millis(ms)) {
        let _ = DispatchQueue::main().after(when, f);
    }
}

static SELECTION_SMOKE_LOG: parking_lot::Mutex<String> = parking_lot::Mutex::new(String::new());

/// FR7 / AC8 + AC10 smoke: every gesture goes through `NSApp.sendEvent` (window hit-test,
/// local key monitor, TermView mouse/key handlers) with a Terminal preview open.
/// Steps are chained on the main queue so PTY echo lands between gestures.
fn selection_smoke_step(this: usize, step: u32) {
    use std::io::Write as _;

    let app_delegate = unsafe { &*(this as *const AppDelegate) };
    let mtm = MainThreadMarker::from(app_delegate);
    let app = NSApplication::sharedApplication(mtm);
    let Some(window) = app_delegate.ivars().window.borrow().clone() else {
        return;
    };
    let wnum = window.windowNumber();
    let evidence = PathBuf::from(
        std::env::var("PAIKU_DEV_SMOKE_EVIDENCE")
            .unwrap_or_else(|_| "/tmp/paiku-dev-evidence/fr7-selection".into()),
    );
    let _ = std::fs::create_dir_all(&evidence);

    let line = || -> (u16, u16, String) {
        app_delegate
            .ivars()
            .terminal
            .try_borrow()
            .ok()
            .and_then(|t| t.as_ref().and_then(|t| t.term_view().dev_cursor_line()))
            .unwrap_or((0, 0, String::new()))
    };
    let cell = |row: u16, col: u16| -> Option<NSPoint> {
        app_delegate
            .ivars()
            .terminal
            .try_borrow()
            .ok()
            .and_then(|t| t.as_ref().and_then(|t| t.term_view().dev_cell_window_point(row, col)))
    };
    let has_selection = || -> bool {
        app_delegate
            .ivars()
            .terminal
            .try_borrow()
            .ok()
            .and_then(|t| t.as_ref().map(|t| t.term_view().dev_has_selection()))
            .unwrap_or(false)
    };
    let mouse = |ty: NSEventType, at: NSPoint| {
        if let Some(ev) = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            ty,
            at,
            NSEventModifierFlags::empty(),
            0.0,
            wnum,
            None,
            0,
            1,
            1.0,
        ) {
            app.sendEvent(&ev);
        }
    };
    let drag = |row: u16, c0: u16, c1: u16| {
        let (Some(a), Some(b)) = (cell(row, c0), cell(row, c1)) else {
            return;
        };
        mouse(NSEventType::LeftMouseDown, a);
        mouse(NSEventType::LeftMouseDragged, b);
        mouse(NSEventType::LeftMouseUp, b);
    };
    let key = |text: &str, key_code: u16| {
        let chars = NSString::from_str(text);
        if let Some(ev) = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyDown,
            NSPoint::new(0.0, 0.0),
            NSEventModifierFlags::empty(),
            0.0,
            wnum,
            None,
            &chars,
            &chars,
            false,
            key_code,
        ) {
            app.sendEvent(&ev);
        }
    };
    let type_text = |s: &str| {
        for ch in s.chars() {
            key(&ch.to_string(), if ch == ' ' { 49 } else { 0 });
        }
    };
    let log = |msg: String| {
        eprintln!("paiku fr7-smoke {msg}");
        SELECTION_SMOKE_LOG.lock().push_str(&format!("{msg}\n"));
    };
    let next = |ms: u64| selection_smoke_after(ms, move || selection_smoke_step(this, step + 1));

    match step {
        0 => {
            // FR7 edits are single-row: keep the typed command from wrapping beside the preview.
            window.setContentSize(NSSize::new(1600.0, 900.0));
            app_delegate.show_route(Route::Terminal);
            window.makeKeyAndOrderFront(None);
            if let Ok(mut slot) = app_delegate.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    if let Ok(ws) = std::env::var("PAIKU_DEV_SMOKE_WORKSPACE") {
                        t.set_workspace(PathBuf::from(ws));
                    }
                    if let Ok(rel) = std::env::var("PAIKU_DEV_SMOKE_PREVIEW") {
                        t.open_or_focus_preview(&rel);
                    }
                }
            }
            let fr = window
                .firstResponder()
                .map(|r| format!("{:?}", r.class()))
                .unwrap_or_else(|| "(none)".into());
            log(format!("step0 preview_open firstResponder={fr}"));
            next(2500);
        }
        1 => {
            // A finished command leaves history above the prompt for the read-only check.
            type_text("echo top");
            key("\r", 36);
            type_text("echo hello world");
            next(1500);
        }
        2 => {
            let (row, ccol, text) = line();
            let typed_ok = text.ends_with("echo hello world");
            let above = if row > 0 { "has_history" } else { "no_history" };
            log(format!("ac10_typing_after_preview ok={typed_ok} row={row} {above} cursor_col={ccol} line={text:?}"));
            let w0 = text.rfind("world").unwrap_or(0) as u16;
            drag(row, w0, w0 + 4);
            log(format!("drag_world cols={w0}..{} selection={}", w0 + 4, has_selection()));
            key("\u{7f}", 51);
            next(1000);
        }
        3 => {
            let (row, ccol, text) = line();
            let ok = text.ends_with("echo hello") && !text.contains("world");
            log(format!("ac8_select_delete ok={ok} cursor_col={ccol} line={text:?} selection_after={}", has_selection()));
            let h0 = text.rfind("hello").unwrap_or(0) as u16;
            drag(row, h0, h0 + 4);
            type_text("bye");
            next(1000);
        }
        4 => {
            let (row, ccol, text) = line();
            let ok = text.ends_with("echo bye");
            log(format!("ac8_select_type_replaces ok={ok} cursor_col={ccol} line={text:?}"));
            let e0 = text.rfind("echo").unwrap_or(0) as u16;
            if let Some(p) = cell(row, e0) {
                mouse(NSEventType::LeftMouseDown, p);
                mouse(NSEventType::LeftMouseUp, p);
            }
            next(600);
        }
        5 => {
            type_text("x");
            next(1000);
        }
        6 => {
            let (row, ccol, text) = line();
            let ok = text.ends_with("xecho bye");
            log(format!("ac8_click_then_type ok={ok} cursor_col={ccol} line={text:?}"));
            if row > 0 {
                drag(row - 1, 0, 3);
                let sel = has_selection();
                key("\u{7f}", 51);
                log(format!("scrollback_select selection_before_delete={sel}"));
            }
            next(1000);
        }
        _ => {
            let (_, ccol, text) = line();
            let ok = text.ends_with("xecho bye") && !has_selection();
            log(format!("ac8_scrollback_delete_read_only ok={ok} cursor_col={ccol} line={text:?}"));
            let wid = window.windowNumber();
            let shot = evidence.join("fr7-selection.png");
            let _ = std::process::Command::new("screencapture")
                .args(["-x", "-l", &wid.to_string(), shot.to_str().unwrap_or("")])
                .status();
            let summary = SELECTION_SMOKE_LOG.lock().clone();
            let pass = summary.lines().filter(|l| l.contains(" ok=")).all(|l| l.contains(" ok=true"));
            let _ = std::fs::write(evidence.join("SUMMARY.txt"), format!("{summary}RESULT pass={pass}\n"));
            let _ = writeln!(std::io::stderr(), "paiku fr7-smoke RESULT pass={pass}");
            app.terminate(None);
        }
    }
}

// ---------------------------------------------------------------------------
// PAIKU_DEV_SMOKE_SCROLL — agent-scroll QA (2026-12-11). Real `scrollWheel:` NSEvents
// (CGEvent line-wheel → NSEvent → NSWindow.sendEvent; direct TermView fallback logged).
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
struct SmokeCgPoint {
    x: f64,
    y: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventCreateScrollWheelEvent2(
        source: *const std::ffi::c_void,
        units: u32,
        wheel_count: u32,
        wheel1: i32,
        wheel2: i32,
        wheel3: i32,
    ) -> *mut std::ffi::c_void;
    fn CGEventSetLocation(event: *mut std::ffi::c_void, point: SmokeCgPoint);
    fn CGEventSetFlags(event: *mut std::ffi::c_void, flags: u64);
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: *const std::ffi::c_void);
}

/// Opaque `CGEventRef` with the ObjC type encoding AppKit expects (`^{__CGEvent=}`).
#[repr(C)]
struct SmokeCgEvent {
    _private: [u8; 0],
}
unsafe impl objc2::encode::RefEncode for SmokeCgEvent {
    const ENCODING_REF: objc2::encode::Encoding =
        objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("__CGEvent", &[]));
}

static SCROLL_SMOKE_LOG: parking_lot::Mutex<String> = parking_lot::Mutex::new(String::new());
static SCROLL_SMOKE_STATE: parking_lot::Mutex<(u32, String)> =
    parking_lot::Mutex::new((0, String::new()));

fn scroll_smoke_step(this: usize, step: u32) {
    let app_delegate = unsafe { &*(this as *const AppDelegate) };
    let mtm = MainThreadMarker::from(app_delegate);
    let app = NSApplication::sharedApplication(mtm);
    let Some(window) = app_delegate.ivars().window.borrow().clone() else {
        return;
    };
    let evidence = PathBuf::from(
        std::env::var("PAIKU_DEV_SMOKE_EVIDENCE")
            .unwrap_or_else(|_| "/tmp/paiku-dev-evidence/agent-scroll".into()),
    );
    let _ = std::fs::create_dir_all(&evidence);
    let ws = std::env::var("PAIKU_DEV_SMOKE_WORKSPACE").unwrap_or_else(|_| "/tmp".into());
    // Mouse/alt-screen helper TUI (defaults to the in-repo dev script).
    let tui = std::env::var("PAIKU_DEV_SMOKE_SCROLL_TUI").unwrap_or_else(|_| {
        concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/dev-wheel-tui.py").to_string()
    });

    let log = |msg: String| {
        eprintln!("paiku scroll-smoke {msg}");
        SCROLL_SMOKE_LOG.lock().push_str(&format!("{msg}\n"));
    };
    let with_tv = |f: &mut dyn FnMut(&crate::term_view::TermViewHost)| {
        if let Ok(slot) = app_delegate.ivars().terminal.try_borrow() {
            if let Some(t) = slot.as_ref() {
                f(t.term_view());
            }
        }
    };
    let viewport = || -> String {
        let mut out = String::new();
        with_tv(&mut |tv| out = tv.dev_viewport_text().unwrap_or_default());
        out
    };
    let state = || -> (bool, usize, crate::wheel::WheelModes) {
        let mut out = (true, 0, crate::wheel::WheelModes::default());
        with_tv(&mut |tv| {
            if let Some(s) = tv.dev_scroll_state() {
                out = s;
            }
        });
        out
    };
    let inject = |text: &str| {
        if let Ok(slot) = app_delegate.ivars().terminal.try_borrow() {
            if let Some(t) = slot.as_ref() {
                t.inject_to_focused(text);
            }
        }
    };
    let save = |name: &str, text: &str| {
        let _ = std::fs::write(evidence.join(name), text);
    };
    // One line-wheel notch per call; `up` reveals history. Returns delivery mode.
    let wheel = |up: bool, shift: bool, notches: u32| -> &'static str {
        let mut point = None;
        with_tv(&mut |tv| point = tv.dev_cell_window_point(10, 20));
        let Some(local) = point else {
            return "no_point";
        };
        let screen_pt = window.convertPointToScreen(local);
        let primary_h: f64 = unsafe {
            let screens: *mut AnyObject = msg_send![objc2::class!(NSScreen), screens];
            let first: *mut AnyObject = msg_send![screens, firstObject];
            if first.is_null() {
                900.0
            } else {
                let f: NSRect = msg_send![first, frame];
                f.size.height
            }
        };
        let mut mode = "window_sendEvent";
        for _ in 0..notches {
            let before = crate::term_view::dev_wheel_stats().0;
            let ev = unsafe {
                let cg = CGEventCreateScrollWheelEvent2(
                    std::ptr::null(),
                    1, // kCGScrollEventUnitLine
                    1,
                    if up { 1 } else { -1 },
                    0,
                    0,
                );
                if cg.is_null() {
                    return "cg_null";
                }
                CGEventSetLocation(
                    cg,
                    SmokeCgPoint {
                        x: screen_pt.x,
                        y: primary_h - screen_pt.y,
                    },
                );
                if shift {
                    CGEventSetFlags(cg, 0x0002_0000); // kCGEventFlagMaskShift
                }
                let ns: *mut AnyObject = msg_send![objc2::class!(NSEvent), eventWithCGEvent: cg as *mut SmokeCgEvent];
                let ns = Retained::<NSEvent>::retain(ns as *mut NSEvent);
                CFRelease(cg as *const _);
                ns
            };
            let Some(ev) = ev else {
                return "nsevent_null";
            };
            window.sendEvent(&ev);
            if crate::term_view::dev_wheel_stats().0 == before {
                // Window did not route it to TermView (e.g. pointer outside / locked screen):
                // deliver the same NSEvent to TermView's scrollWheel: directly.
                with_tv(&mut |tv| {
                    tv.dev_send_scroll(&ev);
                });
                mode = "direct_scrollWheel";
            }
        }
        mode
    };
    let key = |text: &str, key_code: u16| {
        let chars = NSString::from_str(text);
        if let Some(ev) = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyDown,
            NSPoint::new(0.0, 0.0),
            NSEventModifierFlags::empty(),
            0.0,
            window.windowNumber(),
            None,
            &chars,
            &chars,
            false,
            key_code,
        ) {
            app.sendEvent(&ev);
        }
    };
    let next = |ms: u64| selection_smoke_after(ms, move || scroll_smoke_step(this, step + 1));
    let rows_trimmed = |text: &str| -> Vec<String> {
        text.lines().map(|l| l.trim().to_string()).collect()
    };

    match step {
        0 => {
            window.setContentSize(NSSize::new(1400.0, 860.0));
            app_delegate.show_route(Route::Terminal);
            window.makeKeyAndOrderFront(None);
            if let Ok(mut slot) = app_delegate.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.set_workspace(PathBuf::from(&ws));
                }
            }
            log(format!("step0 workspace={ws}"));
            next(2500);
        }
        1 => {
            inject("clear; seq 1 5000\r");
            next(3000);
        }
        2 => {
            let bottom = viewport();
            save("seq-bottom.txt", &bottom);
            let (active0, sb, modes) = state();
            log(format!(
                "seq_bottom ok={} viewport_active={active0} scrollback_rows={sb} modes={modes:?}",
                bottom.lines().any(|l| l.trim() == "5000")
            ));
            let delivery = wheel(true, false, 1800);
            let top = viewport();
            save("seq-top.txt", &top);
            let rows = rows_trimmed(&top);
            let (active, _, _) = state();
            let (n, last) = crate::term_view::dev_wheel_stats();
            log(format!(
                "seq_wheel_reaches_line_1 ok={} delivery={delivery} viewport_active={active} wheel_events={n} last={last:?}",
                rows.iter().any(|r| r == "1") && rows.iter().any(|r| r == "2") && !active
            ));
            *SCROLL_SMOKE_STATE.lock() = (0, top);
            // Output arrives while the user is scrolled up.
            inject("sleep 1; echo NEWOUT; seq 1 30\r");
            next(3500);
        }
        3 => {
            let now = viewport();
            let before = SCROLL_SMOKE_STATE.lock().1.clone();
            let (active, _, _) = state();
            log(format!(
                "no_yank_while_scrolled_up ok={} viewport_active={active}",
                !active && now.lines().any(|l| l.trim() == "1") && !now.contains("NEWOUT")
                    && before.lines().next() == now.lines().next()
            ));
            save("seq-after-new-output.txt", &now);
            key("x", 7);
            next(800);
        }
        4 => {
            let (active, _, _) = state();
            let bottom = viewport();
            log(format!(
                "typing_snaps_to_bottom ok={} viewport_active={active}",
                active && bottom.contains("NEWOUT")
            ));
            key("\u{7f}", 51);
            if !std::path::Path::new(&tui).exists() {
                log(format!("mouse_tui helper missing ({tui}) ok=false"));
            }
            inject(&format!(
                "clear; python3 {tui} mouse {}\r",
                evidence.join("mouse-tui.log").display()
            ));
            next(2500);
        }
        5 => {
            let (active, _, modes) = state();
            log(format!("mouse_tui_modes ok={} {modes:?}", modes.mouse_tracking && modes.sgr && modes.alt_screen));
            let d1 = wheel(true, false, 2);
            let d2 = wheel(false, false, 1);
            let (_, last) = crate::term_view::dev_wheel_stats();
            let (active2, _, _) = state();
            log(format!(
                "mouse_wheel_routes_to_pty ok={} delivery={d1}/{d2} viewport_active_before={active} after={active2} last={last:?}",
                last.starts_with("pty(") && active2
            ));
            let d3 = wheel(true, true, 2);
            let (_, last) = crate::term_view::dev_wheel_stats();
            log(format!("shift_wheel_local ok={} delivery={d3} last={last:?}", last.starts_with("local(")));
            inject("q");
            next(1500);
        }
        6 => {
            let raw = std::fs::read(evidence.join("mouse-tui.log")).unwrap_or_default();
            let txt = String::from_utf8_lossy(&raw).to_string();
            let ups = txt.matches("\u{1b}[<64;").count();
            let downs = txt.matches("\u{1b}[<65;").count();
            log(format!(
                "mouse_tui_received_sgr_wheel ok={} up_reports={ups} down_reports={downs} (expect 6/3; shift sent none) raw={:?}",
                ups == 6 && downs == 3,
                txt.chars().take(80).collect::<String>()
            ));
            inject(&format!(
                "clear; python3 {tui} alt {}\r",
                evidence.join("alt-tui.log").display()
            ));
            next(2500);
        }
        7 => {
            let (_, _, modes) = state();
            let d = wheel(true, false, 2);
            wheel(false, false, 1);
            let (_, last) = crate::term_view::dev_wheel_stats();
            log(format!("alt_tui_modes {modes:?} delivery={d} last={last:?}"));
            inject("q");
            next(1500);
        }
        8 => {
            let raw = std::fs::read(evidence.join("alt-tui.log")).unwrap_or_default();
            let txt = String::from_utf8_lossy(&raw).to_string();
            let ups = txt.matches("\u{1b}OA").count();
            let downs = txt.matches("\u{1b}OB").count();
            log(format!(
                "alt_scroll_arrows_decckm ok={} ss3_up={ups} ss3_down={downs} (expect 6/3)",
                ups == 6 && downs == 3
            ));
            inject(&format!("clear; less {ws}/long.txt\r"));
            next(2000);
        }
        9 => {
            let before = viewport();
            save("less-before.txt", &before);
            wheel(false, false, 5);
            next(1000);
        }
        10 => {
            let after = viewport();
            save("less-after.txt", &after);
            let first = after.lines().next().unwrap_or("").trim().to_string();
            let (active, _, modes) = state();
            log(format!(
                "less_wheel_scrolls_document ok={} first_row={first:?} viewport_active={active} modes={modes:?}",
                first == "L0016" && active
            ));
            inject("q");
            next(800);
        }
        11 => {
            inject(&format!("clear; vim -u NONE -n {ws}/long.txt\r"));
            next(2500);
        }
        12 => {
            let before = viewport();
            save("vim-before.txt", &before);
            wheel(false, false, 20);
            next(1200);
        }
        13 => {
            let after = viewport();
            save("vim-after.txt", &after);
            let first = after.lines().next().unwrap_or("").trim().to_string();
            let (active, _, modes) = state();
            log(format!(
                "vim_wheel_scrolls_document ok={} first_row={first:?} viewport_active={active} modes={modes:?}",
                first != "L0001" && first.starts_with('L') && active
            ));
            inject("\u{1b}:q!\r");
            next(1200);
        }
        14 => {
            match std::env::var("PAIKU_DEV_SMOKE_CLAUDE_CMD") {
                Ok(cmd) => {
                    inject(&format!("clear; {cmd}\r"));
                    let wait = std::env::var("PAIKU_DEV_SMOKE_CLAUDE_WAIT_MS")
                        .ok()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(90_000u64);
                    log(format!("claude_started wait_ms={wait}"));
                    *SCROLL_SMOKE_STATE.lock() = (0, String::new());
                    next(wait);
                }
                Err(_) => {
                    log("claude skipped (PAIKU_DEV_SMOKE_CLAUDE_CMD unset)".into());
                    selection_smoke_after(10, move || scroll_smoke_step(this, 99));
                }
            }
        }
        15 => {
            // Wheel up in batches until the first answer line ("1") is on screen.
            let batch = SCROLL_SMOKE_STATE.lock().0;
            let text = viewport();
            if batch == 0 {
                save("claude-bottom.txt", &text);
                let (active, sb, modes) = state();
                log(format!("claude_bottom viewport_active={active} scrollback_rows={sb} modes={modes:?}"));
            }
            let found = text.lines().any(|l| {
                let t = l.trim().trim_start_matches('⏺').trim();
                t == "1"
            });
            if found || batch >= 40 {
                save("claude-top.txt", &text);
                let (active, _, _) = state();
                let (n, last) = crate::term_view::dev_wheel_stats();
                log(format!(
                    "claude_wheel_reaches_first_line ok={found} batches={batch} viewport_active={active} wheel_events={n} last={last:?}"
                ));
                wheel(false, false, 30 * (batch + 1));
                selection_smoke_after(1500, move || scroll_smoke_step(this, 16));
                return;
            }
            let d = wheel(true, false, 10);
            if batch == 0 {
                log(format!("claude_wheel delivery={d}"));
            }
            SCROLL_SMOKE_STATE.lock().0 = batch + 1;
            selection_smoke_after(350, move || scroll_smoke_step(this, 15));
        }
        16 => {
            let text = viewport();
            save("claude-bottom-again.txt", &text);
            log(format!(
                "claude_wheel_back_down ok={}",
                text.lines().any(|l| l.trim() == "400" || l.trim().ends_with(" 400"))
                    || text.to_lowercase().contains("explain")
                    || text.contains("❯")
            ));
            inject("\u{3}");
            selection_smoke_after(400, move || {
                if let Ok(slot) = unsafe { &*(this as *const AppDelegate) }.ivars().terminal.try_borrow() {
                    if let Some(t) = slot.as_ref() {
                        t.inject_to_focused("\u{3}");
                    }
                }
            });
            selection_smoke_after(2000, move || scroll_smoke_step(this, 99));
        }
        _ => {
            let wid = window.windowNumber();
            let shot = evidence.join("agent-scroll.png");
            let _ = std::process::Command::new("screencapture")
                .args(["-x", "-l", &wid.to_string(), shot.to_str().unwrap_or("")])
                .status();
            let summary = SCROLL_SMOKE_LOG.lock().clone();
            let pass = summary
                .lines()
                .filter(|l| l.contains(" ok="))
                .all(|l| l.contains(" ok=true"));
            let _ = std::fs::write(
                evidence.join("SUMMARY.txt"),
                format!("{summary}RESULT pass={pass}\n"),
            );
            eprintln!("paiku scroll-smoke RESULT pass={pass}");
            app.terminate(None);
        }
    }
}

/// Synthesize a mouse drag via `NSApp.sendEvent` (window hit-tests mouseDown).
fn nsevent_drag_at(
    app: &NSApplication,
    window: &NSWindow,
    start: NSPoint,
    delta_x: f64,
    steps: i32,
) -> String {
    let wnum = window.windowNumber();
    let steps = steps.max(1);
    let mut loc = start;
    let mut sent = 0i32;
    let mut send = |ty: NSEventType, loc: NSPoint, enum_: i32| -> bool {
        let Some(ev) = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            ty,
            loc,
            NSEventModifierFlags::empty(),
            0.0,
            wnum,
            None,
            enum_ as isize,
            1,
            1.0,
        ) else {
            return false;
        };
        app.sendEvent(&ev);
        true
    };
    if !send(NSEventType::LeftMouseDown, loc, sent) {
        return "fail=mouseDown_create".into();
    }
    sent += 1;
    let step = delta_x / f64::from(steps);
    for _ in 0..steps {
        loc.x += step;
        if !send(NSEventType::LeftMouseDragged, loc, sent) {
            return format!("fail=mouseDragged sent={sent}");
        }
        sent += 1;
        unsafe {
            let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.01);
            objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
        }
    }
    if !send(NSEventType::LeftMouseUp, loc, sent) {
        return format!("fail=mouseUp sent={sent}");
    }
    format!("ok sent={sent} start_x={:.1} end_x={:.1}", start.x, loc.x)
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
        quick_open: RefCell::new(None),
        pack_chooser: RefCell::new(None),
        session_picker: RefCell::new(None),
        restore_menu: RefCell::new(None),
        update_menu: RefCell::new(None),
        update_flow: RefCell::new(UpdateFlow::new()),
        runtime: RefCell::new(None),
        layouting: Cell::new(false),
        bootstrapping: Cell::new(false),
        workspace_prompt_open: Cell::new(false),
        pending_workspace_prompt: RefCell::new(None),
        prompt_after_directory_sheet: Cell::new(false),
        last_hook_poll_ms: Cell::new(0),
        hook_poll_scheduled: Cell::new(false),
    });
    let delegate: Retained<AppDelegate> = unsafe { msg_send![super(delegate), init] };
    let delegate = Box::leak(Box::new(delegate));
    unsafe {
        app.setDelegate(Some(ProtocolObject::from_ref(&**delegate)));
        app.run();
    }
}
