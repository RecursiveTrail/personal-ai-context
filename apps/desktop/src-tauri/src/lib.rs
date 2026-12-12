pub mod paiku_config;
pub mod clipboard;
pub mod fs_write;
pub mod http;
pub mod mcp;
pub mod mcp_connect;
pub mod pack;
pub mod skill_links;
pub mod skills;
pub mod store;
pub mod sync;
pub mod terminal;
pub mod terminal_surface;
#[cfg(target_os = "macos")]
pub mod terminal_workbench;
#[cfg(ghostty_kit)]
pub mod ghostty_sys;
#[cfg(ghostty_kit)]
pub mod ghostty_ffi;
#[cfg(ghostty_kit)]
pub mod ghostty_surface;
pub mod restart_state;
pub mod terminal_prefs;
pub mod updater;
pub mod watch;
pub mod workspace_fs;

use pack::types::Note;
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use store::{Store, UpsertInput};
use tauri::menu::{Menu, MenuItemBuilder, MenuItemKind, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use skills::{Skill, SkillInput, SkillsStore};
use terminal::{SessionInfo, TerminalSessions};
use terminal_surface::{SurfaceBounds, SurfaceHub};
use restart_state::RestartState;
use terminal_prefs::TerminalPrefs;
use workspace_fs::{DirEntry, FileContent};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

/// Suggested shelf names for the desk UI (not created on disk until a note is saved).
pub const DEFAULT_SHELVES: [&str; 6] = paiku_config::SUGGESTED_SHELVES;

pub const DEFAULT_HTTP_ADDR: &str = "127.0.0.1:8787";

/// Default pack root: `~/Paiku`.
pub fn default_pack_dir() -> Result<PathBuf, String> {
    paiku_config::default_pack_dir()
}

/// Ensure the pack root directory exists. Shelf folders are created when notes are saved.
pub fn ensure_pack_layout(pack: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(pack)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub pack_path: String,
    pub notes: usize,
    pub http_addr: String,
}

/// Human edit from the desk UI; applied to the pack immediately (no approval queue).
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NoteInput {
    pub id: Option<String>,
    pub title: String,
    pub shelf: String,
    pub body: String,
    pub tags: Option<Vec<String>>,
}

/// Running host services: shared store, HTTP server, and the pack watcher.
pub struct Host {
    store: Arc<RwLock<Store>>,
    pack_path: Mutex<PathBuf>,
    watcher: Mutex<JoinHandle<()>>,
    http: JoinHandle<()>,
    http_addr: SocketAddr,
}

impl Host {
    /// Bootstrap `pack`, bind HTTP on `bind`, and start the watcher. Needs a tokio runtime.
    pub async fn start(pack: PathBuf, bind: SocketAddr) -> Result<Self, String> {
        ensure_pack_layout(&pack).map_err(|e| format!("cannot create {}: {e}", pack.display()))?;
        let store = Arc::new(RwLock::new(
            Store::load(pack.clone()).map_err(|e| e.to_string())?,
        ));
        let listener = TcpListener::bind(bind)
            .await
            .map_err(|e| format!("cannot bind {bind}: {e}"))?;
        let http_addr = listener.local_addr().map_err(|e| e.to_string())?;
        let http = tokio::spawn({
            let store = store.clone();
            async move {
                if let Err(error) = http::serve_listener(store, listener).await {
                    eprintln!("http server stopped: {error}");
                }
            }
        });
        let watcher = watch::spawn_watcher(pack.clone(), store.clone());
        Ok(Self {
            store,
            pack_path: Mutex::new(pack),
            watcher: Mutex::new(watcher),
            http,
            http_addr,
        })
    }

    pub fn list_shelves(&self) -> Vec<String> {
        self.store.read().list_shelves()
    }

    pub fn list_notes(&self, shelf: Option<&str>) -> Vec<Note> {
        let notes = self.store.read().all_notes();
        match shelf {
            Some(shelf) => notes.into_iter().filter(|n| n.shelf == shelf).collect(),
            None => notes,
        }
    }

    pub fn get_note(&self, id_or_path: &str) -> Option<Note> {
        self.store.read().get_note(id_or_path)
    }

    /// Human write: goes straight to the store (never queued).
    pub fn upsert_note(&self, input: NoteInput) -> Result<Note, String> {
        self.store
            .write()
            .upsert_note(UpsertInput {
                id: input.id,
                title: input.title,
                shelf: input.shelf,
                body: input.body,
                tags: input.tags,
                updated: None,
                created: None,
            })
            .map_err(|e| e.to_string())
    }

    /// Human delete: immediate. Returns whether a note was removed.
    pub fn delete_note(&self, id_or_path: &str) -> Result<bool, String> {
        self.store
            .write()
            .delete_note(id_or_path)
            .map_err(|e| e.to_string())
    }

    fn skills_store(&self) -> SkillsStore {
        SkillsStore::new(self.pack_path.lock().clone())
    }

    pub fn list_skills(&self) -> Result<Vec<Skill>, String> {
        self.skills_store().list_skills()
    }

    pub fn get_skill(&self, id_or_path: &str) -> Result<Option<Skill>, String> {
        self.skills_store().get_skill(id_or_path)
    }

    pub fn upsert_skill(&self, input: SkillInput) -> Result<Skill, String> {
        self.skills_store().upsert_skill(input)
    }

    pub fn delete_skill(&self, id_or_path: &str) -> Result<bool, String> {
        self.skills_store().delete_skill(id_or_path)
    }

    pub fn status(&self) -> Status {
        Status {
            pack_path: self.pack_path.lock().display().to_string(),
            notes: self.store.read().note_count(),
            http_addr: self.http_addr.to_string(),
        }
    }

    /// Switch to another pack: bootstrap it, swap the shared store (HTTP keeps serving the
    /// same handle), and restart the watcher. On failure the current pack stays active.
    pub fn set_pack_path(&self, path: &str) -> Result<Status, String> {
        if path.trim().is_empty() {
            return Err("pack path must not be empty".into());
        }
        let pack = PathBuf::from(path);
        ensure_pack_layout(&pack).map_err(|e| format!("cannot create {}: {e}", pack.display()))?;
        let fresh = Store::load(pack.clone()).map_err(|e| e.to_string())?;
        *self.store.write() = fresh;
        let mut watcher = self.watcher.lock();
        watcher.abort();
        *watcher = watch::spawn_watcher(pack.clone(), self.store.clone());
        *self.pack_path.lock() = pack;
        drop(watcher);
        Ok(self.status())
    }

    pub fn link_skill(&self, skill_id: &str, target_dir: &str) -> Result<skill_links::SkillLink, String> {
        let pack = self.pack_path.lock().clone();
        skill_links::link_skill(&pack, &self.skills_store(), skill_id, target_dir)
    }

    pub fn unlink_skill(&self, skill_id: &str, link_path: &str) -> Result<bool, String> {
        skill_links::unlink_skill(skill_id, link_path)
    }

    pub fn list_skill_links(&self, skill_id: &str) -> Result<Vec<skill_links::SkillLink>, String> {
        let skill = self
            .get_skill(skill_id)?
            .ok_or_else(|| format!("skill not found: {skill_id}"))?;
        let pack = self.pack_path.lock().clone();
        Ok(skill_links::list_links_for(skill_id, &pack, &skill.path))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.http.abort();
        self.watcher.lock().abort();
    }
}

#[tauri::command]
async fn get_status(host: State<'_, Host>) -> Result<Status, String> {
    Ok(host.status())
}

#[tauri::command]
async fn set_pack_path(host: State<'_, Host>, path: String) -> Result<Status, String> {
    let status = host.set_pack_path(&path)?;
    paiku_config::set_pack_path_persisted(Path::new(&status.pack_path))?;
    Ok(status)
}

#[tauri::command]
async fn list_shelves(host: State<'_, Host>) -> Result<Vec<String>, String> {
    Ok(host.list_shelves())
}

#[tauri::command]
async fn list_notes(host: State<'_, Host>, shelf: Option<String>) -> Result<Vec<Note>, String> {
    Ok(host.list_notes(shelf.as_deref()))
}

#[tauri::command]
async fn get_note(host: State<'_, Host>, id_or_path: String) -> Result<Option<Note>, String> {
    Ok(host.get_note(&id_or_path))
}

#[tauri::command]
async fn upsert_note(host: State<'_, Host>, input: NoteInput) -> Result<Note, String> {
    host.upsert_note(input)
}

#[tauri::command]
async fn delete_note(host: State<'_, Host>, id_or_path: String) -> Result<bool, String> {
    host.delete_note(&id_or_path)
}

#[tauri::command]
async fn list_skills(host: State<'_, Host>) -> Result<Vec<Skill>, String> {
    host.list_skills()
}

#[tauri::command]
async fn get_skill(host: State<'_, Host>, id_or_path: String) -> Result<Option<Skill>, String> {
    host.get_skill(&id_or_path)
}

#[tauri::command]
async fn upsert_skill(host: State<'_, Host>, input: SkillInput) -> Result<Skill, String> {
    host.upsert_skill(input)
}

#[tauri::command]
async fn delete_skill(host: State<'_, Host>, id_or_path: String) -> Result<bool, String> {
    host.delete_skill(&id_or_path)
}

#[tauri::command]
async fn link_skill(
    host: State<'_, Host>,
    skill_id: String,
    target_dir: String,
) -> Result<skill_links::SkillLink, String> {
    host.link_skill(&skill_id, &target_dir)
}

#[tauri::command]
async fn unlink_skill(
    host: State<'_, Host>,
    skill_id: String,
    link_path: String,
) -> Result<bool, String> {
    host.unlink_skill(&skill_id, &link_path)
}

#[tauri::command]
async fn list_skill_links(
    host: State<'_, Host>,
    skill_id: String,
) -> Result<Vec<skill_links::SkillLink>, String> {
    host.list_skill_links(&skill_id)
}

#[tauri::command]
async fn open_pack_folder(host: State<'_, Host>) -> Result<(), String> {
    let path = host.pack_path.lock().clone();
    open_path_in_file_manager(&path)
}

#[tauri::command]
async fn pick_pack_folder(
    app: AppHandle,
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<Option<Status>, String> {
    let picked = pick_folder_dialog_titled(&app, Some(&window), "Choose Pack Folder").await?;
    let Some(path) = picked else {
        return Ok(None);
    };
    let status = host.set_pack_path(&path)?;
    paiku_config::set_pack_path_persisted(Path::new(&status.pack_path))?;
    Ok(Some(status))
}

/// Native folder picker for skill Link to… (does not change the pack).
#[tauri::command]
async fn pick_link_folder(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<String>, String> {
    pick_folder_dialog_titled(&app, Some(&window), "Link Skill Into Folder").await
}

fn open_path_in_file_manager(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to open pack folder: {e}"))?;
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to open pack folder: {e}"))?;
        return Ok(());
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to open pack folder: {e}"))?;
        Ok(())
    }
}

#[tauri::command]
async fn mcp_connect_info(host: State<'_, Host>) -> Result<mcp_connect::McpConnectInfo, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe
        .parent()
        .ok_or_else(|| "cannot resolve executable directory".to_string())?;
    mcp_connect::resolve_mcp_connect_info(dir, &host.status().pack_path)
}

// Terminal commands are async so they run off the main thread: a blocking PTY
// write must never freeze the UI.
#[tauri::command]
async fn terminal_list(
    sessions: State<'_, Arc<TerminalSessions>>,
) -> Result<Vec<SessionInfo>, String> {
    Ok(sessions.list())
}

/// Workspace folder from prefs when it is an absolute existing directory; otherwise home.
fn resolve_create_cwd(prefs: &TerminalPrefs) -> PathBuf {
    if let Some(ref p) = prefs.workspace_cwd {
        let path = PathBuf::from(p);
        if path.is_absolute() && path.is_dir() {
            return path;
        }
        eprintln!(
            "terminal: workspace folder {} is not an absolute directory; using home",
            path.display()
        );
    }
    terminal::home_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Validate the theme and normalize a blank workspace folder to `None`.
fn normalize_prefs(prefs: TerminalPrefs) -> Result<TerminalPrefs, String> {
    let theme = terminal_prefs::validate_theme(&prefs.theme)?;
    let workspace_cwd = prefs
        .workspace_cwd
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty());
    Ok(TerminalPrefs {
        workspace_cwd,
        theme,
        file_tree_open: prefs.file_tree_open,
        workbench_theme_id: if prefs.workbench_theme_id.trim().is_empty() {
            "paiku-soft".into()
        } else {
            prefs.workbench_theme_id
        },
        editor_theme_id: if prefs.editor_theme_id.trim().is_empty() {
            "paiku-soft".into()
        } else {
            prefs.editor_theme_id
        },
        clipboard_access: terminal_prefs::normalize_clipboard_access(&prefs.clipboard_access),
        workbench_font_size: prefs.workbench_font_size.clamp(11, 18),
        editor_font_size: prefs.editor_font_size.clamp(11, 24),
    })
}

fn require_workspace_root(prefs: &TerminalPrefs) -> Result<PathBuf, String> {
    let Some(ref p) = prefs.workspace_cwd else {
        return Err("no workspace folder open".into());
    };
    let path = PathBuf::from(p);
    if path.is_absolute() && path.is_dir() {
        Ok(path)
    } else {
        Err(format!("workspace folder is not a directory: {p}"))
    }
}

#[tauri::command]
async fn list_workspace_dir(
    prefs: State<'_, Arc<Mutex<TerminalPrefs>>>,
    relative_path: String,
) -> Result<Vec<DirEntry>, String> {
    let root = require_workspace_root(&prefs.lock())?;
    workspace_fs::list_dir(&root, &relative_path)
}

#[tauri::command]
async fn read_workspace_file(
    prefs: State<'_, Arc<Mutex<TerminalPrefs>>>,
    relative_path: String,
) -> Result<FileContent, String> {
    let root = require_workspace_root(&prefs.lock())?;
    workspace_fs::read_file(&root, &relative_path)
}

#[tauri::command]
async fn resolve_workspace_path(
    relative_path: String,
    prefs: State<'_, Arc<Mutex<TerminalPrefs>>>,
) -> Result<String, String> {
    let root = require_workspace_root(&prefs.lock())?;
    let abs = workspace_fs::resolve_under_root(&root, &relative_path)?;
    Ok(abs.to_string_lossy().into_owned())
}

#[tauri::command]
fn read_clipboard_text() -> Result<String, String> {
    clipboard::read_text()
}

#[tauri::command]
fn write_clipboard_text(text: String) -> Result<(), String> {
    clipboard::write_text(text)
}

#[tauri::command]
async fn reveal_workspace_path(
    relative_path: String,
    prefs: State<'_, Arc<Mutex<TerminalPrefs>>>,
) -> Result<(), String> {
    let root = require_workspace_root(&prefs.lock())?;
    let abs = workspace_fs::resolve_under_root(&root, &relative_path)?;
    let (prog, args) = workspace_fs::reveal_command(&abs)?;
    std::process::Command::new(prog)
        .args(args)
        .spawn()
        .map_err(|e| format!("reveal failed: {e}"))?;
    Ok(())
}

/// Consume one-shot post-update restart state (load + delete file).
#[tauri::command]
async fn take_restart_state() -> Result<Option<RestartState>, String> {
    restart_state::take_restart_state_at(&restart_state::restart_state_path()?)
}

/// Persist restart state before install & relaunch (`~/.paiku/paiku-restart.json`).
#[tauri::command]
async fn save_restart_state(state: RestartState) -> Result<(), String> {
    restart_state::save_restart_state(&restart_state::restart_state_path()?, &state)
}

#[tauri::command]
async fn get_terminal_prefs(
    prefs: State<'_, Arc<Mutex<TerminalPrefs>>>,
) -> Result<TerminalPrefs, String> {
    Ok(prefs.lock().clone())
}

#[tauri::command]
async fn set_terminal_prefs(
    app: AppHandle,
    state: State<'_, Arc<Mutex<TerminalPrefs>>>,
    sessions: State<'_, Arc<TerminalSessions>>,
    prefs: TerminalPrefs,
) -> Result<TerminalPrefs, String> {
    let next = normalize_prefs(prefs)?;
    let mut guard = state.lock();
    terminal_prefs::save_prefs(&next)?;
    *guard = next.clone();
    drop(guard);
    #[cfg(target_os = "macos")]
    terminal_workbench::refresh_workspace(&*state, &*sessions);
    let _ = app;
    Ok(next)
}

#[tauri::command]
async fn clear_workspace_folder(
    app: AppHandle,
    prefs: State<'_, Arc<Mutex<TerminalPrefs>>>,
    sessions: State<'_, Arc<TerminalSessions>>,
) -> Result<TerminalPrefs, String> {
    let mut guard = prefs.lock();
    let mut next = guard.clone();
    next.workspace_cwd = None;
    terminal_prefs::save_prefs(&next)?;
    *guard = next.clone();
    let snapshot = next.clone();
    drop(guard);
    #[cfg(target_os = "macos")]
    terminal_workbench::refresh_workspace(&*prefs, &*sessions);
    let _ = app.emit(PREFS_EVENT, snapshot.clone());
    Ok(snapshot)
}

#[tauri::command]
async fn terminal_cd(
    sessions: State<'_, Arc<TerminalSessions>>,
    surface: State<'_, Arc<SurfaceHub>>,
    id: String,
    path: Option<String>,
) -> Result<(), String> {
    let path_buf = path.as_ref().map(PathBuf::from);
    sessions.set_cwd(&id, path_buf.as_deref())?;
    let cmd = terminal::cd_command(path_buf.as_deref());
    // Ghostty-owned shell: inject cd into the visible surface (same process user sees).
    if surface.inject_text(&id, &cmd) {
        return Ok(());
    }
    sessions.write(&id, &cmd)
}

#[tauri::command]
async fn terminal_create(
    app: AppHandle,
    sessions: State<'_, Arc<TerminalSessions>>,
    prefs: State<'_, Arc<Mutex<TerminalPrefs>>>,
    cols: u16,
    rows: u16,
) -> Result<SessionInfo, String> {
    let cwd = resolve_create_cwd(&prefs.lock());
    sessions.create(Some(app), cols, rows, &cwd)
}

#[tauri::command]
async fn terminal_write(
    sessions: State<'_, Arc<TerminalSessions>>,
    surface: State<'_, Arc<SurfaceHub>>,
    id: String,
    data: String,
) -> Result<(), String> {
    // Ghostty owns the visible shell — inject there so agents/paste land on-screen.
    if surface.inject_text(&id, &data) {
        return Ok(());
    }
    sessions.write(&id, &data)
}

#[tauri::command]
async fn terminal_resize(
    sessions: State<'_, Arc<TerminalSessions>>,
    id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    sessions.resize(&id, cols, rows)
}

#[tauri::command]
async fn terminal_close(
    app: AppHandle,
    sessions: State<'_, Arc<TerminalSessions>>,
    surface: State<'_, Arc<SurfaceHub>>,
    id: String,
) -> Result<(), String> {
    surface.drop_session(&app, &id);
    sessions.close(&id)
}

#[tauri::command]
fn terminal_surface_set_bounds(
    app: AppHandle,
    window: WebviewWindow,
    sessions: State<'_, Arc<TerminalSessions>>,
    surface: State<'_, Arc<SurfaceHub>>,
    bounds: SurfaceBounds,
) -> bool {
    #[cfg(target_os = "macos")]
    if terminal_workbench::is_route_active() {
        // Native workbench owns the grid — ignore React overlay bounds.
        return true;
    }
    surface.apply_bounds(&app, &window, &sessions, bounds)
}

/// Show/hide the native macOS Terminal workbench (hides WKWebView while active).
/// Returns true when the native workbench handled the route.
/// `chromeObscured` is accepted for API compat but ignored on macOS — Update uses a
/// native screen over Ghostty instead of swapping WKWebView back in.
#[tauri::command]
fn terminal_route_set_active(
    app: AppHandle,
    window: WebviewWindow,
    sessions: State<'_, Arc<TerminalSessions>>,
    surface: State<'_, Arc<SurfaceHub>>,
    prefs: State<'_, Arc<Mutex<TerminalPrefs>>>,
    active: bool,
    #[allow(non_snake_case)]
    chromeObscured: Option<bool>,
) -> bool {
    let chrome_obscured = chromeObscured.unwrap_or(false);
    #[cfg(target_os = "macos")]
    {
        terminal_workbench::set_route_active(
            &app,
            &window,
            &sessions,
            &surface,
            &prefs,
            active,
            chrome_obscured,
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, window, sessions, surface, prefs, active, chrome_obscured);
        false
    }
}

/// Open Update UI: native screen when Terminal workbench is active, else React dialog.
#[tauri::command]
fn open_update_ui(app: AppHandle) {
    #[cfg(target_os = "macos")]
    if terminal_workbench::try_open_update_screen() {
        return;
    }
    let _ = app.emit(UPDATER_OPEN_EVENT, ());
}

#[tauri::command]
fn terminal_surface_paste(
    sessions: State<'_, Arc<TerminalSessions>>,
    surface: State<'_, Arc<SurfaceHub>>,
    id: String,
) {
    surface.paste(&sessions, &id);
}

/// Menu item id for File → Open Terminal Folder….
const MENU_OPEN_FOLDER: &str = "open-folder";
/// Menu item id for File → Change Pack Folder….
const MENU_CHANGE_PACK: &str = "change-pack-folder";
/// Menu item id for Paiku/Help → Preferences… (after Check for Updates…).
const MENU_PREFERENCES: &str = "preferences";
/// Menu item id for Paiku (app) → Check for Updates… (below About on macOS).
const MENU_CHECK_UPDATES: &str = "check-updates";
/// Menu item id for View → Open Pack Folder.
const MENU_OPEN_PACK: &str = "open-pack-folder";
/// Event carrying the full `TerminalPrefs` payload after prefs change.
const PREFS_EVENT: &str = "terminal://prefs";
/// Event asking the UI to open the preferences (theme) dialog.
const OPEN_PREFERENCES_EVENT: &str = "terminal://open-preferences";
/// Frontend opens the in-app update dialog.
const UPDATER_OPEN_EVENT: &str = "updater://open";

/// Apply a dialog result: `None` (cancel) leaves prefs untouched; `Some` sets
/// `workspace_cwd`, persists via `save`, and returns the new snapshot. On save failure
/// the in-memory prefs are not changed.
fn apply_picked_folder(
    prefs: &Mutex<TerminalPrefs>,
    picked: Option<String>,
    save: impl FnOnce(&TerminalPrefs) -> Result<(), String>,
) -> Result<Option<(String, TerminalPrefs)>, String> {
    let Some(path) = picked else {
        return Ok(None);
    };
    let mut guard = prefs.lock();
    let mut next = guard.clone();
    next.workspace_cwd = Some(path.clone());
    save(&next)?;
    *guard = next.clone();
    Ok(Some((path, next)))
}

/// Show the native folder picker without blocking the caller's thread.
async fn pick_folder_dialog_titled(
    app: &AppHandle,
    parent: Option<&WebviewWindow>,
    title: &str,
) -> Result<Option<String>, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dialog = app.dialog().file().set_title(title);
    if let Some(window) = parent {
        dialog = dialog.set_parent(window);
    }
    dialog.pick_folder(move |picked| {
        let _ = tx.send(picked);
    });
    match rx.await.map_err(|e| format!("folder dialog closed: {e}"))? {
        None => Ok(None),
        Some(path) => {
            let path = path.into_path().map_err(|e| e.to_string())?;
            Ok(Some(path.to_string_lossy().into_owned()))
        }
    }
}

async fn pick_workspace_folder_impl(
    app: &AppHandle,
    prefs: &Mutex<TerminalPrefs>,
    parent: Option<&WebviewWindow>,
) -> Result<Option<String>, String> {
    let picked = pick_folder_dialog_titled(app, parent, "Open Terminal Folder").await?;
    let Some((path, snapshot)) = apply_picked_folder(prefs, picked, terminal_prefs::save_prefs)?
    else {
        return Ok(None);
    };
    let _ = app.emit(PREFS_EVENT, snapshot);
    #[cfg(target_os = "macos")]
    if let (Some(prefs_state), Some(sessions)) = (
        app.try_state::<Arc<Mutex<TerminalPrefs>>>(),
        app.try_state::<Arc<TerminalSessions>>(),
    ) {
        terminal_workbench::refresh_workspace(&prefs_state, &sessions);
    }
    Ok(Some(path))
}

/// Open a native folder picker and store the choice as the terminal workspace folder.
/// Cancel returns `None` and changes nothing.
#[tauri::command]
async fn pick_workspace_folder(
    app: AppHandle,
    window: WebviewWindow,
    prefs: State<'_, Arc<Mutex<TerminalPrefs>>>,
) -> Result<Option<String>, String> {
    pick_workspace_folder_impl(&app, &prefs, Some(&window)).await
}

/// Insert **Check for Updates…** into the macOS app menu directly below About.
fn insert_check_updates_in_app_menu(
    app_menu: &tauri::menu::Submenu<tauri::Wry>,
    check_updates: &impl tauri::menu::IsMenuItem<tauri::Wry>,
) -> tauri::Result<()> {
    let items = app_menu.items()?;
    let about_idx = items.iter().position(|item| match item {
        MenuItemKind::MenuItem(mi) => mi
            .text()
            .map(|t| t.starts_with("About "))
            .unwrap_or(false),
        MenuItemKind::Predefined(pi) => pi
            .text()
            .map(|t| t.starts_with("About "))
            .unwrap_or(false),
        _ => false,
    });
    match about_idx {
        Some(idx) => app_menu.insert(check_updates, idx + 1)?,
        None => app_menu.prepend(check_updates)?,
    }
    Ok(())
}

/// Insert **Preferences…** immediately after **Check for Updates…** on Paiku/Help.
fn insert_after_check_updates(
    submenu: &tauri::menu::Submenu<tauri::Wry>,
    prefs: &impl tauri::menu::IsMenuItem<tauri::Wry>,
) -> tauri::Result<()> {
    let items = submenu.items()?;
    let updates_idx = items.iter().position(|item| match item {
        MenuItemKind::MenuItem(mi) => {
            mi.id().as_ref() == MENU_CHECK_UPDATES
                || mi
                    .text()
                    .map(|t| t == "Check for Updates…")
                    .unwrap_or(false)
        }
        _ => false,
    });
    match updates_idx {
        Some(idx) => submenu.insert(prefs, idx + 1)?,
        None => submenu.append(prefs)?,
    }
    Ok(())
}

/// Default app menu: File (terminal/pack) + View (open pack); Check for Updates and
/// Preferences under Paiku (macOS) or Help (other).
fn build_app_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::default(app)?;
    let open = MenuItemBuilder::with_id(MENU_OPEN_FOLDER, "Open Terminal Folder…")
        .accelerator("CmdOrCtrl+O")
        .build(app)?;
    let change_pack =
        MenuItemBuilder::with_id(MENU_CHANGE_PACK, "Change Pack Folder…").build(app)?;
    let prefs = MenuItemBuilder::with_id(MENU_PREFERENCES, "Preferences…")
        .accelerator("CmdOrCtrl+,")
        .build(app)?;
    let check_updates =
        MenuItemBuilder::with_id(MENU_CHECK_UPDATES, "Check for Updates…").build(app)?;
    let open_pack = MenuItemBuilder::with_id(MENU_OPEN_PACK, "Open Pack Folder").build(app)?;

    let mut file_found = false;
    let mut view_found = false;
    let mut updates_placed = false;
    for item in menu.items()? {
        if let MenuItemKind::Submenu(sub) = item {
            let title = sub.text()?;
            match title.as_str() {
                "File" => {
                    sub.prepend(&change_pack)?;
                    sub.prepend(&open)?;
                    file_found = true;
                }
                "View" => {
                    sub.prepend(&open_pack)?;
                    view_found = true;
                }
                "Help" if !cfg!(target_os = "macos") => {
                    sub.prepend(&check_updates)?;
                    insert_after_check_updates(&sub, &prefs)?;
                    updates_placed = true;
                }
                // macOS app menu is named after the product ("Paiku").
                name if cfg!(target_os = "macos")
                    && (name == "Paiku" || name.eq_ignore_ascii_case("paiku")) =>
                {
                    insert_check_updates_in_app_menu(&sub, &check_updates)?;
                    insert_after_check_updates(&sub, &prefs)?;
                    updates_placed = true;
                }
                _ => {}
            }
        }
    }
    if !file_found {
        let file = SubmenuBuilder::new(app, "File")
            .item(&open)
            .item(&change_pack)
            .build()?;
        menu.insert(&file, if cfg!(target_os = "macos") { 1 } else { 0 })?;
    }
    if !view_found {
        let view = SubmenuBuilder::new(app, "View").item(&open_pack).build()?;
        let insert_at = if cfg!(target_os = "macos") { 3 } else { 1 };
        menu.insert(&view, insert_at)?;
    }
    if !updates_placed {
        if cfg!(target_os = "macos") {
            // Fallback: insert updates + prefs onto the first submenu (app menu).
            if let Some(MenuItemKind::Submenu(sub)) = menu.items()?.into_iter().next() {
                insert_check_updates_in_app_menu(&sub, &check_updates)?;
                insert_after_check_updates(&sub, &prefs)?;
            }
        } else {
            let help = SubmenuBuilder::new(app, "Help")
                .item(&check_updates)
                .item(&prefs)
                .build()?;
            menu.append(&help)?;
        }
    }
    Ok(menu)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .menu(|app| build_app_menu(app))
        .on_menu_event(|app, event| {
            match event.id().as_ref() {
                MENU_OPEN_FOLDER => {
                    let app = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let Some(prefs) = app.try_state::<Arc<Mutex<TerminalPrefs>>>() else {
                            return;
                        };
                        let window = app.get_webview_window("main");
                        if let Err(error) =
                            pick_workspace_folder_impl(&app, &prefs, window.as_ref()).await
                        {
                            eprintln!("open terminal folder failed: {error}");
                        }
                    });
                }
                MENU_CHANGE_PACK => {
                    let app = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let Some(host) = app.try_state::<Host>() else {
                            return;
                        };
                        let window = app.get_webview_window("main");
                        match pick_folder_dialog_titled(
                            &app,
                            window.as_ref(),
                            "Choose Pack Folder",
                        )
                        .await
                        {
                            Ok(Some(path)) => {
                                match host.set_pack_path(&path) {
                                    Ok(status) => {
                                        if let Err(error) = paiku_config::set_pack_path_persisted(
                                            Path::new(&status.pack_path),
                                        ) {
                                            eprintln!("persist pack path failed: {error}");
                                        }
                                    }
                                    Err(error) => {
                                        eprintln!("change pack folder failed: {error}");
                                    }
                                }
                            }
                            Ok(None) => {}
                            Err(error) => eprintln!("change pack folder failed: {error}"),
                        }
                    });
                }
                MENU_OPEN_PACK => {
                    if let Some(host) = app.try_state::<Host>() {
                        let path = host.pack_path.lock().clone();
                        if let Err(error) = open_path_in_file_manager(&path) {
                            eprintln!("open pack folder failed: {error}");
                        }
                    }
                }
                MENU_PREFERENCES => {
                    #[cfg(target_os = "macos")]
                    if terminal_workbench::is_route_active() {
                        terminal_workbench::open_preferences();
                    } else {
                        let _ = app.emit(OPEN_PREFERENCES_EVENT, ());
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        let _ = app.emit(OPEN_PREFERENCES_EVENT, ());
                    }
                }
                MENU_CHECK_UPDATES => {
                    #[cfg(target_os = "macos")]
                    if terminal_workbench::try_open_update_screen() {
                        return;
                    }
                    let _ = app.emit(UPDATER_OPEN_EVENT, ());
                }
                _ => {}
            }
        })
        .setup(|app| {
            let bind: SocketAddr = DEFAULT_HTTP_ADDR.parse()?;
            let cfg = paiku_config::load();
            let legacy_chit = paiku_config::legacy_chit_pack_dir()?;
            let default_pack = default_pack_dir()?;
            let pack = match paiku_config::resolve_pack_path(&cfg, &legacy_chit, &default_pack) {
                Some(path) => {
                    if cfg
                        .pack_path
                        .as_ref()
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .is_none()
                    {
                        let _ = paiku_config::set_pack_path_persisted(&path);
                    }
                    path
                }
                None => {
                    // Brand-new install: use ~/Paiku (user can Change Pack Folder later).
                    let _ = paiku_config::set_pack_path_persisted(&default_pack);
                    default_pack
                }
            };
            let host = tauri::async_runtime::block_on(Host::start(pack, bind))?;
            app.manage(host);
            app.manage(Arc::new(TerminalSessions::new()));
            app.manage(Arc::new(terminal_surface::SurfaceHub::new()));
            app.manage(Arc::new(Mutex::new(terminal_prefs::load_prefs())));
            app.manage(Arc::new(updater::DownloadCancelState::new()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            set_pack_path,
            list_shelves,
            list_notes,
            get_note,
            upsert_note,
            delete_note,
            list_skills,
            get_skill,
            upsert_skill,
            delete_skill,
            link_skill,
            unlink_skill,
            list_skill_links,
            open_pack_folder,
            pick_pack_folder,
            pick_link_folder,
            mcp_connect_info,
            get_terminal_prefs,
            set_terminal_prefs,
            clear_workspace_folder,
            pick_workspace_folder,
            terminal_list,
            terminal_create,
            terminal_cd,
            terminal_write,
            terminal_resize,
            terminal_close,
            terminal_surface_set_bounds,
            terminal_surface_paste,
            terminal_route_set_active,
            open_update_ui,
            list_workspace_dir,
            read_workspace_file,
            resolve_workspace_path,
            reveal_workspace_path,
            read_clipboard_text,
            write_clipboard_text,
            take_restart_state,
            save_restart_state,
            updater::check_for_updates,
            updater::download_update,
            updater::cancel_download,
            updater::install_and_restart,
            updater::open_release_page
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // Managed state is not guaranteed to drop on exit; kill shells explicitly.
            if let RunEvent::Exit = event {
                if let Some(sessions) = app.try_state::<Arc<TerminalSessions>>() {
                    sessions.shutdown();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    #[test]
    fn resolve_create_cwd_uses_valid_workspace_else_home() {
        let dir = tempfile::tempdir().unwrap();
        let mut prefs = terminal_prefs::default_prefs();
        assert_eq!(resolve_create_cwd(&prefs), terminal::home_dir().unwrap());
        prefs.workspace_cwd = Some(dir.path().display().to_string());
        assert_eq!(resolve_create_cwd(&prefs), dir.path());
        prefs.workspace_cwd = Some(dir.path().join("missing").display().to_string());
        assert_eq!(resolve_create_cwd(&prefs), terminal::home_dir().unwrap());
        prefs.workspace_cwd = Some("relative/dir".into());
        assert_eq!(resolve_create_cwd(&prefs), terminal::home_dir().unwrap());
    }

    #[test]
    fn apply_picked_folder_cancel_changes_nothing() {
        let prefs = Mutex::new(terminal_prefs::default_prefs());
        let out = apply_picked_folder(&prefs, None, |_| panic!("must not save")).unwrap();
        assert!(out.is_none());
        assert!(prefs.lock().workspace_cwd.is_none());
    }

    #[test]
    fn apply_picked_folder_sets_cwd_and_saves() {
        let prefs = Mutex::new(terminal_prefs::default_prefs());
        let saved = Mutex::new(None);
        let (path, snap) = apply_picked_folder(&prefs, Some("/tmp/ws".into()), |p| {
            *saved.lock() = Some(p.clone());
            Ok(())
        })
        .unwrap()
        .unwrap();
        assert_eq!(path, "/tmp/ws");
        assert_eq!(snap.workspace_cwd.as_deref(), Some("/tmp/ws"));
        assert_eq!(prefs.lock().workspace_cwd.as_deref(), Some("/tmp/ws"));
        assert_eq!(saved.lock().as_ref().unwrap(), &snap);
    }

    #[test]
    fn apply_picked_folder_save_failure_keeps_prefs() {
        let prefs = Mutex::new(terminal_prefs::default_prefs());
        let err = apply_picked_folder(&prefs, Some("/tmp/ws".into()), |_| Err("disk".into()));
        assert!(err.is_err());
        assert!(prefs.lock().workspace_cwd.is_none());
    }

    #[test]
    fn normalize_prefs_validates_theme_and_blanks_cwd() {
        let mut prefs = terminal_prefs::default_prefs();
        prefs.workspace_cwd = Some("  ".into());
        prefs.theme.font_size = 99;
        let ok = normalize_prefs(prefs.clone()).unwrap();
        assert!(ok.workspace_cwd.is_none());
        assert_eq!(ok.theme.font_size, 32);
        prefs.theme.background = "nope".into();
        assert!(normalize_prefs(prefs).is_err());
    }

    #[test]
    fn ensure_pack_creates_root_only() {
        let dir = tempfile::tempdir().unwrap();
        let pack = dir.path().join("personal-os");
        ensure_pack_layout(&pack).unwrap();
        assert!(pack.is_dir());
        for shelf in DEFAULT_SHELVES {
            assert!(!pack.join(shelf).exists(), "{shelf} must not be pre-created");
        }
    }

    #[test]
    fn ensure_pack_keeps_existing_notes() {
        let dir = tempfile::tempdir().unwrap();
        let pack = dir.path().join("personal-os");
        std::fs::create_dir_all(pack.join("work")).unwrap();
        std::fs::write(pack.join("work/keep.md"), "x").unwrap();
        ensure_pack_layout(&pack).unwrap();
        assert_eq!(
            std::fs::read_to_string(pack.join("work/keep.md")).unwrap(),
            "x"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn host_serves_health_status_and_switches_pack() {
        let dir = tempfile::tempdir().unwrap();
        let pack_a = dir.path().join("a");
        let host = Host::start(pack_a.clone(), "127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let status = host.status();
        assert_eq!(status.notes, 0);
        assert_eq!(status.pack_path, pack_a.display().to_string());
        assert!(pack_a.is_dir());
        assert!(!pack_a.join("goals").exists());

        let client = reqwest::Client::new();
        let base = format!("http://{}", status.http_addr);
        let health: Value = client
            .get(format!("{base}/health"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(health, json!({ "ok": true, "notes": 0 }));

        // Write via HTTP into pack A, then switch packs; HTTP now reflects pack B.
        client
            .put(format!("{base}/notes/n1"))
            .json(&json!({ "title": "T", "shelf": "work", "body": "b" }))
            .send()
            .await
            .unwrap();
        assert_eq!(host.status().notes, 1);

        let pack_b = dir.path().join("b");
        let switched = host.set_pack_path(pack_b.to_str().unwrap()).unwrap();
        assert_eq!(switched.notes, 0);
        assert_eq!(switched.pack_path, pack_b.display().to_string());
        let health: Value = client
            .get(format!("{base}/health"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(health["notes"], 0);
        assert!(host.set_pack_path("  ").is_err());
    }

    fn note_input(title: &str, shelf: &str) -> NoteInput {
        NoteInput {
            id: None,
            title: title.into(),
            shelf: shelf.into(),
            body: "body".into(),
            tags: Some(vec!["t".into()]),
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn host_human_crud_is_immediate_and_filters_by_shelf() {
        let dir = tempfile::tempdir().unwrap();
        let pack = dir.path().join("p");
        let host = Host::start(pack.clone(), "127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        assert!(host.list_shelves().is_empty());

        let a = host.upsert_note(note_input("Alpha", "work")).unwrap();
        let b = host.upsert_note(note_input("Beta", "goals")).unwrap();
        assert!(pack.join("work/alpha.md").is_file());
        assert!(host.list_shelves().contains(&"work".to_string()));
        assert!(host.list_shelves().contains(&"goals".to_string()));
        assert_eq!(host.list_notes(None).len(), 2);
        let work = host.list_notes(Some("work"));
        assert_eq!(work.len(), 1);
        assert_eq!(work[0].id, a.id);
        assert_eq!(host.get_note(&b.id).unwrap().title, "Beta");
        assert_eq!(host.get_note("work/alpha.md").unwrap().id, a.id);
        assert!(host.upsert_note(note_input("Bad", "")).is_err());

        assert!(host.delete_note(&a.id).unwrap());
        assert!(!pack.join("work/alpha.md").exists());
        assert!(!host.delete_note(&a.id).unwrap());
        assert!(host.get_note(&a.id).is_none());
    }
}
