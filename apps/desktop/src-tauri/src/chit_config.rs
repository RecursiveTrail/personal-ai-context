//! App config at `~/.personal-os/chit.json` (pack path + skill link records).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Suggested shelf names for desk empty-state chips (not created on disk until used).
pub const SUGGESTED_SHELVES: [&str; 6] = [
    "preferences",
    "routines",
    "ai-collaboration",
    "goals",
    "work",
    "personal",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChitConfig {
    #[serde(default)]
    pub pack_path: Option<String>,
    /// skill id → absolute symlink path(s) the user created via Link to…
    #[serde(default)]
    pub skill_links: HashMap<String, Vec<String>>,
}

/// `~/.personal-os/chit.json`
pub fn config_path() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or("cannot resolve home directory (HOME/USERPROFILE unset)")?;
    Ok(PathBuf::from(home).join(".personal-os").join("chit.json"))
}

pub fn load_from(path: &Path) -> ChitConfig {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<ChitConfig>(&s).ok())
        .unwrap_or_default()
}

pub fn save_to(path: &Path, config: &ChitConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| format!("write {}: {e}", path.display()))
}

pub fn load() -> ChitConfig {
    match config_path() {
        Ok(p) => load_from(&p),
        Err(_) => ChitConfig::default(),
    }
}

pub fn save(config: &ChitConfig) -> Result<(), String> {
    save_to(&config_path()?, config)
}

pub fn set_pack_path_persisted(pack: &Path) -> Result<(), String> {
    let mut cfg = load();
    cfg.pack_path = Some(pack.to_string_lossy().into_owned());
    save(&cfg)
}

/// Legacy default pack: `~/.personal-os/personal-os`
pub fn default_pack_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or("cannot resolve home directory (HOME/USERPROFILE unset)")?;
    Ok(PathBuf::from(home).join(".personal-os").join("personal-os"))
}

/// Resolve which pack to use before Host starts.
/// 1. `config.pack_path` when set and non-empty
/// 2. Else legacy default dir if it already exists
/// 3. Else `None` (caller must pick a folder)
pub fn resolve_pack_path(config: &ChitConfig, legacy_default: &Path) -> Option<PathBuf> {
    if let Some(raw) = config.pack_path.as_ref() {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    if legacy_default.is_dir() {
        return Some(legacy_default.to_path_buf());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn round_trip_config() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("chit.json");
        let mut cfg = ChitConfig::default();
        cfg.pack_path = Some("/tmp/pack".into());
        cfg.skill_links
            .insert("skill1".into(), vec!["/tmp/agent/a.md".into()]);
        save_to(&path, &cfg).unwrap();
        assert_eq!(load_from(&path), cfg);
    }

    #[test]
    fn resolve_prefers_saved_path() {
        let dir = tempdir().unwrap();
        let legacy = dir.path().join("legacy");
        std::fs::create_dir_all(&legacy).unwrap();
        let cfg = ChitConfig {
            pack_path: Some(dir.path().join("chosen").to_string_lossy().into_owned()),
            skill_links: HashMap::new(),
        };
        let resolved = resolve_pack_path(&cfg, &legacy).unwrap();
        assert_eq!(resolved, dir.path().join("chosen"));
    }

    #[test]
    fn resolve_falls_back_to_existing_legacy() {
        let dir = tempdir().unwrap();
        let legacy = dir.path().join("personal-os");
        std::fs::create_dir_all(&legacy).unwrap();
        let resolved = resolve_pack_path(&ChitConfig::default(), &legacy).unwrap();
        assert_eq!(resolved, legacy);
    }

    #[test]
    fn resolve_none_when_no_saved_and_no_legacy() {
        let dir = tempdir().unwrap();
        let legacy = dir.path().join("missing");
        assert!(resolve_pack_path(&ChitConfig::default(), &legacy).is_none());
    }
}
