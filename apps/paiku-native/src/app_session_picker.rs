//! Session picker (⌘⇧O) + subagent badge glue for `AppDelegate`, and their dev smokes
//! (`PAIKU_DEV_SMOKE_SESSION_PICKER`, `PAIKU_DEV_SMOKE_SUBAGENT_BADGE`). Child module of
//! `app` so it can reach the delegate's ivars.

use super::{selection_smoke_after, AppDelegate};
use crate::state::{home_cwd, Route};
use dispatch2::DispatchQueue;
use objc2::runtime::AnyObject;
use objc2::{msg_send, DefinedClass, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType};
use objc2_foundation::{NSPoint, NSString};
use paiku_host::agent_sessions::{self, PickerEntry, SessionRecord};
use std::io::Write as _;
use std::path::{Path, PathBuf};

const LAUNCH_LOG: &str = "/tmp/paiku-dev-evidence/session-picker/launch.log";

/// What a picker launch did (FR9) — logged and used by the smoke.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PickerLaunch {
    NewTab { tab_id: String, cwd: PathBuf, fallback: bool },
    FocusedExisting { tab_id: String },
    Failed(String),
}

/// FR9 cwd rule: the entry's cwd when it is a directory, else the Open Terminal Folder,
/// else `$HOME`. Returns `(cwd, used_fallback)`.
pub(crate) fn picker_launch_cwd(entry_cwd: &str, workspace: Option<&Path>, home: &Path) -> (PathBuf, bool) {
    let own = Path::new(entry_cwd);
    if !entry_cwd.is_empty() && own.is_dir() {
        return (own.to_path_buf(), false);
    }
    match workspace {
        Some(ws) if ws.is_dir() => (ws.to_path_buf(), true),
        _ => (home.to_path_buf(), true),
    }
}

/// Tab title for a resumed session: `Claude · <title>` (short; pills clamp width anyway).
pub(crate) fn picker_tab_title(entry: &PickerEntry) -> String {
    agent_sessions::truncate_chars(&format!("Claude · {}", entry.title), 26)
}

fn launch_log(line: &str) {
    let _ = std::fs::create_dir_all("/tmp/paiku-dev-evidence/session-picker");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(LAUNCH_LOG) {
        let _ = writeln!(f, "{} {line}", chrono::Utc::now().to_rfc3339());
    }
}

impl AppDelegate {
    pub(crate) fn session_picker_visible(&self) -> bool {
        self.ivars()
            .session_picker
            .try_borrow()
            .ok()
            .and_then(|slot| slot.as_ref().map(|p| p.is_visible()))
            .unwrap_or(false)
    }

