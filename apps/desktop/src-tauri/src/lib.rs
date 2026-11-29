pub mod fs_write;
pub mod http;
pub mod mcp;
pub mod mcp_connect;
pub mod pack;
pub mod skills;
pub mod store;
pub mod sync;
pub mod terminal;
pub mod terminal_prefs;
pub mod watch;

use pack::types::Note;
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use skills::{Skill, SkillInput, SkillsStore};
use store::{Store, UpsertInput};
use tauri::menu::{
    CheckMenuItemBuilder, Menu, MenuItemBuilder, MenuItemKind, Submenu, SubmenuBuilder,
};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use terminal::{SessionInfo, TerminalSessions};
use terminal_prefs::{TerminalPrefs, ViewPrefs};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

/// Shelves created when the pack directory is missing.
pub const DEFAULT_SHELVES: [&str; 6] = [
    "preferences",
    "routines",
    "ai-collaboration",
    "goals",
    "work",
    "personal",
];

pub const DEFAULT_HTTP_ADDR: &str = "127.0.0.1:8787";

/// `~/.personal-os/personal-os`
pub fn default_pack_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or("cannot resolve home directory (HOME/USERPROFILE unset)")?;
    Ok(PathBuf::from(home).join(".personal-os").join("personal-os"))
}

/// Create `pack` and any missing default shelf directories (existing content is untouched).
pub fn ensure_pack_layout(pack: &Path) -> std::io::Result<()> {
    for shelf in DEFAULT_SHELVES {
        std::fs::create_dir_all(pack.join(shelf))?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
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

    /// Skills store for the active pack (follows `set_pack_path`).
    pub fn skills(&self) -> SkillsStore {
        SkillsStore::new(self.pack_path.lock().clone())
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
    host.set_pack_path(&path)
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
        view: prefs.view,
    })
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
    prefs: TerminalPrefs,
) -> Result<TerminalPrefs, String> {
    let next = normalize_prefs(prefs)?;
    {
        let mut guard = state.lock();
        terminal_prefs::save_prefs(&next)?;
        *guard = next.clone();
    }
    // Keep the View menu check marks in step with prefs changed from the UI.
    sync_view_menu(&app, &next.view);
    Ok(next)
}

#[tauri::command]
async fn list_skills(host: State<'_, Host>) -> Result<Vec<Skill>, String> {
    host.skills().list_skills()
}

#[tauri::command]
async fn get_skill(host: State<'_, Host>, id_or_path: String) -> Result<Option<Skill>, String> {
    host.skills().get_skill(&id_or_path)
}

#[tauri::command]
async fn upsert_skill(host: State<'_, Host>, input: SkillInput) -> Result<Skill, String> {
    host.skills().upsert_skill(input)
}

#[tauri::command]
async fn delete_skill(host: State<'_, Host>, id_or_path: String) -> Result<bool, String> {
    host.skills().delete_skill(&id_or_path)
}

/// Strip control characters that could break out of a paste or run something unintended
/// (everything except `\n` and `\t`); normalize CRLF/CR to `\n`.
fn sanitize_insert_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
        .collect()
}

/// Bytes to write for "insert text at the prompt". The text is typed in without a trailing
/// Enter; multi-line text is wrapped in bracketed-paste markers so embedded newlines do not
/// execute line by line.
fn prepare_insert_text(text: &str) -> String {
    let clean = sanitize_insert_text(text);
    if clean.contains('\n') {
        format!("\u{1b}[200~{clean}\u{1b}[201~")
    } else {
        clean
    }
}

/// Insert text into a session's input. Contract: an unknown/closed session id is `Ok(())`
/// (no-op), matching `terminal_write`.
#[tauri::command]
async fn terminal_insert_text(
    sessions: State<'_, Arc<TerminalSessions>>,
    id: String,
    text: String,
) -> Result<(), String> {
    insert_text(&sessions, &id, &text)
}

fn insert_text(sessions: &TerminalSessions, id: &str, text: &str) -> Result<(), String> {
    let data = prepare_insert_text(text);
    if data.is_empty() {
        return Ok(());
    }
    sessions.write(id, &data)
}

