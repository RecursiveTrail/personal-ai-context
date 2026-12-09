//! Pack-backed skills at `<pack>/skills/<slug>.md`.

use crate::pack::note::slugify_title;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const SKILLS_DIR: &str = "skills";
const META_DIR: &str = "_meta";
/// Records which default skills were already offered to this pack, so user
/// edits and deletions are never undone by a later seed pass.
const DEFAULTS_MARKER: &str = "default-skills.json";

/// First-party skill shipped with Paiku and seeded into `<pack>/skills/<slug>.md`.
pub struct DefaultSkill {
    pub slug: &'static str,
    pub version: u32,
    pub description: &'static str,
    pub tags: &'static [&'static str],
    pub body: &'static str,
}

pub const DEFAULT_SKILLS: &[DefaultSkill] = &[
    DefaultSkill {
        slug: "p-writing-skill",
        version: 1,
        description: "Use when writing or editing an agent skill: short, one-job, actionable Markdown.",
        tags: &["paiku", "writing"],
        body: include_str!("../resources/default-skills/p-writing-skill.md"),
    },
    DefaultSkill {
        slug: "p-helper",
        version: 1,
        description: "Use to save or retrieve personal context via Personal OS MCP and create notes, shelves, or skills in the Paiku pack.",
        tags: &["paiku", "mcp"],
        body: include_str!("../resources/default-skills/p-helper.md"),
    },
    DefaultSkill {
        slug: "p-feature-skill",
        version: 1,
        description: "Use when starting a feature: scaffold a feature skill with kb/ (research, decisions, status) and run paiku-pm, paiku-dev, paiku-qa.",
        tags: &["paiku", "workflow"],
        body: include_str!("../resources/default-skills/p-feature-skill.md"),
    },
];

#[derive(Debug, Default, Serialize, Deserialize)]
struct DefaultsMarker {
    #[serde(default)]
    seeded: BTreeMap<String, u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    pub id: String,
    pub title: String,
    pub tags: Vec<String>,
    pub created: String,
    pub updated: String,
    pub body: String,
    pub path: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillInput {
    pub id: Option<String>,
    pub title: String,
    pub body: String,
    pub tags: Option<Vec<String>>,
}

pub struct SkillsStore {
    pack_root: PathBuf,
}

impl SkillsStore {
    pub fn new(pack_root: PathBuf) -> Self {
        Self { pack_root }
    }

    fn skills_dir(&self) -> PathBuf {
        self.pack_root.join(SKILLS_DIR)
    }

    fn defaults_marker_path(&self) -> PathBuf {
        self.pack_root.join(META_DIR).join(DEFAULTS_MARKER)
    }

    /// Ensure `<pack>/skills` exists and seed the default `p-*` skills once.
    /// Seeding failures are logged, never fatal for listing.
    pub fn ensure_skills_dir(&self) -> Result<PathBuf, String> {
        let dir = self.skills_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
        if let Err(err) = self.seed_default_skills() {
            eprintln!("paiku skills step=seed_defaults_fail err={err}");
        }
        Ok(dir)
    }

    /// Copy each [`DEFAULT_SKILLS`] template into the pack the first time it is
    /// offered. Existing files (user-customized) are never overwritten, and a
    /// default the user deleted is not re-created. Returns newly written slugs.
    pub fn seed_default_skills(&self) -> Result<Vec<String>, String> {
        let dir = self.skills_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
        let marker_path = self.defaults_marker_path();
        let mut marker: DefaultsMarker = fs::read_to_string(&marker_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        let mut written = Vec::new();
        let mut changed = false;
        for default in DEFAULT_SKILLS {
            if marker.seeded.contains_key(default.slug) {
                continue;
            }
            let dest = dir.join(format!("{}.md", default.slug));
            if fs::symlink_metadata(&dest).is_err() {
                fs::write(&dest, serialize_default_skill(default))
                    .map_err(|e| format!("write {}: {e}", dest.display()))?;
                written.push(default.slug.to_string());
            }
            marker.seeded.insert(default.slug.to_string(), default.version);
            changed = true;
        }
        if changed {
            if let Some(parent) = marker_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("create {}: {e}", parent.display()))?;
            }
            let json = serde_json::to_string_pretty(&marker).map_err(|e| e.to_string())?;
            fs::write(&marker_path, json + "\n")
                .map_err(|e| format!("write {}: {e}", marker_path.display()))?;
        }
        Ok(written)
    }

