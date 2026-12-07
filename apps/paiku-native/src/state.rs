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
}

impl AppState {
    pub fn new(host: Arc<Host>) -> Arc<Self> {
        // Prefer one-shot post-update restart state when present.
        let restart = paiku_host::restart_state::restart_state_path()
            .ok()
            .and_then(|p| paiku_host::restart_state::take_restart_state_at(&p).ok().flatten());
        let session = paiku_host::session::load_session();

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
                let workspace = tabs.first().map(|t| t.cwd.clone());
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

        let prefs = paiku_host::terminal_prefs::load_prefs();
        // Explorer always present; Collapse/Expand changes width (Tree nav removed).
        let tree_open = true;
        let _ = prefs;

        Arc::new(Self {
            host,
            route: Mutex::new(route),
            workspace_cwd: Mutex::new(workspace),
            tabs: Mutex::new(tabs),
            focused_tab_id: Mutex::new(focused),
            tree_open: Mutex::new(tree_open),
            auto_resume: Mutex::new(auto_resume),
            open_previews: Mutex::new(open_previews),
            active_preview: Mutex::new(active_preview),
        })
    }

    /// Record an agent session for a tab (cmux-style hook store).
    pub fn record_agent_session(
        &self,
        tab_id: &str,
        agent_kind: &str,
        agent_session_id: &str,
    ) {
        if let Some(tab) = self.tabs.lock().iter_mut().find(|t| t.id == tab_id) {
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

    /// Replace in-memory workspace/tabs from a previous-session snapshot (⌘⇧O).
    pub fn apply_restored_session(&self, prev: &AppSession) {
        *self.workspace_cwd.lock() = prev.workspace_cwd.as_ref().map(PathBuf::from);
        *self.focused_tab_id.lock() = prev.focused_tab_id.clone();
        *self.auto_resume.lock() = prev.auto_resume_agent_sessions;
        if !prev.route.is_empty() {
            *self.route.lock() = Route::from_str(&prev.route);
        }
        let mut tabs = self.tabs.lock();
        tabs.clear();
        for t in &prev.tabs {
            tabs.push(TabState {
                id: t.id.clone(),
                title: t.title.clone(),
                cwd: t
                    .cwd
                    .as_ref()
                    .map(PathBuf::from)
                    .unwrap_or_else(home_cwd),
                agent_kind: t.agent_kind.clone(),
                agent_session_id: t.agent_session_id.clone(),
            });
        }
        if self.focused_tab_id.lock().is_none() {
            *self.focused_tab_id.lock() = tabs.first().map(|t| t.id.clone());
        }
        // Keep terminal prefs workspace in sync so relaunch / other surfaces match.
        let mut prefs = paiku_host::terminal_prefs::load_prefs();
        prefs.workspace_cwd = prev.workspace_cwd.clone();
        let _ = paiku_host::terminal_prefs::save_prefs(&prefs);
        *self.tree_open.lock() = true;
        *self.open_previews.lock() = prev.open_previews.clone();
        *self.active_preview.lock() = prev.active_preview.clone();
    }
}

pub fn home_cwd() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn merge_hooks_into_tabs(mut tabs: Vec<TabState>) -> Vec<TabState> {
    for agent in ["claude", "codex", "cursor"] {
        let hooks = paiku_host::session::load_hook_sessions(agent);
        for entry in hooks.entries {
            if let Some(tab_id) = &entry.tab_id {
                if let Some(tab) = tabs.iter_mut().find(|t| &t.id == tab_id) {
                    if tab.agent_session_id.is_none() {
                        tab.agent_kind = Some(agent.to_string());
                        tab.agent_session_id = Some(entry.agent_session_id.clone());
                    }
                }
            }
        }
    }
    tabs
}