#[tauri::command]
async fn clear_workspace_folder(
    prefs: State<'_, Arc<Mutex<TerminalPrefs>>>,
) -> Result<TerminalPrefs, String> {
    let mut guard = prefs.lock();
    let mut next = guard.clone();
    next.workspace_cwd = None;
    terminal_prefs::save_prefs(&next)?;
    *guard = next.clone();
    Ok(next)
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
    id: String,
    data: String,
) -> Result<(), String> {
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
    sessions: State<'_, Arc<TerminalSessions>>,
    id: String,
) -> Result<(), String> {
    sessions.close(&id)
}

/// Menu item id for File → Open Folder….
const MENU_OPEN_FOLDER: &str = "open-folder";
/// Event carrying the full `TerminalPrefs` payload after prefs change.
const PREFS_EVENT: &str = "terminal://prefs";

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
async fn pick_folder_dialog(
    app: &AppHandle,
    parent: Option<&WebviewWindow>,
) -> Result<Option<String>, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dialog = app.dialog().file().set_title("Open Folder");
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
    let picked = pick_folder_dialog(app, parent).await?;
    let Some((path, snapshot)) = apply_picked_folder(prefs, picked, terminal_prefs::save_prefs)?
    else {
        return Ok(None);
    };
    let _ = app.emit(PREFS_EVENT, snapshot);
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

/// View-menu check item ids (also the toggle dispatch keys).
const MENU_VIEW_APP_HEADER: &str = "view-app-header";
const MENU_VIEW_TERMINAL_HEADER: &str = "view-terminal-header";
const MENU_VIEW_EXPLORER_PANEL: &str = "view-explorer-panel";
const VIEW_MENU_IDS: [&str; 3] = [
    MENU_VIEW_APP_HEADER,
    MENU_VIEW_TERMINAL_HEADER,
    MENU_VIEW_EXPLORER_PANEL,
];
/// Event carrying the `ViewPrefs` payload after a View menu toggle.
const VIEW_PREFS_EVENT: &str = "terminal://view-prefs";

fn view_flag(view: &ViewPrefs, id: &str) -> Option<bool> {
    match id {
        MENU_VIEW_APP_HEADER => Some(view.show_app_header),
        MENU_VIEW_TERMINAL_HEADER => Some(view.show_terminal_header),
        MENU_VIEW_EXPLORER_PANEL => Some(view.show_explorer_panel),
        _ => None,
    }
}

/// Flip the view flag for menu `id`, persist via `save`, and return the new `ViewPrefs`.
/// `None` for an unknown id. On save failure the in-memory prefs are not changed.
fn apply_view_toggle(
    prefs: &Mutex<TerminalPrefs>,
    id: &str,
    save: impl FnOnce(&TerminalPrefs) -> Result<(), String>,
) -> Result<Option<ViewPrefs>, String> {
    let mut guard = prefs.lock();
    let mut next = guard.clone();
    match id {
        MENU_VIEW_APP_HEADER => next.view.show_app_header = !next.view.show_app_header,
        MENU_VIEW_TERMINAL_HEADER => {
            next.view.show_terminal_header = !next.view.show_terminal_header
        }
        MENU_VIEW_EXPLORER_PANEL => {
            next.view.show_explorer_panel = !next.view.show_explorer_panel
        }
        _ => return Ok(None),
    }
    save(&next)?;
    *guard = next.clone();
    Ok(Some(next.view))
}

/// Set each View check mark from `view` (best effort; no-op when the menu is absent).
fn sync_view_menu(app: &AppHandle, view: &ViewPrefs) {
    let Some(menu) = app.menu() else {
        return;
    };
    let Ok(items) = menu.items() else {
        return;
    };
    for item in items {
        let MenuItemKind::Submenu(sub) = item else {
            continue;
        };
        for id in VIEW_MENU_IDS {
            if let Some(MenuItemKind::Check(check)) = sub.get(id) {
                if let Some(flag) = view_flag(view, id) {
                    let _ = check.set_checked(flag);
                }
            }
        }
    }
}

