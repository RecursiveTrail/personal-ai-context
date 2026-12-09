//! Paiku host library — pack I/O, localhost HTTP, skills, workspace FS.
//! No UI / Tauri / AppKit.

pub mod agent_hooks;
pub mod clipboard;
pub mod fs_write;
pub mod http;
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

/// Create the pack root and seed default `p-*` skills (seed errors are non-fatal).
pub fn ensure_pack_layout(pack: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(pack)?;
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
    pack_path: Mutex<PathBuf>,
    watcher: Mutex<JoinHandle<()>>,
    http: JoinHandle<()>,
    http_addr: SocketAddr,
}

impl Host {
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

    /// Prefer `preferred` (usually `127.0.0.1:8787`); if busy, bind an ephemeral localhost port.
    /// Returns `(host, warning)` when falling back.
    pub async fn start_preferring(
        pack: PathBuf,
        preferred: SocketAddr,
    ) -> Result<(Self, Option<String>), String> {
        match Self::start(pack.clone(), preferred).await {
            Ok(host) => Ok((host, None)),
            Err(first) => {
                let fallback: SocketAddr = "127.0.0.1:0"
                    .parse()
                    .map_err(|e| format!("bad fallback addr: {e}"))?;
                let host = Self::start(pack, fallback).await.map_err(|e| {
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

    pub fn pack_path(&self) -> PathBuf {
        self.pack_path.lock().clone()
    }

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

    pub fn link_skill(
        &self,
        skill_id: &str,
        target_dir: &str,
    ) -> Result<skill_links::SkillLink, String> {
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

    /// Symlink pack skills into Claude / Cursor / Agents dirs (idempotent).
    pub fn auto_link_skills_to_agents(
        &self,
        workspace: Option<&Path>,
    ) -> skill_links::AutoLinkReport {
        let pack = self.pack_path.lock().clone();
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
        skill_links::auto_link_pack_skills(&pack, &self.skills_store(), &targets, &config)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.http.abort();
        self.watcher.lock().abort();
    }
}

/// Resolve pack path the same way the desktop app did.
pub fn resolve_startup_pack() -> Result<PathBuf, String> {
    let cfg = paiku_config::load();
    let legacy = paiku_config::legacy_chit_pack_dir()?;
    let default = default_pack_dir()?;
    let pack = match paiku_config::resolve_pack_path(&cfg, &legacy, &default) {
        Some(path) => {
            if cfg.pack_path.is_none() {
                let _ = paiku_config::set_pack_path_persisted(&path);
            }
            path
        }
        None => {
            let _ = paiku_config::set_pack_path_persisted(&default);
            default
        }
    };
    Ok(pack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;
    use tempfile::tempdir;

    #[test]
    fn ensure_pack_layout_seeds_default_skills() {
        let dir = tempdir().unwrap();
        let pack = dir.path().join("Paiku");
        ensure_pack_layout(&pack).unwrap();
        for slug in ["p-writing-skill", "p-helper", "p-feature-skill"] {
            assert!(pack.join("skills").join(format!("{slug}.md")).is_file(), "{slug}");
        }
        ensure_pack_layout(&pack).unwrap();
        assert_eq!(SkillsStore::new(pack).list_skills().unwrap().len(), 3);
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
