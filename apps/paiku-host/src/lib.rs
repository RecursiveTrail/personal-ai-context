//! Paiku host library — pack I/O, localhost HTTP, skills, workspace FS.
//! No UI / Tauri / AppKit.

pub mod agent_hooks;
pub mod agent_sessions;
pub mod agent_subagents;
pub mod clipboard;
pub mod fs_write;
pub mod http;
pub mod markdown_preview;
pub mod mcp_connect;
pub mod pack;
pub mod paiku_config;
pub mod preview_highlight;
pub mod restart_state;
pub mod session;
pub mod skill_links;
pub mod skills;
pub mod store;
pub mod sync;
pub mod terminal_prefs;
pub mod watch;
pub mod workspace_fs;

use pack::types::Note;
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use skills::{Skill, SkillInput, SkillsStore};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use store::{Store, UpsertInput};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

pub const DEFAULT_HTTP_ADDR: &str = "127.0.0.1:8787";

pub fn default_pack_dir() -> Result<PathBuf, String> {
    paiku_config::default_pack_dir()
}

/// Create the pack root, canonical `shelves/`, `_meta/`, and seed default `p-*` skills
/// (seed errors are non-fatal).
pub fn ensure_pack_layout(pack: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(pack)?;
    std::fs::create_dir_all(pack.join(store::SHELVES_DIR))?;
    std::fs::create_dir_all(pack.join("_meta"))?;
    if let Err(err) = SkillsStore::new(pack.to_path_buf()).ensure_skills_dir() {
        eprintln!("paiku pack step=ensure_skills_fail err={err}");
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub pack_path: String,
    pub notes: usize,
    pub http_addr: String,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NoteInput {
    pub id: Option<String>,
    pub title: String,
    pub shelf: String,
    pub body: String,
    pub tags: Option<Vec<String>>,
}

/// Running host: shared store, HTTP server, pack watcher.
pub struct Host {
    store: Arc<RwLock<Store>>,
    pack_path: Mutex<Option<PathBuf>>,
    watcher: Mutex<Option<JoinHandle<()>>>,
    http: JoinHandle<()>,
    http_addr: SocketAddr,
    runtime: tokio::runtime::Handle,
}

impl Host {
    pub async fn start(pack: PathBuf, bind: SocketAddr) -> Result<Self, String> {
        Self::start_opt(Some(pack), bind).await
    }

    pub async fn start_opt(pack: Option<PathBuf>, bind: SocketAddr) -> Result<Self, String> {
        let (store, watcher) = match &pack {
            Some(pack_dir) => {
                ensure_pack_layout(pack_dir)
                    .map_err(|e| format!("cannot create {}: {e}", pack_dir.display()))?;
                let store = Arc::new(RwLock::new(
                    Store::load(pack_dir.clone()).map_err(|e| e.to_string())?,
                ));
                (store, None)
            }
            None => (Arc::new(RwLock::new(Store::unbound())), None),
        };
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
        let watcher = match (&pack, watcher) {
            (Some(pack_dir), _) => Some(watch::spawn_watcher(pack_dir.clone(), store.clone())),
            (None, w) => w,
        };
        let runtime = tokio::runtime::Handle::current();
        Ok(Self {
            store,
            pack_path: Mutex::new(pack),
            watcher: Mutex::new(watcher),
            http,
            http_addr,
            runtime,
        })
    }

    /// Prefer `preferred` (usually `127.0.0.1:8787`); if busy, bind an ephemeral localhost port.
    /// Returns `(host, warning)` when falling back.
    pub async fn start_preferring(
        pack: PathBuf,
        preferred: SocketAddr,
    ) -> Result<(Self, Option<String>), String> {
        Self::start_preferring_opt(Some(pack), preferred).await
    }

    /// Like [`Self::start_preferring`], but supports starting unbound (`pack = None`)
    /// without touching the filesystem for a default pack.
    pub async fn start_preferring_opt(
        pack: Option<PathBuf>,
        preferred: SocketAddr,
    ) -> Result<(Self, Option<String>), String> {
        match Self::start_opt(pack.clone(), preferred).await {
            Ok(host) => Ok((host, None)),
            Err(first) => {
                let fallback: SocketAddr = "127.0.0.1:0"
                    .parse()
                    .map_err(|e| format!("bad fallback addr: {e}"))?;
                let host = Self::start_opt(pack, fallback).await.map_err(|e| {
                    format!("preferred bind failed ({first}); fallback also failed ({e})")
                })?;
                let warning = format!(
                    "{preferred} was unavailable ({first}). Serving Capture sync on {} instead.",
                    host.http_addr
                );
                Ok((host, Some(warning)))
            }
        }
    }

    pub fn http_addr(&self) -> SocketAddr {
        self.http_addr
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

    pub fn delete_note(&self, id_or_path: &str) -> Result<bool, String> {
        self.store
            .write()
            .delete_note(id_or_path)
            .map_err(|e| e.to_string())
    }

    fn skills_store(&self) -> Option<SkillsStore> {
        self.pack_path.lock().clone().map(SkillsStore::new)
    }

    pub fn list_skills(&self) -> Result<Vec<Skill>, String> {
        match self.skills_store() {
            Some(store) => store.list_skills(),
            None => Ok(Vec::new()),
        }
    }

    pub fn get_skill(&self, id_or_path: &str) -> Result<Option<Skill>, String> {
        match self.skills_store() {
            Some(store) => store.get_skill(id_or_path),
            None => Ok(None),
        }
    }

    pub fn upsert_skill(&self, input: SkillInput) -> Result<Skill, String> {
        let store = self
            .skills_store()
            .ok_or_else(|| "no pack folder selected".to_string())?;
        store.upsert_skill(input)
    }

    pub fn delete_skill(&self, id_or_path: &str) -> Result<bool, String> {
        let Some(store) = self.skills_store() else {
            return Ok(false);
        };
        store.delete_skill(id_or_path)
    }

    pub fn status(&self) -> Status {
        let pack_path = self
            .pack_path
            .lock()
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        Status {
            pack_path,
            notes: self.store.read().note_count(),
            http_addr: self.http_addr.to_string(),
        }
    }

    pub fn pack_path(&self) -> Option<PathBuf> {
        self.pack_path.lock().clone()
    }

    pub fn legacy_shelf_migration(&self) -> Option<store::LegacyShelfMigration> {
        let pack = self.pack_path()?;
        store::legacy_shelf_migration(&pack)
    }

    pub fn set_pack_path(&self, path: &str) -> Result<Status, String> {
        if path.trim().is_empty() {
            return Err("pack path must not be empty".into());
        }
        let pack = PathBuf::from(path);
        ensure_pack_layout(&pack).map_err(|e| format!("cannot create {}: {e}", pack.display()))?;
        let fresh = Store::load(pack.clone()).map_err(|e| e.to_string())?;
        *self.store.write() = fresh;
        let _guard = self.runtime.enter();
        let mut watcher = self.watcher.lock();
        if let Some(old) = watcher.take() {
            old.abort();
        }
        *watcher = Some(watch::spawn_watcher(pack.clone(), self.store.clone()));
        *self.pack_path.lock() = Some(pack);
        drop(watcher);
        Ok(self.status())
    }

    pub fn link_skill(
        &self,
        skill_id: &str,
        target_dir: &str,
    ) -> Result<skill_links::SkillLink, String> {
        let pack = self
            .pack_path
            .lock()
            .clone()
            .ok_or_else(|| "no pack folder selected".to_string())?;
        let store = SkillsStore::new(pack.clone());
        skill_links::link_skill(&pack, &store, skill_id, target_dir)
    }

    pub fn unlink_skill(&self, skill_id: &str, link_path: &str) -> Result<bool, String> {
        skill_links::unlink_skill(skill_id, link_path)
    }

    pub fn list_skill_links(&self, skill_id: &str) -> Result<Vec<skill_links::SkillLink>, String> {
        let skill = self
            .get_skill(skill_id)?
            .ok_or_else(|| format!("skill not found: {skill_id}"))?;
        let pack = self
            .pack_path
            .lock()
            .clone()
            .ok_or_else(|| "no pack folder selected".to_string())?;
        Ok(skill_links::list_links_for(skill_id, &pack, &skill.path))
    }

    /// Symlink pack skills into Claude / Cursor / Agents dirs (idempotent).
    pub fn auto_link_skills_to_agents(
        &self,
        workspace: Option<&Path>,
    ) -> skill_links::AutoLinkReport {
        let Some(pack) = self.pack_path.lock().clone() else {
            return skill_links::AutoLinkReport::default();
        };
        let store = SkillsStore::new(pack.clone());
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"));
        let targets = skill_links::default_agent_skill_dirs(&home, workspace);
        let config = match paiku_config::config_path() {
            Ok(p) => p,
            Err(_) => {
                return skill_links::AutoLinkReport {
                    errors: vec!["config path unavailable".into()],
                    ..Default::default()
                };
            }
        };
        skill_links::auto_link_pack_skills(&pack, &store, &targets, &config)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.http.abort();
        if let Some(w) = self.watcher.lock().take() {
            w.abort();
        }
    }
}

/// Resolve saved pack path from `~/.paiku/paiku.json` without silently creating or
/// binding a default/legacy folder.
pub fn resolve_startup_pack() -> Result<Option<PathBuf>, String> {
    let cfg = paiku_config::load();
    let legacy = paiku_config::legacy_chit_pack_dir()?;
    let default = default_pack_dir()?;
    Ok(paiku_config::resolve_pack_path(&cfg, &legacy, &default))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;
    use tempfile::tempdir;

    #[test]
    fn ensure_pack_layout_creates_shelves_meta_and_default_folder_skills() {
        let dir = tempdir().unwrap();
        let pack = dir.path().join("Paiku");
        ensure_pack_layout(&pack).unwrap();
        assert!(pack.join("shelves").is_dir());
        assert!(pack.join("_meta").is_dir());
        assert!(pack.join("skills").is_dir());
        for slug in [
            "p-writing-skill",
            "p-helper",
            "p-feature-skill",
            "p-ceo",
            "p-grill",
            "p-pm",
            "p-dev",
            "p-qa",
        ] {
            assert!(
                pack.join("skills").join(slug).join("SKILL.md").is_file(),
                "{slug}/SKILL.md"
            );
        }
        ensure_pack_layout(&pack).unwrap();
        assert_eq!(SkillsStore::new(pack).list_skills().unwrap().len(), 8);
    }

    #[tokio::test]
    async fn unbound_host_starts_cleanly_without_creating_pack_then_binds() {
        let dir = tempdir().unwrap();
        let (host, warning) = Host::start_preferring_opt(None, "127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        assert!(warning.is_none());
        assert!(host.pack_path().is_none());
        assert!(host.list_skills().unwrap().is_empty());
        assert!(host.list_shelves().is_empty());
        assert_eq!(host.status().pack_path, "");

        let addr: SocketAddr = host.status().http_addr.parse().unwrap();
        let body = reqwest_get(&format!("http://{addr}/health")).await;
        assert!(body.contains("\"ok\":true"), "{body}");

        let pack = dir.path().join("chosen-pack");
        assert!(!pack.exists());
        host.set_pack_path(pack.to_str().unwrap()).unwrap();
        assert_eq!(host.pack_path().as_deref(), Some(pack.as_path()));
        assert!(pack.join("shelves").is_dir());
        assert!(pack.join("skills/p-helper/SKILL.md").is_file());
        assert!(pack.join("skills/p-ceo/SKILL.md").is_file());
        assert!(pack.join("skills/p-grill/SKILL.md").is_file());
        assert!(pack.join("_meta").is_dir());
        assert_eq!(host.list_skills().unwrap().len(), 8);
    }

    #[tokio::test]
    async fn set_pack_path_discovers_existing_skills_without_wiping() {
        let dir = tempdir().unwrap();
        let pack1 = dir.path().join("pack1");
        let pack2 = dir.path().join("pack2");
        std::fs::create_dir_all(pack2.join("skills/p-helper")).unwrap();
        std::fs::write(pack2.join("skills/p-helper/SKILL.md"), "user custom p-helper\n").unwrap();
        std::fs::create_dir_all(pack2.join("skills/custom-skill/kb")).unwrap();
        std::fs::write(
            pack2.join("skills/custom-skill/SKILL.md"),
            "---\nname: custom-skill\n---\n# Custom\n",
        )
        .unwrap();

        let host = Host::start(pack1, "127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        host.set_pack_path(pack2.to_str().unwrap()).unwrap();
        let skills = host.list_skills().unwrap();
        let titles: Vec<_> = skills.iter().map(|s| s.title.as_str()).collect();
        assert!(titles.contains(&"custom-skill"), "{titles:?}");
        assert!(titles.contains(&"p-helper"), "{titles:?}");
        assert!(titles.contains(&"p-writing-skill"), "{titles:?}");
        assert!(titles.contains(&"p-feature-skill"), "{titles:?}");
        assert!(titles.contains(&"p-ceo"), "{titles:?}");
        assert!(titles.contains(&"p-grill"), "{titles:?}");
        assert!(titles.contains(&"p-pm"), "{titles:?}");
        assert!(titles.contains(&"p-dev"), "{titles:?}");
        assert!(titles.contains(&"p-qa"), "{titles:?}");
        // Existing user p-helper is untouched.
        assert_eq!(
            std::fs::read_to_string(pack2.join("skills/p-helper/SKILL.md")).unwrap(),
            "user custom p-helper\n"
        );

        // Calling set_pack_path from a non-tokio thread (e.g. AppKit main thread) must not panic.
        let pack3 = dir.path().join("pack3");
        let host_arc = Arc::new(host);
        let host_clone = host_arc.clone();
        let pack3_str = pack3.to_str().unwrap().to_string();
        std::thread::spawn(move || {
            host_clone.set_pack_path(&pack3_str).unwrap();
        })
        .join()
        .unwrap();
        assert!(pack3.join("skills/p-helper/SKILL.md").is_file());
    }

    #[tokio::test]
    async fn host_starts_and_serves_health() {
        let dir = tempdir().unwrap();
        let pack = dir.path().join("Paiku");
        let host = Host::start(pack.clone(), "127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr: SocketAddr = host.status().http_addr.parse().unwrap();
        let url = format!("http://{addr}/health");
        let body = reqwest_get(&url).await;
        assert!(body.contains("\"ok\":true"), "{body}");
        drop(host);
    }

    #[tokio::test]
    async fn start_preferring_falls_back_when_preferred_busy() {
        let dir = tempdir().unwrap();
        let pack = dir.path().join("Paiku");
        let holder = Host::start(pack.clone(), "127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let busy = holder.http_addr();
        let (host, warning) = Host::start_preferring(pack, busy).await.unwrap();
        assert!(warning.is_some(), "expected fallback warning");
        assert_ne!(host.http_addr(), busy);
        drop(host);
        drop(holder);
    }

    async fn reqwest_get(url: &str) -> String {
        // Avoid adding reqwest to host deps: use tokio TcpStream + tiny HTTP.
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpStream;
        let addr = url
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap();
        let path = url.split(addr).nth(1).unwrap_or("/health");
        let mut stream = TcpStream::connect(addr).await.unwrap();
        let req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).await.unwrap();
        String::from_utf8_lossy(&buf).into_owned()
    }
}