    /// ⌘⇧O: show the picker (loading state) and fill it from a background thread (FR6).
    pub(crate) fn open_session_picker(&self) {
        let Some(window) = self.ivars().window.borrow().clone() else {
            return;
        };
        let workspace = self
            .ivars()
            .state
            .borrow()
            .as_ref()
            .and_then(|s| s.workspace_cwd.lock().clone());
        let gen = match self.ivars().session_picker.borrow().as_ref() {
            Some(sp) => sp.show_loading(&window),
            None => return,
        };
        let this = self as *const AppDelegate as usize;
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let entries = agent_sessions::list_picker_entries_for_user(workspace.as_deref());
            let installed = paiku_host::agent_hooks::claude_session_capture_installed();
            let ms = started.elapsed().as_millis();
            eprintln!("paiku session picker loaded {} entries in {ms} ms", entries.len());
            DispatchQueue::main().exec_async(move || {
                let app = unsafe { &*(this as *const AppDelegate) };
                if let Some(sp) = app.ivars().session_picker.borrow().as_ref() {
                    sp.set_entries(gen, entries, installed);
                    sp.set_subtitle(&format!("Claude sessions started in Paiku · loaded in {ms} ms"));
                }
            });
        });
    }

    /// FR9: focus the tab already running this session, else open a new Terminal tab in the
    /// session's cwd and queue `claude --resume <id>` once through the shell-ready gate.
    pub(crate) fn launch_picker_entry(&self, entry: &PickerEntry) -> PickerLaunch {
        let Some(state) = self.ivars().state.borrow().clone() else {
            return PickerLaunch::Failed("no app state".into());
        };
        let Some(cmd) = entry.resume_command() else {
            return PickerLaunch::Failed(format!("no resume command for agent {}", entry.agent));
        };
        self.show_route(Route::Terminal);
        let existing = state
            .tabs
            .lock()
            .iter()
            .find(|t| t.agent_session_id.as_deref() == Some(entry.session_id.as_str()))
            .map(|t| t.id.clone());
        let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() else {
            return PickerLaunch::Failed("terminal busy".into());
        };
        let Some(term) = slot.as_mut() else {
            return PickerLaunch::Failed("no terminal".into());
        };
        if let Some(tab_id) = existing {
            if term.focus_tab_id(&tab_id) {
                launch_log(&format!("focus-existing session={} tab={tab_id}", entry.session_id));
                return PickerLaunch::FocusedExisting { tab_id };
            }
        }
        let workspace = state.workspace_cwd.lock().clone();
        let (cwd, fallback) = picker_launch_cwd(&entry.cwd, workspace.as_deref(), &home_cwd());
        let tab_id = term.add_agent_tab(cwd.clone(), &picker_tab_title(entry), &entry.agent, &entry.session_id);
        state.queue_picker_resume(&tab_id, &entry.session_id, &format!("{cmd}\n"));
        if fallback {
            term.show_hint(&format!(
                "Session folder {} is missing — opened in {}",
                entry.cwd,
                cwd.display()
            ));
            let this = self as *const AppDelegate as usize;
            selection_smoke_after(15_000, move || {
                let app = unsafe { &*(this as *const AppDelegate) };
                app.clear_terminal_hint();
            });
        }
        drop(slot);
        super::request_resume_drain();
        launch_log(&format!(
            "new-tab session={} tab={tab_id} cwd={} fallback={fallback} cmd={cmd}",
            entry.session_id,
            cwd.display()
        ));
        PickerLaunch::NewTab { tab_id, cwd, fallback }
    }

    /// Subagent badge (FR3/FR4): called from the hook poll loop while Terminal is front.
    pub(crate) fn refresh_subagent_badges(&self) -> bool {
        if let Ok(mut slot) = self.ivars().terminal.try_borrow_mut() {
            if let Some(t) = slot.as_mut() {
                return t.refresh_subagent_counts();
            }
        }
        false
    }
}

// ---------------------------------------------------------------------------
// Dev smokes
// ---------------------------------------------------------------------------

static PICKER_SMOKE_LOG: parking_lot::Mutex<String> = parking_lot::Mutex::new(String::new());
static PICKER_SMOKE_TABS: parking_lot::Mutex<Vec<String>> = parking_lot::Mutex::new(Vec::new());

const FIXTURE_AI_TITLE: &str = include_str!("../../paiku-host/tests/fixtures/claude/ai-title.jsonl");
const FIXTURE_SLASH: &str =
    include_str!("../../paiku-host/tests/fixtures/claude/slash-command-only.jsonl");
const FIXTURE_FIRST_PROMPT: &str =
    include_str!("../../paiku-host/tests/fixtures/claude/first-prompt-only.jsonl");

const SID_A: &str = "11111111-aaaa-4bbb-8ccc-000000000001";
const SID_B: &str = "55555555-aaaa-4bbb-8ccc-000000000005";
const SID_C: &str = "66666666-aaaa-4bbb-8ccc-000000000006";
const SID_HIST: &str = "33333333-aaaa-4bbb-8ccc-000000000003";

/// Smokes write only under a throwaway HOME — never the user's real `~/.claude` / `~/.paiku`.
fn smoke_home_is_temp(home: &Path) -> bool {
    let s = home.display().to_string();
    s.starts_with("/tmp/") || s.starts_with("/private/tmp/") || s.starts_with("/var/folders/")
        || s.starts_with("/private/var/folders/")
}

