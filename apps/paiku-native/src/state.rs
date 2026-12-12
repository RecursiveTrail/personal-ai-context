//! Shared app state between AppKit UI and tokio host.

use paiku_host::session::{AppSession, SessionTab};
use paiku_host::{Host, Status};
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Terminal,
    Shelves,
    Skills,
    Connect,
}

impl Route {
    pub fn as_str(self) -> &'static str {
        match self {
            Route::Terminal => "terminal",
            Route::Shelves => "shelves",
            Route::Skills => "skills",
            Route::Connect => "connect",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "shelves" => Route::Shelves,
            "skills" => Route::Skills,
            "connect" => Route::Connect,
            _ => Route::Terminal,
        }
    }
}

#[derive(Clone)]
pub struct TabState {
    pub id: String,
    pub title: String,
    pub cwd: PathBuf,
    pub agent_kind: Option<String>,
    pub agent_session_id: Option<String>,
}

pub struct AppState {
    pub host: Arc<Host>,
    pub route: Mutex<Route>,
    pub workspace_cwd: Mutex<Option<PathBuf>>,
    pub tabs: Mutex<Vec<TabState>>,
    pub focused_tab_id: Mutex<Option<String>>,
    pub tree_open: Mutex<bool>,
    pub auto_resume: Mutex<bool>,
    /// Terminal preview tabs (workspace-relative); mirrored from TerminalController (FR5).
    pub open_previews: Mutex<Vec<String>>,
    pub active_preview: Mutex<Option<String>>,
    /// Pending agent resume injects (`tab_id`, command with trailing newline).
    /// Filled by schedule; drained on main thread after shell-ready delay (FR3).
    pub pending_resumes: Mutex<Vec<(String, String)>>,
    /// Process-lifetime resume keys (`tabId:sessionId`).
    pub resumed_agent_keys: Mutex<std::collections::HashSet<String>>,
    /// Tabs whose queued resume came from the session picker (⌘⇧O). These inject through the
    /// shell-ready gate even when `autoResumeAgentSessions` is off (picker FR9/FR11).
    pub picker_resume_tabs: Mutex<std::collections::HashSet<String>>,
    /// Every resume command actually typed into a PTY this process (`tab_id`, command) — QA.
    pub injected_resumes: Mutex<Vec<(String, String)>>,
    /// Saved Terminal folder that is no longer on disk. Launch shows the open-folder
    /// sheet once, then clears this. None when the user never chose a folder.
    pub missing_workspace: Mutex<Option<PathBuf>>,
}

