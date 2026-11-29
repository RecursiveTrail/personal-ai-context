//! Pack-backed skills: Markdown files under `<pack>/skills/` with id/title/tags/timestamps
//! frontmatter. Independent of the note `Store`; corrupt files are skipped, never fatal.

use crate::pack::note::slugify_title;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub const SKILLS_DIR: &str = "skills";
pub const SEED_FILE: &str = "writing-skills-guideline.md";
const SEED_ID: &str = "skill_writing_guideline";
const SEED_TITLE: &str = "Writing skills guideline";
const SEED_BODY: &str = "# Writing skills guideline

A skill is a short, reusable instruction an agent can load on demand.

- Give it a clear, specific title that says when to use it.
- Lead with the goal, then list concrete steps or rules.
- Keep it focused: one skill, one job. Split large skills into several.
- Prefer examples over abstract advice.
- Tag it so it is easy to find later.
";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skill {
    pub id: String,
    pub title: String,
    pub tags: Vec<String>,
    pub created: String,
    pub updated: String,
    pub body: String,
    /// Path relative to the pack root, e.g. `skills/code-review.md`.
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillInput {
    #[serde(default)]
    pub id: Option<String>,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct SkillsStore {
    pack_root: PathBuf,
}

fn now_iso() -> String {
    chrono::Utc::now()
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string()
}

fn new_skill_id() -> String {
    let hex = Uuid::new_v4().simple().to_string();
    format!("skill_{}", &hex[..12])
}

fn json_string(value: &str) -> String {
    serde_json::to_string(value).expect("serializing a string cannot fail")
}

pub fn serialize_skill(skill: &Skill) -> String {
    let mut lines = vec![
        "---".to_owned(),
        format!("id: {}", skill.id),
        format!("title: {}", json_string(&skill.title)),
    ];
    if skill.tags.is_empty() {
        lines.push("tags: []".to_owned());
    } else {
        lines.push("tags:".to_owned());
        lines.extend(skill.tags.iter().map(|tag| format!("  - {}", json_string(tag))));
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

fn parse_scalar(value: &str, field: &str) -> Result<String, String> {
    if value.starts_with('"') {
        serde_json::from_str(value).map_err(|error| format!("invalid {field}: {error}"))
    } else {
        Ok(value.to_owned())
    }
}

fn required(value: Option<String>, field: &str) -> Result<String, String> {
    value
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("missing {field}"))
}

pub fn parse_skill(markdown: &str, path: &str) -> Result<Skill, String> {
    let fail = |message: String| format!("invalid skill {path}: {message}");
    let rest = markdown
        .strip_prefix("---\n")
        .or_else(|| markdown.strip_prefix("---\r\n"))
        .ok_or_else(|| fail("missing opening frontmatter delimiter".into()))?;
    let (frontmatter, body) = rest
        .split_once("\n---")
        .ok_or_else(|| fail("missing closing frontmatter delimiter".into()))?;
    let body = body
        .strip_prefix("\r\n")
        .or_else(|| body.strip_prefix('\n'))
        .or_else(|| body.strip_prefix('\r'))
        .unwrap_or(body);
    let body = body.strip_prefix('\n').unwrap_or(body).to_owned();

    let (mut id, mut title, mut created, mut updated) = (None, None, None, None);
    let mut tags = Vec::new();
    let mut reading_tags = false;
    for line in frontmatter.lines() {
        if reading_tags {
            if let Some(value) = line.trim_start().strip_prefix("- ") {
                tags.push(parse_scalar(value.trim(), "tag").map_err(&fail)?);
                continue;
            }
            reading_tags = false;
        }
        let Some((key, raw)) = line.split_once(':') else {
            continue;
        };
        let value = raw.trim();
        match key.trim() {
            "id" => id = Some(parse_scalar(value, "id").map_err(&fail)?),
            "title" => title = Some(parse_scalar(value, "title").map_err(&fail)?),
            "tags" if value.is_empty() => reading_tags = true,
            "tags" if value == "[]" => tags.clear(),
            "created" => created = Some(parse_scalar(value, "created").map_err(&fail)?),
            "updated" => updated = Some(parse_scalar(value, "updated").map_err(&fail)?),
            _ => {}
        }
    }

    Ok(Skill {
        id: required(id, "id").map_err(&fail)?,
        title: required(title, "title").map_err(&fail)?,
        tags,
        created: required(created, "created").map_err(&fail)?,
        updated: required(updated, "updated").map_err(&fail)?,
        body,
        path: path.to_owned(),
    })
}

fn write_atomic(root: &Path, skill: &Skill) -> Result<(), String> {
    let target = root.join(&skill.path);
    let tmp = target.with_extension(format!("md.tmp-{}", Uuid::new_v4().simple()));
    std::fs::write(&tmp, serialize_skill(skill)).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &target).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

impl SkillsStore {
    pub fn new(pack_root: PathBuf) -> Self {
        Self { pack_root }
    }

    fn skills_dir(&self) -> PathBuf {
        self.pack_root.join(SKILLS_DIR)
    }

    /// Create `<pack>/skills`; seed the writing guideline only when the folder is first created.
    pub fn ensure_skills_dir(&self) -> Result<PathBuf, String> {
        let dir = self.skills_dir();
        if dir.is_dir() {
            return Ok(dir);
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let now = now_iso();
        let seed = Skill {
            id: SEED_ID.to_owned(),
            title: SEED_TITLE.to_owned(),
            tags: vec!["writing".to_owned()],
            created: now.clone(),
            updated: now,
            body: SEED_BODY.to_owned(),
            path: format!("{SKILLS_DIR}/{SEED_FILE}"),
        };
        write_atomic(&self.pack_root, &seed)?;
        Ok(dir)
    }

    /// All parseable skills sorted by path. Corrupt/unreadable files are skipped; on duplicate
    /// ids the first path (sorted) wins.
    pub fn list_skills(&self) -> Result<Vec<Skill>, String> {
        let dir = self.ensure_skills_dir()?;
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                (name.ends_with(".md") && !name.starts_with("._") && entry.path().is_file())
                    .then_some(name)
            })
            .collect();
        names.sort();

        let mut skills: Vec<Skill> = Vec::new();
        for name in names {
            let rel = format!("{SKILLS_DIR}/{name}");
            let parsed = std::fs::read_to_string(dir.join(&name))
                .map_err(|e| e.to_string())
                .and_then(|raw| parse_skill(&raw, &rel));
            match parsed {
                Ok(skill) if skills.iter().all(|s| s.id != skill.id) => skills.push(skill),
                Ok(skill) => eprintln!("{rel}: duplicate skill id {}", skill.id),
                Err(error) => eprintln!("{rel}: {error}"),
            }
        }
        Ok(skills)
    }

    pub fn get_skill(&self, id_or_path: &str) -> Result<Option<Skill>, String> {
        Ok(self
            .list_skills()?
            .into_iter()
            .find(|s| s.id == id_or_path || s.path == id_or_path))
    }

    fn unique_path(&self, title: &str, existing: &[Skill], own_id: Option<&str>) -> String {
        let slug = slugify_title(title);
        let taken = |path: &str| {
            existing
                .iter()
                .any(|s| Some(s.id.as_str()) != own_id && s.path == path)
                || self.pack_root.join(path).exists()
                    && !existing
                        .iter()
                        .any(|s| Some(s.id.as_str()) == own_id && s.path == path)
        };
        let mut candidate = format!("{SKILLS_DIR}/{slug}.md");
        let mut counter = 2;
        while taken(&candidate) {
            candidate = format!("{SKILLS_DIR}/{slug}-{counter}.md");
            counter += 1;
        }
        candidate
    }

    pub fn upsert_skill(&self, input: SkillInput) -> Result<Skill, String> {
        if input.title.trim().is_empty() {
            return Err("title must not be empty".into());
        }
        if input.id.as_ref().is_some_and(|id| id.trim().is_empty()) {
            return Err("id must not be empty".into());
        }
        let existing = self.list_skills()?;
        let old = input
            .id
            .as_deref()
            .and_then(|id| existing.iter().find(|s| s.id == id))
            .cloned();
        let now = now_iso();

        let skill = match &old {
            Some(old) => Skill {
                id: old.id.clone(),
                path: if old.title == input.title {
                    old.path.clone()
                } else {
                    self.unique_path(&input.title, &existing, Some(&old.id))
                },
                title: input.title,
                tags: input.tags.unwrap_or_else(|| old.tags.clone()),
                created: old.created.clone(),
                updated: now,
                body: input.body,
            },
            None => Skill {
                id: input.id.clone().unwrap_or_else(new_skill_id),
                path: self.unique_path(&input.title, &existing, None),
                title: input.title,
                tags: input.tags.unwrap_or_default(),
                created: now.clone(),
                updated: now,
                body: input.body,
            },
        };

        // Normalize through serialize/parse so the returned value matches a reload from disk.
        let skill = parse_skill(&serialize_skill(&skill), &skill.path)?;
        write_atomic(&self.pack_root, &skill)?;
        if let Some(old) = &old {
            if old.path != skill.path {
                let _ = std::fs::remove_file(self.pack_root.join(&old.path));
            }
        }
        Ok(skill)
    }

    pub fn delete_skill(&self, id_or_path: &str) -> Result<bool, String> {
        let Some(skill) = self.get_skill(id_or_path)? else {
            return Ok(false);
        };
        std::fs::remove_file(self.pack_root.join(&skill.path)).map_err(|e| e.to_string())?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, SkillsStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        (dir, store)
    }

    fn input(title: &str, body: &str) -> SkillInput {
        SkillInput {
            id: None,
            title: title.to_owned(),
            body: body.to_owned(),
            tags: None,
        }
    }

    #[test]
    fn bootstrap_creates_skills_folder_and_seed_file() {
        let (dir, store) = store();
        let skills_dir = store.ensure_skills_dir().unwrap();
        assert_eq!(skills_dir, dir.path().join("skills"));
        assert!(skills_dir.is_dir());
        let seed = skills_dir.join("writing-skills-guideline.md");
        assert!(seed.is_file());

        let skills = store.list_skills().unwrap();
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].title, "Writing skills guideline");
        assert_eq!(skills[0].path, "skills/writing-skills-guideline.md");
        assert!(skills[0].tags.contains(&"writing".to_owned()));

        // Idempotent; a deleted seed is not resurrected once the folder exists.
        std::fs::remove_file(&seed).unwrap();
        store.ensure_skills_dir().unwrap();
        assert!(!seed.exists());
    }

    #[test]
    fn create_list_get_update_delete_skill() {
        let (dir, store) = store();
        let created = store
            .upsert_skill(SkillInput {
                tags: Some(vec!["a".into(), "b".into()]),
                ..input("Code review", "Be kind.\n")
            })
            .unwrap();
        assert!(created.id.starts_with("skill_"));
        assert_eq!(created.path, "skills/code-review.md");
        assert_eq!(created.tags, vec!["a", "b"]);
        assert!(dir.path().join("skills/code-review.md").is_file());

        let titles: Vec<String> = store
            .list_skills()
            .unwrap()
            .into_iter()
            .map(|s| s.title)
            .collect();
        assert!(titles.contains(&"Code review".to_owned()));
        assert!(titles.contains(&"Writing skills guideline".to_owned()));

        assert_eq!(store.get_skill(&created.id).unwrap().unwrap(), created);
        assert_eq!(store.get_skill(&created.path).unwrap().unwrap(), created);
        assert!(store.get_skill("skill_missing").unwrap().is_none());
        assert!(store.get_skill("../outside.md").unwrap().is_none());

        // Update body only: same path, created preserved, tags preserved when None.
        let updated = store
            .upsert_skill(SkillInput {
                id: Some(created.id.clone()),
                ..input("Code review", "New body")
            })
            .unwrap();
        assert_eq!(updated.path, created.path);
        assert_eq!(updated.created, created.created);
        assert_eq!(updated.tags, created.tags);
        assert_eq!(updated.body.trim(), "New body");

        // Rename title: file moves.
        let renamed = store
            .upsert_skill(SkillInput {
                id: Some(created.id.clone()),
                tags: Some(vec![]),
                ..input("Peer review", "New body")
            })
            .unwrap();
        assert_eq!(renamed.path, "skills/peer-review.md");
        assert!(renamed.tags.is_empty());
        assert!(!dir.path().join("skills/code-review.md").exists());
        assert!(dir.path().join("skills/peer-review.md").is_file());

        assert!(store.delete_skill(&created.id).unwrap());
        assert!(!dir.path().join("skills/peer-review.md").exists());
        assert!(!store.delete_skill(&created.id).unwrap());
        assert!(store.get_skill(&created.id).unwrap().is_none());
    }

    #[test]
    fn rejects_empty_title() {
        let (_dir, store) = store();
        assert!(store.upsert_skill(input("   ", "x")).is_err());
    }

    #[test]
    fn slug_collision_adds_numeric_suffix() {
        let (_dir, store) = store();
        let first = store.upsert_skill(input("Same Title", "1")).unwrap();
        let second = store.upsert_skill(input("Same Title", "2")).unwrap();
        let third = store.upsert_skill(input("same title!", "3")).unwrap();
        assert_eq!(first.path, "skills/same-title.md");
        assert_eq!(second.path, "skills/same-title-2.md");
        assert_eq!(third.path, "skills/same-title-3.md");
        assert_ne!(first.id, second.id);
    }

    #[test]
    fn parse_skips_corrupt_frontmatter_without_crash() {
        let (dir, store) = store();
        let skills_dir = store.ensure_skills_dir().unwrap();
        std::fs::write(skills_dir.join("broken.md"), "no frontmatter at all").unwrap();
        std::fs::write(
            skills_dir.join("bad-title.md"),
            "---\nid: skill_x\ntitle: \"unterminated\ncreated: a\nupdated: b\n---\nbody\n",
        )
        .unwrap();
        std::fs::write(skills_dir.join("notes.txt"), "ignored").unwrap();
        let good = store.upsert_skill(input("Good", "ok")).unwrap();

        let skills = store.list_skills().unwrap();
        assert!(skills.iter().any(|s| s.id == good.id));
        assert!(skills.iter().all(|s| s.id != "skill_x"));
        assert!(dir.path().join("skills/broken.md").exists());
    }

    #[test]
    fn serialize_parse_round_trip() {
        let skill = Skill {
            id: "skill_abc".into(),
            title: "Quote \"me\": ok".into(),
            tags: vec!["x y".into(), "z".into()],
            created: "2026-11-29T00:00:00.000Z".into(),
            updated: "2026-11-29T00:00:01.000Z".into(),
            body: "line1\n\nline2\n".into(),
            path: "skills/quote-me-ok.md".into(),
        };
        let parsed = parse_skill(&serialize_skill(&skill), &skill.path).unwrap();
        assert_eq!(parsed, skill);
    }
}