    pub fn list_skills(&self) -> Result<Vec<Skill>, String> {
        let dir = self.ensure_skills_dir()?;
        let mut skills = Vec::new();
        let entries = fs::read_dir(&dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            if path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("._"))
            {
                continue;
            }
            let rel = format!(
                "{SKILLS_DIR}/{}",
                path.file_name().unwrap().to_string_lossy()
            );
            match read_skill_file(&path, &rel) {
                Ok(skill) => skills.push(skill),
                Err(_) => continue, // skip corrupt files
            }
        }
        skills.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        Ok(skills)
    }

    pub fn get_skill(&self, id_or_path: &str) -> Result<Option<Skill>, String> {
        let _ = self.ensure_skills_dir()?;
        for skill in self.list_skills()? {
            if skill.id == id_or_path || skill.path == id_or_path {
                return Ok(Some(skill));
            }
        }
        // Direct path under skills/
        if let Some(name) = id_or_path.strip_prefix(&format!("{SKILLS_DIR}/")) {
            let path = self.skills_dir().join(name);
            if path.is_file() {
                let rel = format!("{SKILLS_DIR}/{name}");
                return Ok(Some(read_skill_file(&path, &rel)?));
            }
        }
        Ok(None)
    }

    pub fn upsert_skill(&self, input: SkillInput) -> Result<Skill, String> {
        let dir = self.ensure_skills_dir()?;
        let title = input.title.trim();
        if title.is_empty() {
            return Err("title must not be empty".into());
        }
        let now = Utc::now().to_rfc3339();
        let tags = input.tags.unwrap_or_default();

        if let Some(id) = input.id.as_deref().filter(|id| !id.is_empty()) {
            let existing = self
                .get_skill(id)?
                .ok_or_else(|| format!("skill not found: {id}"))?;
            let new_path_rel = self.unique_path(title, Some(id))?;
            let skill = Skill {
                id: existing.id,
                title: title.into(),
                tags,
                created: existing.created,
                updated: now,
                body: input.body,
                path: new_path_rel.clone(),
            };
            let dest = self.pack_root.join(&new_path_rel);
            fs::write(&dest, serialize_skill(&skill))
                .map_err(|e| format!("write {}: {e}", dest.display()))?;
            if existing.path != new_path_rel {
                let old = self.pack_root.join(&existing.path);
                if old != dest && old.exists() {
                    let _ = fs::remove_file(old);
                }
            }
            return Ok(skill);
        }

        let path_rel = self.unique_path(title, None)?;
        let skill = Skill {
            id: new_skill_id(),
            title: title.into(),
            tags,
            created: now.clone(),
            updated: now,
            body: input.body,
            path: path_rel.clone(),
        };
        let dest = dir.join(
            Path::new(&path_rel)
                .file_name()
                .ok_or_else(|| "invalid skill path".to_string())?,
        );
        fs::write(&dest, serialize_skill(&skill))
            .map_err(|e| format!("write {}: {e}", dest.display()))?;
        Ok(skill)
    }

    pub fn delete_skill(&self, id_or_path: &str) -> Result<bool, String> {
        let Some(skill) = self.get_skill(id_or_path)? else {
            return Ok(false);
        };
        let path = self.pack_root.join(&skill.path);
        fs::remove_file(&path).map_err(|e| format!("delete {}: {e}", path.display()))?;
        Ok(true)
    }

    fn unique_path(&self, title: &str, own_id: Option<&str>) -> Result<String, String> {
        let slug = {
            let s = slugify_title(title);
            if s == "note" {
                "skill".to_owned()
            } else {
                s
            }
        };
        let dir = self.skills_dir();
        let mut counter = 0u32;
        loop {
            let name = if counter == 0 {
                format!("{slug}.md")
            } else {
                format!("{slug}-{counter}.md")
            };
            let candidate = dir.join(&name);
            let rel = format!("{SKILLS_DIR}/{name}");
            if !candidate.exists() {
                return Ok(rel);
            }
            if let Some(id) = own_id {
                if let Ok(existing) = read_skill_file(&candidate, &rel) {
                    if existing.id == id {
                        return Ok(rel);
                    }
                }
            }
            counter += 1;
            if counter > 10_000 {
                return Err("could not allocate unique skill filename".into());
            }
        }
    }
}

fn new_skill_id() -> String {
    let hex = Uuid::new_v4().simple().to_string();
    format!("skill_{}", &hex[..12])
}

/// Paiku skill frontmatter plus agent-facing `name` / `description` keys
/// (ignored by the pack parser, read by Claude / Cursor / Codex skill loaders).
fn serialize_default_skill(default: &DefaultSkill) -> String {
    let now = Utc::now().to_rfc3339();
    let skill = Skill {
        id: new_skill_id(),
        title: default.slug.into(),
        tags: default.tags.iter().map(|t| (*t).to_string()).collect(),
        created: now.clone(),
        updated: now,
        body: default.body.into(),
        path: format!("{SKILLS_DIR}/{}.md", default.slug),
    };
    let agent_keys = format!(
        "---\nname: {}\ndescription: {}\n",
        default.slug,
        serde_json::to_string(default.description).expect("string")
    );
    serialize_skill(&skill).replacen("---\n", &agent_keys, 1)
}