fn handle_view_toggle(app: &AppHandle, id: &str) {
    let Some(prefs) = app.try_state::<Arc<Mutex<TerminalPrefs>>>() else {
        return;
    };
    match apply_view_toggle(&prefs, id, terminal_prefs::save_prefs) {
        Ok(Some(view)) => {
            let _ = app.emit(VIEW_PREFS_EVENT, view);
        }
        Ok(None) => {}
        Err(error) => eprintln!("view toggle failed: {error}"),
    }
    // The native check flips itself on click; re-sync from prefs (also reverts on failure).
    let view = prefs.lock().view;
    sync_view_menu(app, &view);
}

fn add_view_items(app: &AppHandle, view_menu: &Submenu<tauri::Wry>) -> tauri::Result<()> {
    let view = terminal_prefs::load_prefs().view;
    let items = [
        (MENU_VIEW_APP_HEADER, "Show App Header", view.show_app_header),
        (
            MENU_VIEW_TERMINAL_HEADER,
            "Show Terminal Header",
            view.show_terminal_header,
        ),
        (
            MENU_VIEW_EXPLORER_PANEL,
            "Show Explorer Panel",
            view.show_explorer_panel,
        ),
    ];
    for (id, label, checked) in items {
        let item = CheckMenuItemBuilder::with_id(id, label)
            .checked(checked)
            .build(app)?;
        view_menu.append(&item)?;
    }
    Ok(())
}

