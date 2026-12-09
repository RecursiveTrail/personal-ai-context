//! Symlink pack skills into a user-chosen agent skills directory.

use crate::paiku_config;
use crate::skills::{is_folder_skill_path, skill_folder_slug, skill_slug, SkillsStore};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillLink {
    pub path: String,
    pub ok: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillLinkIssue {
    pub skill_slug: String,
    pub target_dir: String,
    pub source_path: String,
    pub link_path: String,
    pub reason: String,
    pub command: String,
}

fn link_filename(skill_rel: &str) -> Result<String, String> {
    Path::new(skill_rel)
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_string())
        .ok_or_else(|| format!("invalid skill path: {skill_rel}"))
}

/// For folder skills (`skills/<slug>/SKILL.md`), link `<target_dir>/<slug>` → `<pack>/skills/<slug>`.
/// For legacy flat skills (`skills/<slug>.md`), link `<target_dir>/<slug>.md` → `<pack>/skills/<slug>.md`.
pub fn skill_link_source_and_name(
    pack: &Path,
    skill_rel: &str,
) -> Result<(PathBuf, String), String> {
    if let Some(slug) = skill_folder_slug(skill_rel) {
        return Ok((pack.join("skills").join(slug), slug.to_string()));
    }
    Ok((pack.join(skill_rel), link_filename(skill_rel)?))
}

