//! Symlink pack skills into a user-chosen agent skills directory.

use crate::paiku_config;
use crate::skills::SkillsStore;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillLink {
    pub path: String,
    pub ok: bool,
}

fn skill_abs_path(pack: &Path, skill_rel: &str) -> PathBuf {
    pack.join(skill_rel)
}

fn link_filename(skill_rel: &str) -> Result<String, String> {
    Path::new(skill_rel)
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_string())
        .ok_or_else(|| format!("invalid skill path: {skill_rel}"))
}

/// Create `<target_dir>/<skill-file>` → absolute pack skill file.
pub fn link_skill(
    pack: &Path,
    skills: &SkillsStore,
    skill_id: &str,
    target_dir: &str,
) -> Result<SkillLink, String> {
    let config_file = paiku_config::config_path()?;
    link_skill_with_config(pack, skills, skill_id, target_dir, &config_file)
}

pub fn link_skill_with_config(
    pack: &Path,
    skills: &SkillsStore,
    skill_id: &str,
    target_dir: &str,
    config_file: &Path,
) -> Result<SkillLink, String> {
    let skill = skills
        .get_skill(skill_id)?
        .ok_or_else(|| format!("skill not found: {skill_id}"))?;
    let target_dir = PathBuf::from(target_dir.trim());
    if target_dir.as_os_str().is_empty() {
        return Err("target directory must not be empty".into());
    }
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("create {}: {e}", target_dir.display()))?;

    let source = skill_abs_path(pack, &skill.path);
    if !source.is_file() {
        return Err(format!("skill file missing: {}", source.display()));
    }
    let source = fs::canonicalize(&source).map_err(|e| format!("canonicalize source: {e}"))?;

    let name = link_filename(&skill.path)?;
    let link_path = target_dir.join(&name);

    if link_path.exists() || link_path.symlink_metadata().is_ok() {
        let meta = fs::symlink_metadata(&link_path)
            .map_err(|e| format!("stat {}: {e}", link_path.display()))?;
        if meta.file_type().is_symlink() {
            let current = fs::read_link(&link_path)
                .map_err(|e| format!("read link {}: {e}", link_path.display()))?;
            let current_abs = if current.is_absolute() {
                current
            } else {
                link_path
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(current)
            };
            if let Ok(canon) = fs::canonicalize(&current_abs) {
                if canon == source {
                    record_link(config_file, &skill.id, &link_path)?;
                    return Ok(SkillLink {
                        path: link_path.to_string_lossy().into_owned(),
                        ok: true,
                    });
                }
            }
            fs::remove_file(&link_path)
                .map_err(|e| format!("remove existing symlink {}: {e}", link_path.display()))?;
        } else {
            return Err(format!(
                "refusing to overwrite existing file: {}",
                link_path.display()
            ));
        }
    }

    create_symlink(&source, &link_path)?;
    record_link(config_file, &skill.id, &link_path)?;
    Ok(SkillLink {
        path: link_path.to_string_lossy().into_owned(),
        ok: true,
    })
}

pub fn unlink_skill(skill_id: &str, link_path: &str) -> Result<bool, String> {
    let config_file = paiku_config::config_path()?;
    unlink_skill_with_config(skill_id, link_path, &config_file)
}

pub fn unlink_skill_with_config(
    skill_id: &str,
    link_path: &str,
    config_file: &Path,
) -> Result<bool, String> {
    let link_path = PathBuf::from(link_path.trim());
    if link_path.as_os_str().is_empty() {
        return Err("link path must not be empty".into());
    }
    let meta = match fs::symlink_metadata(&link_path) {
        Ok(m) => m,
        Err(_) => {
            forget_link(config_file, skill_id, &link_path)?;
            return Ok(false);
        }
    };
    if !meta.file_type().is_symlink() {
        return Err(format!(
            "not a symlink (refusing to delete): {}",
            link_path.display()
        ));
    }
    fs::remove_file(&link_path).map_err(|e| format!("remove {}: {e}", link_path.display()))?;
    forget_link(config_file, skill_id, &link_path)?;
    Ok(true)
}