/// Default app menu with **Open Folder…** (`CmdOrCtrl+O`) prepended to the File submenu and
/// view toggles (app header / terminal header / explorer panel) appended to View.
fn build_app_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::default(app)?;
    let open = MenuItemBuilder::with_id(MENU_OPEN_FOLDER, "Open Folder…")
        .accelerator("CmdOrCtrl+O")
        .build(app)?;
    let (mut file_done, mut view_done) = (false, false);
    for item in menu.items()? {
        if let MenuItemKind::Submenu(sub) = item {
            match sub.text()?.as_str() {
                "File" if !file_done => {
                    sub.prepend(&open)?;
                    file_done = true;
                }
                "View" if !view_done => {
                    add_view_items(app, &sub)?;
                    view_done = true;
                }
                _ => {}
            }
        }
    }
    if !file_done {
        // No File submenu in the default menu on this platform: add one.
        let file = SubmenuBuilder::new(app, "File").item(&open).build()?;
        menu.insert(&file, if cfg!(target_os = "macos") { 1 } else { 0 })?;
    }
    if !view_done {
        let view = SubmenuBuilder::new(app, "View").build()?;
        add_view_items(app, &view)?;
        menu.append(&view)?;
    }
    Ok(menu)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .menu(|app| build_app_menu(app))
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            if VIEW_MENU_IDS.contains(&id) {
                handle_view_toggle(app, id);
            } else if id == MENU_OPEN_FOLDER {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let Some(prefs) = app.try_state::<Arc<Mutex<TerminalPrefs>>>() else {
                        return;
                    };
                    let window = app.get_webview_window("main");
                    if let Err(error) =
                        pick_workspace_folder_impl(&app, &prefs, window.as_ref()).await
                    {
                        eprintln!("open folder failed: {error}");
                    }
                });
            }
        })
        .setup(|app| {
            let bind: SocketAddr = DEFAULT_HTTP_ADDR.parse()?;
            let pack = default_pack_dir()?;
            let host = tauri::async_runtime::block_on(Host::start(pack, bind))?;
            app.manage(host);
            app.manage(Arc::new(TerminalSessions::new()));
            app.manage(Arc::new(Mutex::new(terminal_prefs::load_prefs())));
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
            mcp_connect_info,
            get_terminal_prefs,
            set_terminal_prefs,
            clear_workspace_folder,
            pick_workspace_folder,
            list_skills,
            get_skill,
            upsert_skill,
            delete_skill,
            terminal_insert_text,
            terminal_list,
            terminal_create,
            terminal_write,
            terminal_resize,
            terminal_close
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
    fn terminal_insert_text_unknown_session_is_ok() {
        // Contract: unknown/closed session ids are a silent no-op (same as terminal_write).
        let sessions = TerminalSessions::new();
        assert!(insert_text(&sessions, "missing", "echo hi").is_ok());
        assert!(insert_text(&sessions, "missing", "a\nb").is_ok());
        assert!(insert_text(&sessions, "missing", "").is_ok());
    }

    #[test]
    fn prepare_insert_text_has_no_enter_and_wraps_multiline() {
        assert_eq!(prepare_insert_text("echo hi"), "echo hi");
        assert_eq!(prepare_insert_text("a\r\nb"), "\u{1b}[200~a\nb\u{1b}[201~");
        // ESC and other control bytes cannot terminate the paste early.
        assert_eq!(
            prepare_insert_text("x\u{1b}[201~\u{3}y\tz"),
            "x[201~y\tz"
        );
    }

    #[test]
    fn view_toggle_flips_flag_saves_and_returns_view() {
        let prefs = Mutex::new(terminal_prefs::default_prefs());
        let saved = Mutex::new(None);
        let view = apply_view_toggle(&prefs, MENU_VIEW_EXPLORER_PANEL, |p| {
            *saved.lock() = Some(p.clone());
            Ok(())
        })
        .unwrap()
        .unwrap();
        assert!(!view.show_explorer_panel);
        assert!(view.show_app_header && view.show_terminal_header);
        assert!(!prefs.lock().view.show_explorer_panel);
        assert_eq!(saved.lock().as_ref().unwrap().view, view);
        let again = apply_view_toggle(&prefs, MENU_VIEW_EXPLORER_PANEL, |_| Ok(()))
            .unwrap()
            .unwrap();
        assert!(again.show_explorer_panel);
        assert!(apply_view_toggle(&prefs, "nope", |_| panic!("no save"))
            .unwrap()
            .is_none());
    }

    #[test]
    fn view_toggle_save_failure_keeps_prefs() {
        let prefs = Mutex::new(terminal_prefs::default_prefs());
        assert!(apply_view_toggle(&prefs, MENU_VIEW_APP_HEADER, |_| Err("disk".into())).is_err());
        assert!(prefs.lock().view.show_app_header);
    }

    #[test]
    fn normalize_prefs_preserves_view_flags() {
        let mut prefs = terminal_prefs::default_prefs();
        prefs.view.show_terminal_header = false;
        let ok = normalize_prefs(prefs).unwrap();
        assert!(!ok.view.show_terminal_header);
        assert!(ok.view.show_app_header);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn host_skills_follow_pack_and_stay_out_of_shelves() {
        let dir = tempfile::tempdir().unwrap();
        let pack = dir.path().join("p");
        let host = Host::start(pack.clone(), "127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let skill = host
            .skills()
            .upsert_skill(SkillInput {
                id: None,
                title: "Review".into(),
                body: "b".into(),
                tags: None,
            })
            .unwrap();
        assert!(pack.join(&skill.path).is_file());
        assert!(host.skills().list_skills().unwrap().len() >= 2);
        // Reload (as on pack switch): `skills` must not show up as a shelf.
        let pack_b = dir.path().join("b");
        host.set_pack_path(pack_b.to_str().unwrap()).unwrap();
        host.skills().list_skills().unwrap();
        host.set_pack_path(pack.to_str().unwrap()).unwrap();
        assert!(!host.list_shelves().contains(&"skills".to_string()));
    }

    #[test]
    fn ensure_pack_creates_default_shelves() {
        let dir = tempfile::tempdir().unwrap();
        let pack = dir.path().join("personal-os");
        ensure_pack_layout(&pack).unwrap();
        assert!(pack.join("preferences").is_dir());
        for shelf in DEFAULT_SHELVES {
            assert!(pack.join(shelf).is_dir(), "{shelf}");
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
        assert!(pack_a.join("goals").is_dir());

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
        assert!(host.list_shelves().contains(&"work".to_string()));

        let a = host.upsert_note(note_input("Alpha", "work")).unwrap();
        let b = host.upsert_note(note_input("Beta", "goals")).unwrap();
        assert!(pack.join("work/alpha.md").is_file());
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