pub fn serialize_skill(skill: &Skill) -> String {
    let mut lines = vec![
        "---".to_owned(),
        format!("id: {}", skill.id),
        format!(
            "title: {}",
            serde_json::to_string(&skill.title).expect("string")
        ),
    ];
    if skill.tags.is_empty() {
        lines.push("tags: []".to_owned());
    } else {
        lines.push("tags:".to_owned());
        lines.extend(skill.tags.iter().map(|tag| {
            format!(
                "  - {}",
                serde_json::to_string(tag).expect("string")
            )
        }));
    }
    lines.extend([
        format!("created: {}", skill.created),
        format!("updated: {}", skill.updated),
        "---".to_owned(),
        String::new(),
        skill.body.trim_end().to_owned(),
        String::new(),
    ]);
    lines.join("\n")
}

fn read_skill_file(path: &Path, rel: &str) -> Result<Skill, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    parse_skill(&raw, rel)
}

fn parse_skill(markdown: &str, path: &str) -> Result<Skill, String> {
    let markdown = markdown
        .strip_prefix("---\n")
        .or_else(|| markdown.strip_prefix("---\r\n"))
        .ok_or_else(|| format!("invalid skill {path}: missing opening frontmatter"))?;
    let (frontmatter, body) = markdown
        .split_once("\n---")
        .ok_or_else(|| format!("invalid skill {path}: missing closing frontmatter"))?;
    let body = body
        .strip_prefix("\r\n")
        .or_else(|| body.strip_prefix('\n'))
        .or_else(|| body.strip_prefix('\r'))
        .unwrap_or(body);
    let body = body.strip_prefix('\n').unwrap_or(body).to_owned();

    let mut id = None;
    let mut title = None;
    let mut tags = Vec::new();
    let mut created = None;
    let mut updated = None;
    let mut reading_tags = false;

    for line in frontmatter.lines() {
        if reading_tags {
            if let Some(value) = line.trim_start().strip_prefix("- ") {
                tags.push(parse_scalar(value)?);
                continue;
            }
            reading_tags = false;
        }
        let Some((key, raw_value)) = line.split_once(':') else {
            continue;
        };
        let value = raw_value.trim();
        match key.trim() {
            "id" => id = Some(parse_scalar(value)?),
            "title" => title = Some(parse_scalar(value)?),
            "tags" if value.is_empty() => reading_tags = true,
            "tags" if value == "[]" => tags.clear(),
            "created" => created = Some(parse_scalar(value)?),
            "updated" => updated = Some(parse_scalar(value)?),
            _ => {}
        }
    }

    Ok(Skill {
        id: id.filter(|s| !s.is_empty()).ok_or_else(|| format!("invalid skill {path}: missing id"))?,
        title: title
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("invalid skill {path}: missing title"))?,
        tags,
        created: created
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("invalid skill {path}: missing created"))?,
        updated: updated
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("invalid skill {path}: missing updated"))?,
        body,
        path: path.to_owned(),
    })
}