fn evidence_dir(default: &str) -> PathBuf {
    let dir = PathBuf::from(std::env::var("PAIKU_DEV_SMOKE_EVIDENCE").unwrap_or_else(|_| default.into()));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn plog(msg: String) {
    eprintln!("paiku session-picker-smoke {msg}");
    PICKER_SMOKE_LOG.lock().push_str(&format!("{msg}\n"));
}

fn write_transcript(home: &Path, cwd: &Path, sid: &str, body: &str) {
    let p = agent_sessions::claude_transcript_path(home, &cwd.display().to_string(), sid);
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(p, body);
}

fn count_paiku_groups(home: &Path) -> String {
    let raw = std::fs::read_to_string(home.join(".claude/settings.json")).unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
    paiku_host::agent_hooks::CLAUDE_HOOK_EVENTS
        .iter()
        .map(|ev| {
            let n = v
                .get("hooks")
                .and_then(|h| h.get(*ev))
                .and_then(|a| a.as_array())
                .map(|a| a.iter().filter(|g| g.to_string().contains("paiku-agent-hook")).count())
                .unwrap_or(0);
            format!("{ev}={n}")
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn screenshot(window_number: isize, path: &Path) {
    // Let AppKit paint the latest row rebuild before capturing.
    let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.2);
    objc2_foundation::NSRunLoop::mainRunLoop().runUntilDate(&date);
    let _ = std::process::Command::new("screencapture")
        .args(["-x", "-o", "-l", &window_number.to_string(), path.to_str().unwrap_or("")])
        .status();
}

fn send_key(app: &NSApplication, window_number: isize, text: &str, key_code: u16) {
    let chars = NSString::from_str(text);
    if let Some(ev) = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        NSEventType::KeyDown,
        NSPoint::new(0.0, 0.0),
        NSEventModifierFlags::empty(),
        0.0,
        window_number,
        None,
        &chars,
        &chars,
        false,
        key_code,
    ) {
        app.sendEvent(&ev);
    }
}

pub(crate) fn start_session_picker_smoke(this: usize) {
    selection_smoke_after(1200, move || session_picker_smoke_step(this, 0, 0));
}

/// Steps are chained on the main queue; `tries` re-polls a step waiting for async work.
fn session_picker_smoke_step(this: usize, step: u32, tries: u32) {
    let app_delegate = unsafe { &*(this as *const AppDelegate) };
    let mtm = MainThreadMarker::from(app_delegate);
    let nsapp = NSApplication::sharedApplication(mtm);
    let evidence = evidence_dir("/tmp/paiku-dev-evidence/session-picker");
    let home = home_cwd();
    let ws = home.join("ws");
    let Some(state) = app_delegate.ivars().state.borrow().clone() else {
        return;
    };
    let target = app_delegate as *const AppDelegate as *const AnyObject;
    let target: &AnyObject = unsafe { &*target };
    let next = move |ms: u64, step: u32| selection_smoke_after(ms, move || session_picker_smoke_step(this, step, 0));
    let retry = move |ms: u64| selection_smoke_after(ms, move || session_picker_smoke_step(this, step, tries + 1));
    let picker_loaded = || {
        app_delegate
            .ivars()
            .session_picker
            .borrow()
            .as_ref()
            .is_some_and(|p| p.is_visible() && !p.is_loading())
    };
    let rows = || {
        app_delegate
            .ivars()
            .session_picker
            .borrow()
            .as_ref()
            .map(|p| p.visible_rows())
            .unwrap_or_default()
    };
    let panel_wnum = || -> isize {
        // The picker panel is the key window while visible.
        nsapp.keyWindow().map(|w| w.windowNumber()).unwrap_or(0)
    };
    let main_wnum = || -> isize {
        app_delegate
            .ivars()
            .window
            .borrow()
            .as_ref()
            .map(|w| w.windowNumber())
            .unwrap_or(0)
    };
    let injected_for = |tab: &str| -> Vec<String> {
        state
            .injected_resumes
            .lock()
            .iter()
            .filter(|(t, _)| t == tab)
            .map(|(_, c)| c.clone())
            .collect()
    };

    match step {
        0 => {
            if !smoke_home_is_temp(&home) {
                let _ = std::fs::write(
                    evidence.join("SUMMARY.txt"),
                    format!("REFUSED: HOME={} is not a temp dir\nRESULT pass=false\n", home.display()),
                );
                nsapp.terminate(None);
                return;
            }
            let _ = std::fs::remove_file(LAUNCH_LOG);
            // FR11: picker launches must not depend on the auto-resume pref.
            if std::env::var_os("PAIKU_DEV_SMOKE_AUTO_RESUME_OFF").is_some() {
                *state.auto_resume.lock() = false;
            }
            plog(format!("auto_resume_pref={}", *state.auto_resume.lock()));
            plog(format!("smoke_start home={} ts={}", home.display(), chrono::Utc::now().to_rfc3339()));
            let _ = std::fs::create_dir_all(&ws);
            // FR3 day-one history: one Claude transcript for the workspace, empty registry.
            write_transcript(&home, &ws, SID_HIST, FIXTURE_FIRST_PROMPT);
            if let Ok(mut slot) = app_delegate.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.set_workspace(ws.clone());
                }
            }
            plog(format!("menu_restore_enabled={}", menu_restore_enabled(app_delegate)));
            unsafe {
                let _: () = msg_send![target, restorePreviousSession: Option::<&AnyObject>::None];
            }
            next(400, 1);
        }
        1 => {
            if !picker_loaded() {
                if tries < 40 {
                    retry(250);
                }
                return;
            }
            let r = rows();
            let sp_slot = app_delegate.ivars().session_picker.borrow();
            let sp = sp_slot.as_ref().unwrap();
            let enable_visible = sp.enable_button_visible();
            drop(sp_slot);
            let hist_ok = r.len() == 1
                && r[0].session_id == SID_HIST
                && r[0].source.label() == Some("From Claude history");
            plog(format!(
                "fr3_history_rows ok={hist_ok} rows={} row0_title={:?} meta={:?}",
                r.len(),
                r.first().map(|e| e.title.clone()),
                r.first().map(|e| crate::ui::session_picker::meta_line(e, chrono::Utc::now()))
            ));
            plog(format!("empty_state_enable_button_visible ok={enable_visible}"));
            plog(format!(
                "empty_text_when_rows={:?}",
                app_delegate.ivars().session_picker.borrow().as_ref().and_then(|p| p.empty_text())
            ));
            screenshot(panel_wnum(), &evidence.join("01-history-not-installed.png"));
            // Enable capture twice → exactly one Paiku group per event; no codex/cursor files.
            unsafe {
                let _: () = msg_send![target, sessionPickerEnableCapture: Option::<&AnyObject>::None];
                let _: () = msg_send![target, sessionPickerEnableCapture: Option::<&AnyObject>::None];
            }
            let counts = count_paiku_groups(&home);
            let groups_ok = counts == "SessionStart=1,SubagentStart=1,SubagentStop=1,SessionEnd=1";
            let untouched = !home.join(".codex").exists() && !home.join(".cursor").exists();
            let hidden = !app_delegate
                .ivars()
                .session_picker
                .borrow()
                .as_ref()
                .is_some_and(|p| p.enable_button_visible());
            plog(format!("enable_capture_idempotent ok={groups_ok} groups={counts}"));
            plog(format!("enable_capture_no_codex_cursor ok={untouched}"));
            plog(format!("enable_button_hidden_after_install ok={hidden}"));
            // Esc through the real key path (NSApp.sendEvent → picker key monitor).
            send_key(&nsapp, panel_wnum(), "\u{1b}", 53);
            let closed = !app_delegate.session_picker_visible();
            plog(format!("esc_closes ok={closed}"));

            // Seed the registry: A (ai-title), B (slash-command only, newest), C (cwd gone).
            let a_cwd = ws.join("proj-a");
            let b_cwd = ws.join("proj-b");
            let _ = std::fs::create_dir_all(&a_cwd);
            let _ = std::fs::create_dir_all(&b_cwd);
            write_transcript(&home, &a_cwd, SID_A, FIXTURE_AI_TITLE);
            write_transcript(&home, &b_cwd, SID_B, FIXTURE_SLASH);
            let now = chrono::Utc::now();
            let seed = |sid: &str, cwd: &str, mins: i64| {
                let mut r = SessionRecord::new_claude(sid, cwd);
                r.tab_id = Some("smoke-tab".into());
                r.created_at = now - chrono::Duration::minutes(mins);
                r.last_seen_at = r.created_at;
                let _ = agent_sessions::upsert_session_at(&home, r);
            };
            seed(SID_A, &a_cwd.display().to_string(), 10);
            seed(SID_B, &b_cwd.display().to_string(), 2);
            seed(SID_C, "/tmp/paiku-smoke-definitely-gone/proj-c", 60);
            unsafe {
                let _: () = msg_send![target, restorePreviousSession: Option::<&AnyObject>::None];
            }
            next(400, 2);
        }
        2 => {
            if !picker_loaded() {
                if tries < 40 {
                    retry(250);
                }
                return;
            }
            let r = rows();
            let ids: Vec<&str> = r.iter().map(|e| e.session_id.as_str()).collect();
            let order_ok = ids == [SID_B, SID_A, SID_C];
            plog(format!("registry_rows_newest_first ok={order_ok} ids={ids:?}"));
            for (i, e) in r.iter().enumerate() {
                plog(format!(
                    "row{i} title={:?} description={:?} meta={:?}",
                    e.title,
                    e.description,
                    crate::ui::session_picker::meta_line(e, chrono::Utc::now())
                ));
            }
            let a = r.iter().find(|e| e.session_id == SID_A);
            let a_ok = a.is_some_and(|e| {
                e.title == "Fix flaky login test"
                    && e.description == "Fix the flaky login test in the auth module please"
            });
            plog(format!("ai_title_and_first_prompt ok={a_ok}"));
            let b_ok = r.iter().find(|e| e.session_id == SID_B).is_some_and(|e| {
                e.description == "/p-ceo continue on fixes and improvement"
                    && e.title == "/p-ceo continue on fixes and improvement"
            });
            plog(format!("slash_command_description ok={b_ok}"));
            let c_ok = r.iter().find(|e| e.session_id == SID_C).is_some_and(|e| e.transcript_missing);
            plog(format!("transcript_missing_flag ok={c_ok}"));
            screenshot(panel_wnum(), &evidence.join("02-registry-rows.png"));
            if let Some(sp) = app_delegate.ivars().session_picker.borrow().as_ref() {
                sp.set_filter_text("flaky");
            }
            let filtered: Vec<String> = rows().iter().map(|e| e.session_id.clone()).collect();
            let filter_ok = filtered == [SID_A.to_string()];
            plog(format!("filter_narrows ok={filter_ok} rows={filtered:?}"));
            screenshot(panel_wnum(), &evidence.join("03-filter-flaky.png"));
            if let Some(sp) = app_delegate.ivars().session_picker.borrow().as_ref() {
                sp.set_filter_text("");
            }
            // Enter on row 0 (B) via the real key path → new tab + one inject.
            *PICKER_SMOKE_TABS.lock() = state.tabs.lock().iter().map(|t| t.id.clone()).collect();
            send_key(&nsapp, panel_wnum(), "\r", 36);
            next(300, 3);
        }
        3 => {
            let before = PICKER_SMOKE_TABS.lock().clone();
            let tabs = state.tabs.lock().clone();
            let new_tab = tabs.iter().find(|t| !before.contains(&t.id)).cloned();
            let Some(tab) = new_tab else {
                if tries < 20 {
                    retry(250);
                } else {
                    plog("enter_launch_new_tab ok=false (no new tab)".into());
                    next(10, 9);
                }
                return;
            };
            let injected = injected_for(&tab.id);
            if injected.is_empty() && tries < 60 {
                retry(250);
                return;
            }
            let b_cwd = ws.join("proj-b");
            let focused = state.focused_tab_id.lock().clone();
            let tab_ok = tab.cwd == b_cwd
                && tab.agent_kind.as_deref() == Some("claude")
                && tab.agent_session_id.as_deref() == Some(SID_B)
                && focused.as_deref() == Some(tab.id.as_str())
                && *state.route.lock() == Route::Terminal;
            plog(format!(
                "enter_launch_new_tab ok={tab_ok} tab={} title={:?} cwd={} agentKind={:?} agentSessionId={:?}",
                tab.id,
                tab.title,
                tab.cwd.display(),
                tab.agent_kind,
                tab.agent_session_id
            ));
            let inj_ok = injected == [format!("claude --resume {SID_B}")];
            plog(format!("resume_injected_once ok={inj_ok} injected={injected:?}"));
            *PICKER_SMOKE_TABS.lock() = vec![tab.id.clone()];
            next(1500, 4);
        }
        4 => {
            screenshot(main_wnum(), &evidence.join("04-resumed-tab.png"));
            // Choose B again → focus the existing tab, no second inject.
            let tab_b = PICKER_SMOKE_TABS.lock().first().cloned().unwrap_or_default();
            // Move focus elsewhere first so "focus" is observable.
            if let Ok(mut slot) = app_delegate.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.focus_tab_at(1);
                }
            }
            let count_before = state.tabs.lock().len();
            let entry = rows_for_launch(SID_B, &home, &ws);
            let res = entry.map(|e| app_delegate.launch_picker_entry(&e));
            let count_after = state.tabs.lock().len();
            let focused = state.focused_tab_id.lock().clone();
            let ok = matches!(&res, Some(PickerLaunch::FocusedExisting { tab_id }) if *tab_id == tab_b)
                && count_after == count_before
                && focused.as_deref() == Some(tab_b.as_str());
            plog(format!(
                "focus_existing_tab ok={ok} result={res:?} tabs_before={count_before} tabs_after={count_after}"
            ));
            next(2500, 5);
        }
        5 => {
            let tab_b = PICKER_SMOKE_TABS.lock().first().cloned().unwrap_or_default();
            let injected = injected_for(&tab_b);
            plog(format!("no_second_inject ok={} injected={injected:?}", injected.len() == 1));
            // Fallback: C's cwd is gone → opens in the workspace with a hint.
            *PICKER_SMOKE_TABS.lock() = state.tabs.lock().iter().map(|t| t.id.clone()).collect();
            let res = rows_for_launch(SID_C, &home, &ws).map(|e| app_delegate.launch_picker_entry(&e));
            let ok = matches!(&res, Some(PickerLaunch::NewTab { cwd, fallback: true, .. }) if *cwd == ws);
            plog(format!("missing_cwd_falls_back_to_workspace ok={ok} result={res:?}"));
            next(500, 6);
        }
        6 => {
            let before = PICKER_SMOKE_TABS.lock().clone();
            let tab = state.tabs.lock().iter().find(|t| !before.contains(&t.id)).cloned();
            let injected = tab.as_ref().map(|t| injected_for(&t.id)).unwrap_or_default();
            if injected.is_empty() && tries < 60 {
                retry(250);
                return;
            }
            plog(format!(
                "fallback_resume_injected ok={} injected={injected:?}",
                injected == [format!("claude --resume {SID_C}")]
            ));
            screenshot(main_wnum(), &evidence.join("05-fallback-hint.png"));
            next(10, 9);
        }
        _ => {
            let launch = std::fs::read_to_string(LAUNCH_LOG).unwrap_or_default();
            let inject_log: Vec<String> = state
                .injected_resumes
                .lock()
                .iter()
                .map(|(t, c)| format!("tab={t} cmd={c}"))
                .collect();
            let summary = PICKER_SMOKE_LOG.lock().clone();
            let pass = summary.lines().filter(|l| l.contains(" ok=")).all(|l| l.contains(" ok=true"));
            let _ = std::fs::write(
                evidence.join("SUMMARY.txt"),
                format!(
                    "{summary}\n--- injected commands ---\n{}\n--- launch.log ---\n{launch}RESULT pass={pass}\n",
                    inject_log.join("\n")
                ),
            );
            eprintln!("paiku session-picker-smoke RESULT pass={pass}");
            nsapp.terminate(None);
        }
    }
}

