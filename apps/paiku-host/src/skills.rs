//! Pack-backed skills at `<pack>/skills/<slug>.md`.

use crate::pack::note::slugify_title;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const SKILLS_DIR: &str = "skills";
const SEED_SLUG: &str = "writing-skills-guideline";
const SEED_BODY: &str = "Write skills as short, actionable Markdown instructions an agent can follow.\n\
\n\
- One skill, one job\n\
- Prefer concrete steps over vague advice\n\
- Include examples when they clarify the intent\n";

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

    /// Ensure `<pack>/skills` exists and seed the guideline skill once.
    pub fn ensure_skills_dir(&self) -> Result<PathBuf, String> {
        let dir = self.skills_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
        let seed = dir.join(format!("{SEED_SLUG}.md"));
        if !seed.exists() {
            let now = Utc::now().to_rfc3339();
            let skill = Skill {
                id: new_skill_id(),
                title: "Writing skills guideline".into(),
                tags: vec!["writing".into()],
                created: now.clone(),
                updated: now,
                body: SEED_BODY.into(),
                path: format!("{SKILLS_DIR}/{SEED_SLUG}.md"),
            };
            fs::write(&seed, serialize_skill(&skill))
                .map_err(|e| format!("write seed skill: {e}"))?;
        }
        Ok(dir)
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

    #[test]
    fn bootstrap_creates_skills_folder_and_seed_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        let skills_dir = store.ensure_skills_dir().unwrap();
        assert!(skills_dir.is_dir());
        let seed = skills_dir.join(format!("{SEED_SLUG}.md"));
        assert!(seed.is_file());
        let listed = store.list_skills().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].title, "Writing skills guideline");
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