pub fn list_links_for(skill_id: &str, pack: &Path, skill_rel: &str) -> Vec<SkillLink> {
    let Ok(config_file) = paiku_config::config_path() else {
        return Vec::new();
    };
    list_links_for_with_config(skill_id, pack, skill_rel, &config_file)
}

pub fn list_links_for_with_config(
    skill_id: &str,
    pack: &Path,
    skill_rel: &str,
    config_file: &Path,
) -> Vec<SkillLink> {
    let cfg = paiku_config::load_from(config_file);
    let Some(paths) = cfg.skill_links.get(skill_id) else {
        return Vec::new();
    };
    let source = skill_abs_path(pack, skill_rel);
    let source_canon = fs::canonicalize(&source).ok();
    paths
        .iter()
        .map(|p| {
            let path = PathBuf::from(p);
            let ok = path
                .symlink_metadata()
                .ok()
                .filter(|m| m.file_type().is_symlink())
                .and_then(|_| fs::read_link(&path).ok())
                .and_then(|target| {
                    let abs = if target.is_absolute() {
                        target
                    } else {
                        path.parent()
                            .unwrap_or_else(|| Path::new("."))
                            .join(target)
                    };
                    fs::canonicalize(abs).ok()
                })
                .zip(source_canon.clone())
                .is_some_and(|(a, b)| a == b);
            SkillLink {
                path: p.clone(),
                ok,
            }
        })
        .collect()
}

fn record_link(config_file: &Path, skill_id: &str, link_path: &Path) -> Result<(), String> {
    let mut cfg = paiku_config::load_from(config_file);
    let entry = cfg.skill_links.entry(skill_id.to_string()).or_default();
    let s = link_path.to_string_lossy().into_owned();
    if !entry.iter().any(|p| p == &s) {
        entry.push(s);
    }
    paiku_config::save_to(config_file, &cfg)
}

fn forget_link(config_file: &Path, skill_id: &str, link_path: &Path) -> Result<(), String> {
    let mut cfg = paiku_config::load_from(config_file);
    let s = link_path.to_string_lossy().into_owned();
    if let Some(entry) = cfg.skill_links.get_mut(skill_id) {
        entry.retain(|p| p != &s);
        if entry.is_empty() {
            cfg.skill_links.remove(skill_id);
        }
    }
    paiku_config::save_to(config_file, &cfg)
}

/// Well-known agent skill directories (Claude / Cursor / Codex-style Agents).
pub fn default_agent_skill_dirs(
    home: &Path,
    workspace: Option<&Path>,
) -> Vec<PathBuf> {
    let mut dirs = vec![
        home.join(".claude/skills"),
        home.join(".cursor/skills"),
        home.join(".agents/skills"),
    ];
    if let Some(ws) = workspace {
        if !ws.as_os_str().is_empty() {
            dirs.push(ws.join(".cursor/skills"));
        }
    }
    dirs
}

#[derive(Debug, Clone, Default)]
pub struct AutoLinkReport {
    pub linked: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
}

/// Idempotently symlink every pack skill into each target agent dir.
/// Skips non-symlink collisions; does not fail the whole pass on one error.
pub fn auto_link_pack_skills(
    pack: &Path,
    skills: &SkillsStore,
    target_dirs: &[PathBuf],
    config_file: &Path,
) -> AutoLinkReport {
    let mut report = AutoLinkReport::default();
    let Ok(list) = skills.list_skills() else {
        report.errors.push("list_skills failed".into());
        return report;
    };
    for skill in list {
        for dir in target_dirs {
            let dir_s = dir.to_string_lossy();
            match link_skill_with_config(pack, skills, &skill.id, &dir_s, config_file) {
                Ok(_) => report.linked += 1,
                Err(err) if err.contains("refusing to overwrite") => report.skipped += 1,
                Err(err) => report.errors.push(format!("{}: {err}", dir.display())),
            }
        }
    }
    report
}