fn menu_restore_enabled(app: &AppDelegate) -> bool {
    app.ivars()
        .restore_menu
        .borrow()
        .as_ref()
        .map(|m| { m.isEnabled() })
        .unwrap_or(false)
}

/// Fresh picker entry for `sid` (same loader as the modal).
fn rows_for_launch(sid: &str, home: &Path, ws: &Path) -> Option<PickerEntry> {
    agent_sessions::list_picker_entries(home, Some(ws))
        .into_iter()
        .find(|e| e.session_id == sid)
}

// ---- Subagent badge smoke (PAIKU_DEV_SMOKE_SUBAGENT_BADGE) ----

static BADGE_SMOKE_LOG: parking_lot::Mutex<String> = parking_lot::Mutex::new(String::new());

fn blog(msg: String) {
    eprintln!("paiku subagent-badge-smoke {msg}");
    BADGE_SMOKE_LOG.lock().push_str(&format!("{msg}\n"));
}

pub(crate) fn start_subagent_badge_smoke(this: usize) {
    selection_smoke_after(1200, move || subagent_badge_smoke_step(this, 0));
}

/// Seeds marker files exactly where the hook script writes them and lets the **real** poll
/// loop (≥250 ms, every 1.5 s) repaint the tab strip: 2 → 1 → 0, plus tab-close pruning.
fn subagent_badge_smoke_step(this: usize, step: u32) {
    let app_delegate = unsafe { &*(this as *const AppDelegate) };
    let mtm = MainThreadMarker::from(app_delegate);
    let nsapp = NSApplication::sharedApplication(mtm);
    let evidence = evidence_dir("/tmp/paiku-dev-evidence/subagent-badge");
    let home = home_cwd();
    let Some(state) = app_delegate.ivars().state.borrow().clone() else {
        return;
    };
    let main_wnum = app_delegate
        .ivars()
        .window
        .borrow()
        .as_ref()
        .map(|w| w.windowNumber())
        .unwrap_or(0);
    let focused = state.focused_tab_id.lock().clone().unwrap_or_default();
    let root = paiku_host::agent_subagents::subagents_root(&home);
    let marker = |tab: &str, agent: &str| root.join(tab).join(agent);
    let touch = |tab: &str, agent: &str| {
        let p = marker(tab, agent);
        let _ = std::fs::create_dir_all(p.parent().unwrap());
        let _ = std::fs::write(p, b"");
    };
    let count = |tab: &str| -> usize {
        app_delegate
            .ivars()
            .terminal
            .try_borrow()
            .ok()
            .and_then(|s| s.as_ref().map(|t| t.subagent_count(tab)))
            .unwrap_or(usize::MAX)
    };
    let next = move |ms: u64| selection_smoke_after(ms, move || subagent_badge_smoke_step(this, step + 1));
    // Poll interval is 1.5 s; wait 2.2 s so the real loop (not the smoke) repaints.
    const WAIT: u64 = 2200;
    match step {
        0 => {
            if !smoke_home_is_temp(&home) {
                let _ = std::fs::write(
                    evidence.join("SUMMARY.txt"),
                    format!("REFUSED: HOME={} is not a temp dir\nRESULT pass=false\n", home.display()),
                );
                nsapp.terminate(None);
                return;
            }
            blog(format!("smoke_start home={} tab={focused}", home.display()));
            app_delegate.show_route(Route::Terminal);
            // Second tab so "other tabs unaffected" is observable.
            if let Ok(mut slot) = app_delegate.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.add_tab();
                    t.focus_tab_at(1);
                }
            }
            let first = state.tabs.lock().first().map(|t| t.id.clone()).unwrap_or_default();
            touch(&first, "agent-one");
            touch(&first, "agent-two");
            next(WAIT);
        }
        1 => {
            let tabs = state.tabs.lock().clone();
            let (first, second) = (tabs[0].id.clone(), tabs[1].id.clone());
            let ok = count(&first) == 2 && count(&second) == 0;
            blog(format!("badge_shows_2 ok={ok} first={} second={}", count(&first), count(&second)));
            screenshot(main_wnum, &evidence.join("01-badge-2.png"));
            let _ = std::fs::remove_file(marker(&first, "agent-one"));
            next(WAIT);
        }
        2 => {
            let first = state.tabs.lock()[0].id.clone();
            blog(format!("badge_shows_1 ok={} count={}", count(&first) == 1, count(&first)));
            screenshot(main_wnum, &evidence.join("02-badge-1.png"));
            let _ = std::fs::remove_file(marker(&first, "agent-two"));
            next(WAIT);
        }
        3 => {
            let first = state.tabs.lock()[0].id.clone();
            blog(format!("badge_hidden_at_0 ok={} count={}", count(&first) == 0, count(&first)));
            screenshot(main_wnum, &evidence.join("03-badge-0.png"));
            // Stale (> 2 h) marker never shows.
            touch(&first, "old-agent");
            let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3 * 3600);
            if let Ok(f) = std::fs::File::options().write(true).open(marker(&first, "old-agent")) {
                let _ = f.set_modified(old);
            }
            // Tab-closed pruning: markers for the second tab, then close it via ×.
            let second = state.tabs.lock()[1].id.clone();
            touch(&second, "agent-x");
            next(WAIT);
        }
        4 => {
            let tabs = state.tabs.lock().clone();
            let (first, second) = (tabs[0].id.clone(), tabs[1].id.clone());
            blog(format!("stale_marker_pruned ok={} count={}", count(&first) == 0, count(&first)));
            blog(format!("second_tab_badge_only ok={} second={}", count(&second) == 1, count(&second)));
            screenshot(main_wnum, &evidence.join("04-second-tab-1.png"));
            if let Ok(mut slot) = app_delegate.ivars().terminal.try_borrow_mut() {
                if let Some(t) = slot.as_mut() {
                    t.close_tab_at(2);
                }
            }
            let gone = !root.join(&second).exists();
            blog(format!("closed_tab_markers_pruned ok={gone}"));
            // Orphan dir from a tab that no longer exists → pruned by the poll.
            touch("orphan-tab-id", "agent-z");
            next(WAIT);
        }
        5 => {
            let orphan_gone = !root.join("orphan-tab-id").exists();
            blog(format!("orphan_tab_dir_pruned_by_poll ok={orphan_gone}"));
            // Session change in a tab clears its set (FR3).
            let first = state.tabs.lock()[0].id.clone();
            touch(&first, "agent-s");
            state.record_agent_session(&first, "claude", "sess-one");
            touch(&first, "agent-s2");
            state.record_agent_session(&first, "claude", "sess-two");
            let cleared = !root.join(&first).exists();
            blog(format!("session_change_clears ok={cleared}"));
            let summary = BADGE_SMOKE_LOG.lock().clone();
            let pass = summary.lines().filter(|l| l.contains(" ok=")).all(|l| l.contains(" ok=true"));
            let _ = std::fs::write(evidence.join("SUMMARY.txt"), format!("{summary}RESULT pass={pass}\n"));
            eprintln!("paiku subagent-badge-smoke RESULT pass={pass}");
            nsapp.terminate(None);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_cwd_prefers_entry_then_workspace_then_home() {
        let dir = tempfile::tempdir().unwrap();
        let own = dir.path().join("own");
        let ws = dir.path().join("ws");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::create_dir_all(&ws).unwrap();
        let home = dir.path().join("home");
        assert_eq!(
            picker_launch_cwd(&own.display().to_string(), Some(&ws), &home),
            (own.clone(), false)
        );
        assert_eq!(picker_launch_cwd("/nope/gone", Some(&ws), &home), (ws.clone(), true));
        assert_eq!(picker_launch_cwd("", None, &home), (home.clone(), true));
        assert_eq!(
            picker_launch_cwd("/nope/gone", Some(Path::new("/also/gone")), &home),
            (home, true)
        );
    }

    #[test]
    fn smoke_refuses_non_temp_home() {
        assert!(smoke_home_is_temp(Path::new("/tmp/paiku-smoke-home")));
        assert!(smoke_home_is_temp(Path::new("/private/var/folders/x/T/h")));
        assert!(!smoke_home_is_temp(Path::new("/Users/someone")));
    }
}