impl AppState {
    pub fn new(host: Arc<Host>) -> Arc<Self> {
        // Prefer one-shot post-update restart state when present.
        let restart = paiku_host::restart_state::restart_state_path()
            .ok()
            .and_then(|p| paiku_host::restart_state::take_restart_state_at(&p).ok().flatten());
        let session = paiku_host::session::load_session();
        // session.json keeps tab ids + agent session ids (needed for resume); the
        // post-update restart snapshot only has titles/cwds. Prefer the session.
        let restart = restart.filter(|_| {
            session
                .as_ref()
                .map(|s| s.tabs.is_empty())
                .unwrap_or(true)
        });

        let (route, workspace, focused, tabs, auto_resume, open_previews, active_preview) =
            if let Some(restart) = restart {
                let route = Route::from_str(&restart.route);
                let tabs: Vec<TabState> = restart
                    .terminals
                    .into_iter()
                    .map(|t| TabState {
                        id: uuid::Uuid::new_v4().to_string(),
                        title: t.title,
                        cwd: t.cwd.map(PathBuf::from).unwrap_or_else(home_cwd),
                        agent_kind: None,
                        agent_session_id: None,
                    })
                    .collect();
                let focused = tabs
                    .get(restart.active_index)
                    .map(|t| t.id.clone())
                    .or_else(|| tabs.first().map(|t| t.id.clone()));
                // Terminal folder = explicit Open Terminal Folder root, never a tab cwd
                // (a tab may sit in $HOME — ⌘P must not index it).
                let workspace = session
                    .as_ref()
                    .and_then(|s| s.workspace_cwd.as_ref().map(PathBuf::from))
                    .or_else(|| {
                        paiku_host::terminal_prefs::load_prefs()
                            .workspace_cwd
                            .map(PathBuf::from)
                    });
                let auto_resume = session
                    .as_ref()
                    .map(|s| s.auto_resume_agent_sessions)
                    .unwrap_or(true);
                let open_previews = session
                    .as_ref()
                    .map(|s| s.open_previews.clone())
                    .unwrap_or_default();
                let active_preview = session.as_ref().and_then(|s| s.active_preview.clone());
                (
                    route,
                    workspace,
                    focused,
                    tabs,
                    auto_resume,
                    open_previews,
                    active_preview,
                )
            } else {
                let auto_resume = session
                    .as_ref()
                    .map(|s| s.auto_resume_agent_sessions)
                    .unwrap_or(true);
                let route = session
                    .as_ref()
                    .map(|s| Route::from_str(&s.route))
                    .unwrap_or(Route::Terminal);
                let mut workspace = session
                    .as_ref()
                    .and_then(|s| s.workspace_cwd.as_ref().map(PathBuf::from));
                // Fall back to terminal prefs when session snapshot lost the workspace
                // (e.g. another Paiku build overwrote session.json).
                if workspace.is_none() {
                    let prefs = paiku_host::terminal_prefs::load_prefs();
                    workspace = prefs.workspace_cwd.as_ref().map(PathBuf::from);
                }
                let focused = session.as_ref().and_then(|s| s.focused_tab_id.clone());
                let open_previews = session
                    .as_ref()
                    .map(|s| s.open_previews.clone())
                    .unwrap_or_default();
                let active_preview = session.as_ref().and_then(|s| s.active_preview.clone());
                let tabs = session
                    .as_ref()
                    .map(|s| {
                        s.tabs
                            .iter()
                            .map(|t| TabState {
                                id: t.id.clone(),
                                title: t.title.clone(),
                                cwd: t
                                    .cwd
                                    .as_ref()
                                    .map(PathBuf::from)
                                    .unwrap_or_else(|| workspace.clone().unwrap_or_else(home_cwd)),
                                agent_kind: t.agent_kind.clone(),
                                agent_session_id: t.agent_session_id.clone(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                // Merge hook session IDs onto tabs when missing.
                let tabs = merge_hooks_into_tabs(tabs);
                (
                    route,
                    workspace,
                    focused,
                    tabs,
                    auto_resume,
                    open_previews,
                    active_preview,
                )
            };

        let mut prefs = paiku_host::terminal_prefs::load_prefs();
        // A deleted or renamed Terminal folder must not be reused: the open panel
        // fails if it is pointed at a path that is not a directory.
        let saved = paiku_host::session::resolve_saved_workspace(
            workspace.as_ref().map(|p| p.display().to_string()).as_deref(),
        );
        let workspace = saved.open;
        let missing_workspace = saved.missing;
        let home = home_cwd();
        let mut tabs = tabs;
        for tab in &mut tabs {
            if !tab.cwd.is_dir() {
                tab.cwd = home.clone();
            }
        }
        let (open_previews, active_preview) = if missing_workspace.is_some() {
            (Vec::new(), None)
        } else {
            (open_previews, active_preview)
        };
        if missing_workspace.is_some() {
            prefs.workspace_cwd = None;
            let _ = paiku_host::terminal_prefs::save_prefs(&prefs);
        }
        // Explorer always present; Collapse/Expand changes width (Tree nav removed).
        let tree_open = true;
        let _ = prefs;

        let state = Arc::new(Self {
            host,
            route: Mutex::new(route),
            workspace_cwd: Mutex::new(workspace),
            tabs: Mutex::new(tabs),
            focused_tab_id: Mutex::new(focused),
            tree_open: Mutex::new(tree_open),
            auto_resume: Mutex::new(auto_resume),
            open_previews: Mutex::new(open_previews),
            active_preview: Mutex::new(active_preview),
            pending_resumes: Mutex::new(Vec::new()),
            resumed_agent_keys: Mutex::new(std::collections::HashSet::new()),
            picker_resume_tabs: Mutex::new(std::collections::HashSet::new()),
            injected_resumes: Mutex::new(Vec::new()),
            missing_workspace: Mutex::new(missing_workspace),
        });
        if state.missing_workspace.lock().is_some() {
            state.save_session();
        }
        state
    }

    /// Queue a one-shot resume command for `tab_id` if not already resumed this process.
    pub fn queue_agent_resume(&self, tab_id: &str, session_id: &str, command: &str) -> bool {
        let key = format!("{tab_id}:{session_id}");
        if !self.resumed_agent_keys.lock().insert(key) {
            return false;
        }
        self.pending_resumes
            .lock()
            .push((tab_id.to_string(), command.to_string()));
        true
    }

    /// Session picker launch: queue `command` once for `tab_id` regardless of the
    /// auto-resume pref. Marks the `tabId:sessionId` key so activate/poll never re-inject.
    pub fn queue_picker_resume(&self, tab_id: &str, session_id: &str, command: &str) -> bool {
        if !self.queue_agent_resume(tab_id, session_id, command) {
            return false;
        }
        self.picker_resume_tabs.lock().insert(tab_id.to_string());
        true
    }

    /// Mark `tabId:sessionId` as already resumed (a live capture: the agent is running in
    /// that tab right now, so typing a resume command into it would be wrong).
    pub fn mark_agent_resumed(&self, tab_id: &str, session_id: &str) {
        self.resumed_agent_keys
            .lock()
            .insert(format!("{tab_id}:{session_id}"));
    }

    pub fn take_pending_resumes(&self) -> Vec<(String, String)> {
        std::mem::take(&mut *self.pending_resumes.lock())
    }

    pub fn clear_resume_marks(&self) {
        self.resumed_agent_keys.lock().clear();
        self.pending_resumes.lock().clear();
    }

    pub fn note_resume_session(&self, tab_id: &str, session_id: &str) {
        let prefix = format!("{tab_id}:");
        let keep = format!("{tab_id}:{session_id}");
        self.resumed_agent_keys.lock().retain(|k| {
            if k.starts_with(&prefix) {
                k == &keep
            } else {
                true
            }
        });
    }

    /// Record an agent session for a tab (cmux-style hook store).
    /// Live path: called from hook-file poll / activate sync (FR2).
    pub fn record_agent_session(
        &self,
        tab_id: &str,
        agent_kind: &str,
        agent_session_id: &str,
    ) {
        {
            let mut tabs = self.tabs.lock();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id) else {
                return;
            };
            if tab.agent_kind.as_deref() == Some(agent_kind)
                && tab.agent_session_id.as_deref() == Some(agent_session_id)
            {
                return;
            }
            // Subagent badge FR3: a different session in this tab → drop its running set.
            if tab.agent_session_id.is_some() {
                paiku_host::agent_subagents::clear_tab(&home_cwd(), tab_id);
            }
            tab.agent_kind = Some(agent_kind.to_string());
            tab.agent_session_id = Some(agent_session_id.to_string());
        }
        let cwd = self
            .tabs
            .lock()
            .iter()
            .find(|t| t.id == tab_id)
            .map(|t| t.cwd.display().to_string());
        let _ = paiku_host::session::upsert_hook_session(
            agent_kind,
            paiku_host::session::HookSessionEntry {
                agent_session_id: agent_session_id.to_string(),
                tab_id: Some(tab_id.to_string()),
                cwd,
                lifecycle: Some("running".into()),
            },
        );
        self.save_session();
    }

    /// Merge `~/.paiku/*-hook-sessions.json` onto matching tabs (tabId, else cwd).
    /// Returns number of tabs updated. Debounce callers ≥250ms (PR1).
    pub fn sync_hooks_from_disk(&self) -> usize {
        let hints: Vec<paiku_host::agent_hooks::TabHint> = self
            .tabs
            .lock()
            .iter()
            .map(|t| paiku_host::agent_hooks::TabHint {
                id: t.id.clone(),
                cwd: Some(t.cwd.display().to_string()),
                agent_session_id: t.agent_session_id.clone(),
            })
            .collect();
        let associations = paiku_host::agent_hooks::associations_from_hook_files(&hints);
        let n = associations.len();
        for a in associations {
            self.record_agent_session(&a.tab_id, &a.agent_kind, &a.agent_session_id);
        }
        n
    }

    pub fn status(&self) -> Status {
        self.host.status()
    }

    pub fn snapshot_session(&self) -> AppSession {
        let tabs = self
            .tabs
            .lock()
            .iter()
            .map(|t| SessionTab {
                id: t.id.clone(),
                title: t.title.clone(),
                cwd: Some(t.cwd.display().to_string()),
                agent_kind: t.agent_kind.clone(),
                agent_session_id: t.agent_session_id.clone(),
            })
            .collect();
        AppSession {
            workspace_cwd: self
                .workspace_cwd
                .lock()
                .as_ref()
                .map(|p| p.display().to_string()),
            focused_tab_id: self.focused_tab_id.lock().clone(),
            tabs,
            route: self.route.lock().as_str().to_string(),
            auto_resume_agent_sessions: *self.auto_resume.lock(),
            open_previews: self.open_previews.lock().clone(),
            active_preview: self.active_preview.lock().clone(),
        }
    }

    pub fn save_session(&self) {
        let _ = paiku_host::session::save_session(&self.snapshot_session());
    }
}

pub fn home_cwd() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn merge_hooks_into_tabs(mut tabs: Vec<TabState>) -> Vec<TabState> {
    let hints: Vec<paiku_host::agent_hooks::TabHint> = tabs
        .iter()
        .map(|t| paiku_host::agent_hooks::TabHint {
            id: t.id.clone(),
            cwd: Some(t.cwd.display().to_string()),
            agent_session_id: t.agent_session_id.clone(),
        })
        .collect();
    for a in paiku_host::agent_hooks::associations_from_hook_files(&hints) {
        if let Some(tab) = tabs.iter_mut().find(|t| t.id == a.tab_id) {
            if tab.agent_session_id.is_none() {
                tab.agent_kind = Some(a.agent_kind);
                tab.agent_session_id = Some(a.agent_session_id);
            }
        }
    }
    tabs
}