fn parse_scalar(value: &str) -> Result<String, String> {
    if value.starts_with('"') {
        serde_json::from_str(value).map_err(|e| e.to_string())
    } else {
        Ok(value.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT_SLUGS: [&str; 3] = ["p-feature-skill", "p-helper", "p-writing-skill"];

    #[test]
    fn bootstrap_seeds_default_p_skills() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        let skills_dir = store.ensure_skills_dir().unwrap();
        assert!(skills_dir.is_dir());
        for slug in DEFAULT_SLUGS {
            assert!(skills_dir.join(format!("{slug}.md")).is_file(), "{slug}");
        }
        let listed = store.list_skills().unwrap();
        let titles: Vec<_> = listed.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, DEFAULT_SLUGS);
        for skill in &listed {
            assert!(skill.id.starts_with("skill_"));
            assert_eq!(skill.path, format!("skills/{}.md", skill.title));
            assert!(skill.body.starts_with(&format!("# {}", skill.title)), "{}", skill.body);
            assert!(skill.tags.contains(&"paiku".to_string()));
        }
        let raw = fs::read_to_string(skills_dir.join("p-helper.md")).unwrap();
        assert!(raw.starts_with("---\nname: p-helper\ndescription: \"Use "), "{raw}");
        let feature = store.get_skill("skills/p-feature-skill.md").unwrap().unwrap();
        for needle in ["kb/", "research.md", "decisions.md", "status.md", "paiku-pm", "paiku-dev", "paiku-qa", "Antigravity"] {
            assert!(feature.body.contains(needle), "p-feature-skill missing {needle}");
        }
        let helper = store.get_skill("skills/p-helper.md").unwrap().unwrap();
        for needle in ["search_context", "get_note", "list_shelves", "127.0.0.1:8787"] {
            assert!(helper.body.contains(needle), "p-helper missing {needle}");
        }
    }

    #[test]
    fn default_seed_is_idempotent_and_keeps_user_edits() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        assert_eq!(store.seed_default_skills().unwrap().len(), 3);
        assert!(dir.path().join("_meta/default-skills.json").is_file());

        let helper = store.get_skill("skills/p-helper.md").unwrap().unwrap();
        store
            .upsert_skill(SkillInput {
                id: Some(helper.id.clone()),
                title: "p-helper".into(),
                body: "my custom helper".into(),
                tags: None,
            })
            .unwrap();
        assert!(store.seed_default_skills().unwrap().is_empty());
        store.ensure_skills_dir().unwrap();
        let after = store.get_skill(&helper.id).unwrap().unwrap();
        assert_eq!(after.body.trim(), "my custom helper");
        assert_eq!(store.list_skills().unwrap().len(), 3);
    }

    #[test]
    fn deleted_default_is_not_reseeded() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        store.ensure_skills_dir().unwrap();
        assert!(store.delete_skill("skills/p-writing-skill.md").unwrap());
        store.ensure_skills_dir().unwrap();
        assert!(!store.skills_dir().join("p-writing-skill.md").exists());
        assert_eq!(store.list_skills().unwrap().len(), 2);
    }

    #[test]
    fn existing_file_with_default_slug_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        fs::create_dir_all(store.skills_dir()).unwrap();
        let mine = store.skills_dir().join("p-helper.md");
        fs::write(&mine, "hand-written\n").unwrap();
        let written = store.seed_default_skills().unwrap();
        assert_eq!(written, vec!["p-writing-skill", "p-feature-skill"]);
        assert_eq!(fs::read_to_string(&mine).unwrap(), "hand-written\n");
    }

    #[test]
    fn corrupt_marker_falls_back_to_skip_if_exists() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        store.ensure_skills_dir().unwrap();
        let helper = store.skills_dir().join("p-helper.md");
        fs::write(&helper, "edited\n").unwrap();
        fs::write(dir.path().join("_meta/default-skills.json"), "{not json").unwrap();
        assert!(store.seed_default_skills().unwrap().is_empty());
        assert_eq!(fs::read_to_string(&helper).unwrap(), "edited\n");
    }

    #[test]
    fn create_list_get_update_delete_skill() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        let created = store
            .upsert_skill(SkillInput {
                id: None,
                title: "Deploy checklist".into(),
                body: "Run tests first.".into(),
                tags: Some(vec!["ops".into()]),
            })
            .unwrap();
        assert!(created.id.starts_with("skill_"));
        assert_eq!(created.path, "skills/deploy-checklist.md");

        let got = store.get_skill(&created.id).unwrap().unwrap();
        assert_eq!(got.body.trim(), "Run tests first.");

        let updated = store
            .upsert_skill(SkillInput {
                id: Some(created.id.clone()),
                title: "Deploy checklist".into(),
                body: "Run tests, then deploy.".into(),
                tags: Some(vec!["ops".into(), "ship".into()]),
            })
            .unwrap();
        assert_eq!(updated.id, created.id);
        assert!(updated.body.contains("then deploy"));

        assert!(store.delete_skill(&created.id).unwrap());
        assert!(store.get_skill(&created.id).unwrap().is_none());
    }

    #[test]
    fn slug_collision_adds_numeric_suffix() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        let a = store
            .upsert_skill(SkillInput {
                id: None,
                title: "Same Title".into(),
                body: "one".into(),
                tags: None,
            })
            .unwrap();
        let b = store
            .upsert_skill(SkillInput {
                id: None,
                title: "Same Title".into(),
                body: "two".into(),
                tags: None,
            })
            .unwrap();
        assert_eq!(a.path, "skills/same-title.md");
        assert_eq!(b.path, "skills/same-title-1.md");
    }

    #[test]
    fn parse_skips_corrupt_frontmatter_without_crash() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        store.ensure_skills_dir().unwrap();
        fs::write(store.skills_dir().join("broken.md"), "not a skill\n").unwrap();
        let listed = store.list_skills().unwrap();
        assert!(listed.iter().all(|s| s.path != "skills/broken.md"));
    }
}