/// Create `<target_dir>/<skill-name>` → absolute pack skill directory (or legacy `.md` file).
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

    let (source_raw, name) = skill_link_source_and_name(pack, &skill.path)?;
    if is_folder_skill_path(&skill.path) {
        if !source_raw.is_dir() {
            return Err(format!("skill directory missing: {}", source_raw.display()));
        }
    } else if !source_raw.is_file() {
        return Err(format!("skill file missing: {}", source_raw.display()));
    }
    let source =
        fs::canonicalize(&source_raw).map_err(|e| format!("canonicalize source: {e}"))?;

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
        } else if meta.is_dir() {
            return Err(format!(
                "refusing to overwrite existing directory: {}",
                link_path.display()
            ));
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
    let Ok((source, _)) = skill_link_source_and_name(pack, skill_rel) else {
        return Vec::new();
    };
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AutoLinkReport {
    pub skill_count: usize,
    pub target_count: usize,
    pub linked: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
    pub issues: Vec<SkillLinkIssue>,
}

impl AutoLinkReport {
    pub fn is_healthy(&self) -> bool {
        self.issues.is_empty() && self.errors.is_empty()
    }

    pub fn summary_line(&self) -> String {
        if self.is_healthy() {
            format!(
                "{} skill{} in pack; {} linked",
                self.skill_count,
                if self.skill_count == 1 { "" } else { "s" },
                self.linked
            )
        } else {
            let issue_count = self.issues.len().max(self.errors.len());
            format!(
                "{} skill{} in pack; {} linked — {} link issue{} need{} attention",
                self.skill_count,
                if self.skill_count == 1 { "" } else { "s" },
                self.linked,
                issue_count,
                if issue_count == 1 { "" } else { "s" },
                if issue_count == 1 { "s" } else { "" },
            )
        }
    }

    pub fn details_text(&self) -> String {
        if self.issues.is_empty() {
            return self.errors.join("\n");
        }
        let mut lines: Vec<String> = self
            .issues
            .iter()
            .take(3)
            .map(|i| format!("Could not link `{}` → {} ({})", i.skill_slug, i.link_path, i.reason))
            .collect();
        if self.issues.len() > 3 {
            lines.push(format!("…and {} more", self.issues.len() - 3));
        }
        lines.join("\n")
    }

    pub fn combined_command(&self) -> String {
        let mut cmds: Vec<&str> = Vec::new();
        for issue in &self.issues {
            if !issue.command.is_empty() && !cmds.contains(&issue.command.as_str()) {
                cmds.push(&issue.command);
            }
        }
        cmds.join("\n")
    }
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Idempotently symlink every pack skill into each target agent dir.
/// Skips non-symlink collisions; records actionable [`SkillLinkIssue`]s for UI prompts.
pub fn auto_link_pack_skills(
    pack: &Path,
    skills: &SkillsStore,
    target_dirs: &[PathBuf],
    config_file: &Path,
) -> AutoLinkReport {
    let mut report = AutoLinkReport {
        target_count: target_dirs.len(),
        ..Default::default()
    };
    let Ok(list) = skills.list_skills() else {
        report.errors.push("list_skills failed".into());
        return report;
    };
    report.skill_count = list.len();
    for skill in list {
        let slug = skill_slug(&skill.path);
        let source_and_name = skill_link_source_and_name(pack, &skill.path);
        for dir in target_dirs {
            let dir_s = dir.to_string_lossy();
            match link_skill_with_config(pack, skills, &skill.id, &dir_s, config_file) {
                Ok(_) => report.linked += 1,
                Err(err) => {
                    let (source_path, link_path) = match &source_and_name {
                        Ok((src, name)) => (
                            fs::canonicalize(src)
                                .unwrap_or_else(|_| src.clone())
                                .display()
                                .to_string(),
                            dir.join(name).display().to_string(),
                        ),
                        Err(_) => (
                            pack.join(&skill.path).display().to_string(),
                            dir.join(&slug).display().to_string(),
                        ),
                    };
                    let (reason, command) = if err.contains("refusing to overwrite") {
                        report.skipped += 1;
                        let reason = if err.contains("existing directory") {
                            "directory exists and is not a symlink".to_string()
                        } else {
                            "file exists and is not a symlink".to_string()
                        };
                        let command = format!(
                            "mv {} {} && ln -s {} {}",
                            shell_quote(&link_path),
                            shell_quote(&format!("{link_path}.bak")),
                            shell_quote(&source_path),
                            shell_quote(&link_path),
                        );
                        (reason, command)
                    } else {
                        report.errors.push(format!("{}: {err}", dir.display()));
                        let command = format!(
                            "mkdir -p {} && ln -s {} {}",
                            shell_quote(&dir_s),
                            shell_quote(&source_path),
                            shell_quote(&link_path),
                        );
                        (err, command)
                    };
                    report.issues.push(SkillLinkIssue {
                        skill_slug: slug.clone(),
                        target_dir: dir_s.into_owned(),
                        source_path,
                        link_path,
                        reason,
                        command,
                    });
                }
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
        if source.is_dir() {
            std::os::windows::fs::symlink_dir(source, link_path).map_err(|e| {
                format!("symlink {} → {}: {e}", link_path.display(), source.display())
            })
        } else {
            std::os::windows::fs::symlink_file(source, link_path).map_err(|e| {
                format!("symlink {} → {}: {e}", link_path.display(), source.display())
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::{serialize_skill, Skill, SkillInput, SkillsStore};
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
    fn link_and_unlink_folder_skill_symlink() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("paiku.json");
        let pack = dir.path().join("pack");
        std::fs::create_dir_all(&pack).unwrap();
        let (id, rel) = write_skill(&pack);
        assert_eq!(rel, "skills/demo-skill/SKILL.md");
        let agent = dir.path().join("agent-skills");
        std::fs::create_dir_all(&agent).unwrap();

        let store = SkillsStore::new(pack.clone());
        let linked =
            link_skill_with_config(&pack, &store, &id, agent.to_str().unwrap(), &config).unwrap();
        let link_path = PathBuf::from(&linked.path);
        assert_eq!(link_path, agent.join("demo-skill"));
        assert!(link_path.symlink_metadata().unwrap().file_type().is_symlink());
        assert!(link_path.join("SKILL.md").is_file());

        let listed = list_links_for_with_config(&id, &pack, &rel, &config);
        assert_eq!(listed.len(), 1);
        assert!(listed[0].ok);

        assert!(unlink_skill_with_config(&id, &linked.path, &config).unwrap());
        assert!(!link_path.exists());
        assert!(pack.join("skills/demo-skill/SKILL.md").is_file());
        assert!(list_links_for_with_config(&id, &pack, &rel, &config).is_empty());
    }

    #[test]
    fn refuses_to_overwrite_regular_file_or_directory() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("paiku.json");
        let pack = dir.path().join("pack");
        std::fs::create_dir_all(&pack).unwrap();
        let (id, _) = write_skill(&pack);
        let agent = dir.path().join("agent");
        std::fs::create_dir_all(&agent).unwrap();
        std::fs::write(agent.join("demo-skill"), "nope").unwrap();

        let store = SkillsStore::new(pack.clone());
        let err =
            link_skill_with_config(&pack, &store, &id, agent.to_str().unwrap(), &config)
                .unwrap_err();
        assert!(err.contains("refusing"));

        std::fs::remove_file(agent.join("demo-skill")).unwrap();
        std::fs::create_dir_all(agent.join("demo-skill")).unwrap();
        let err2 =
            link_skill_with_config(&pack, &store, &id, agent.to_str().unwrap(), &config)
                .unwrap_err();
        assert!(err2.contains("refusing to overwrite existing directory"));
    }

    #[test]
    fn auto_link_is_idempotent_and_reports_collisions_for_folder_and_flat_skills() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("paiku.json");
        let pack = dir.path().join("pack");
        std::fs::create_dir_all(&pack).unwrap();
        let (id, _rel) = write_skill(&pack);
        let store = SkillsStore::new(pack.clone());

        // Add a legacy flat skill too (dual-read + link).
        let legacy = Skill {
            id: "skill_legacy_flat".into(),
            title: "legacy-flat".into(),
            tags: vec![],
            created: "2026-01-01T00:00:00Z".into(),
            updated: "2026-01-01T00:00:00Z".into(),
            body: "# Legacy\n".into(),
            path: "skills/legacy-flat.md".into(),
        };
        std::fs::write(
            pack.join("skills/legacy-flat.md"),
            serialize_skill(&legacy),
        )
        .unwrap();

        let claude = dir.path().join("home/.claude/skills");
        let cursor = dir.path().join("home/.cursor/skills");
        let collide = dir.path().join("home/.agents/skills");
        std::fs::create_dir_all(&collide).unwrap();
        std::fs::write(collide.join("demo-skill"), "nope").unwrap();

        let dirs = vec![claude.clone(), cursor.clone(), collide.clone()];
        // 8 default p-* folders + demo-skill folder + legacy-flat.md = 10 skills × 3 dirs = 30;
        // collide blocks `demo-skill` in `.agents/skills`.
        let r1 = auto_link_pack_skills(&pack, &store, &dirs, &config);
        assert_eq!(r1.skill_count, 10);
        assert_eq!(r1.linked, 29);
        assert_eq!(r1.skipped, 1);
        assert!(!r1.is_healthy());
        assert_eq!(r1.issues.len(), 1);
        assert_eq!(r1.issues[0].skill_slug, "demo-skill");
        assert!(r1.issues[0].reason.contains("not a symlink"));
        assert!(r1.issues[0].command.contains("ln -s"));
        assert!(r1.details_text().contains("demo-skill"));
        assert!(claude
            .join("p-feature-skill")
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(claude.join("p-feature-skill/SKILL.md").is_file());
        assert!(claude
            .join("p-grill")
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(claude
            .join("legacy-flat.md")
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink());

        let r2 = auto_link_pack_skills(&pack, &store, &dirs, &config);
        assert_eq!(r2.linked, 29);
        assert!(claude
            .join("demo-skill")
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink());

        // Clear collision → healthy report.
        std::fs::remove_file(collide.join("demo-skill")).unwrap();
        let r3 = auto_link_pack_skills(&pack, &store, &dirs, &config);
        assert_eq!(r3.linked, 30);
        assert!(r3.is_healthy());
        assert!(r3.combined_command().is_empty());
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