fn create_symlink(source: &Path, link_path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(source, link_path)
            .map_err(|e| format!("symlink {} → {}: {e}", link_path.display(), source.display()))
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(source, link_path).map_err(|e| {
            format!("symlink {} → {}: {e}", link_path.display(), source.display())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::{SkillInput, SkillsStore};
    use tempfile::tempdir;

    fn write_skill(pack: &Path) -> (String, String) {
        let store = SkillsStore::new(pack.to_path_buf());
        let skill = store
            .upsert_skill(SkillInput {
                id: None,
                title: "Demo Skill".into(),
                body: "Do the thing.\n".into(),
                tags: None,
            })
            .unwrap();
        (skill.id, skill.path)
    }

    #[test]
    fn link_and_unlink_skill_symlink() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("paiku.json");
        let pack = dir.path().join("pack");
        std::fs::create_dir_all(&pack).unwrap();
        let (id, rel) = write_skill(&pack);
        let agent = dir.path().join("agent-skills");
        std::fs::create_dir_all(&agent).unwrap();

        let store = SkillsStore::new(pack.clone());
        let linked =
            link_skill_with_config(&pack, &store, &id, agent.to_str().unwrap(), &config).unwrap();
        assert!(PathBuf::from(&linked.path)
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink());

        let listed = list_links_for_with_config(&id, &pack, &rel, &config);
        assert_eq!(listed.len(), 1);
        assert!(listed[0].ok);

        assert!(unlink_skill_with_config(&id, &linked.path, &config).unwrap());
        assert!(!PathBuf::from(&linked.path).exists());
        assert!(list_links_for_with_config(&id, &pack, &rel, &config).is_empty());
    }

    #[test]
    fn refuses_to_overwrite_regular_file() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("paiku.json");
        let pack = dir.path().join("pack");
        std::fs::create_dir_all(&pack).unwrap();
        let (id, rel) = write_skill(&pack);
        let agent = dir.path().join("agent");
        std::fs::create_dir_all(&agent).unwrap();
        let name = Path::new(&rel).file_name().unwrap();
        std::fs::write(agent.join(name), "nope").unwrap();

        let store = SkillsStore::new(pack.clone());
        let err =
            link_skill_with_config(&pack, &store, &id, agent.to_str().unwrap(), &config)
                .unwrap_err();
        assert!(err.contains("refusing"));
    }

    #[test]
    fn auto_link_is_idempotent_and_skips_regular_collisions() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("paiku.json");
        let pack = dir.path().join("pack");
        std::fs::create_dir_all(&pack).unwrap();
        let (id, rel) = write_skill(&pack);
        let store = SkillsStore::new(pack.clone());

        let claude = dir.path().join("home/.claude/skills");
        let cursor = dir.path().join("home/.cursor/skills");
        let collide = dir.path().join("home/.agents/skills");
        std::fs::create_dir_all(&collide).unwrap();
        let name = Path::new(&rel).file_name().unwrap();
        std::fs::write(collide.join(name), "nope").unwrap();

        let dirs = vec![claude.clone(), cursor.clone(), collide];
        // 3 default p-* skills + demo = 4 skills × 3 dirs; collide only blocks the demo filename.
        let r1 = auto_link_pack_skills(&pack, &store, &dirs, &config);
        assert_eq!(r1.linked, 11);
        assert_eq!(r1.skipped, 1);
        assert!(claude.join("p-feature-skill.md").symlink_metadata().unwrap().file_type().is_symlink());

        let r2 = auto_link_pack_skills(&pack, &store, &dirs, &config);
        assert_eq!(r2.linked, 11);
        assert!(PathBuf::from(&claude)
            .join(name)
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink());
        let _ = id;
    }

    #[test]
    fn default_agent_dirs_include_workspace_cursor() {
        let home = PathBuf::from("/tmp/fake-home");
        let ws = PathBuf::from("/tmp/proj");
        let dirs = default_agent_skill_dirs(&home, Some(&ws));
        assert!(dirs.iter().any(|d| d.ends_with(".claude/skills")));
        assert!(dirs.iter().any(|d| d.ends_with(".cursor/skills")));
        assert!(dirs.iter().any(|d| d == &ws.join(".cursor/skills")));
        assert!(dirs.iter().any(|d| d.ends_with(".agents/skills")));
    }
}
