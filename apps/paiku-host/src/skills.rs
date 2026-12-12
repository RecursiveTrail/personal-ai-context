//! Pack-backed skills at `<pack>/skills/<slug>/SKILL.md` (plus legacy flat `<pack>/skills/<slug>.md`).

use crate::pack::note::slugify_title;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const SKILLS_DIR: &str = "skills";
const SKILL_FILE: &str = "SKILL.md";
const SKILL_FILE_LOWER: &str = "skill.md";
const META_DIR: &str = "_meta";
/// Records which default skills were already offered to this pack, so user
/// edits and deletions are never undone by a later seed pass.
const DEFAULTS_MARKER: &str = "default-skills.json";

/// First-party skill shipped with Paiku and seeded into `<pack>/skills/<slug>/SKILL.md`.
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
        body: include_str!("../resources/default-skills/p-writing-skill/SKILL.md"),
    },
    DefaultSkill {
        slug: "p-helper",
        version: 1,
        description: "Save/retrieve pack context; research for p-ceo/p-pm; write post-feature maintenance notes.",
        tags: &["paiku", "mcp"],
        body: include_str!("../resources/default-skills/p-helper/SKILL.md"),
    },
    DefaultSkill {
        slug: "p-feature-skill",
        version: 1,
        description: "Use when starting a feature: scaffold a feature skill with kb/ and run p-ceo / p-pm / p-dev / p-qa.",
        tags: &["paiku", "workflow"],
        body: include_str!("../resources/default-skills/p-feature-skill/SKILL.md"),
    },
    DefaultSkill {
        slug: "p-ceo",
        version: 1,
        description: "CEO / Product Owner: take a requirement, run p-grill until it is solid, split it into features, and assign each feature to a PM team of p-dev and p-qa. Read AGENTS.md/CLAUDE.md first.",
        tags: &["paiku", "team", "ceo"],
        body: include_str!("../resources/default-skills/p-ceo/SKILL.md"),
    },
    DefaultSkill {
        slug: "p-grill",
        version: 1,
        description: "Clarify vague work with pointed questions until goals, non-goals, and done-when are unambiguous.",
        tags: &["paiku", "team", "clarify"],
        body: include_str!("../resources/default-skills/p-grill/SKILL.md"),
    },
    DefaultSkill {
        slug: "p-pm",
        version: 1,
        description: "Feature manager: drive slice to usable PASS; spawn Dev→QA task teams. Project-agnostic; read AGENTS.md/CLAUDE.md first.",
        tags: &["paiku", "team", "pm"],
        body: include_str!("../resources/default-skills/p-pm/SKILL.md"),
    },
    DefaultSkill {
        slug: "p-dev",
        version: 1,
        description: "Developer: implement against requirements; hand off to p-qa. Project-agnostic; follow repo coding practices.",
        tags: &["paiku", "team", "dev"],
        body: include_str!("../resources/default-skills/p-dev/SKILL.md"),
    },
    DefaultSkill {
        slug: "p-qa",
        version: 1,
        description: "QA: evidence-backed PASS/FAIL vs acceptance; block false done. Project-agnostic; use repo test commands.",
        tags: &["paiku", "team", "qa"],
        body: include_str!("../resources/default-skills/p-qa/SKILL.md"),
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

    /// Copy each [`DEFAULT_SKILLS`] template into `<pack>/skills/<slug>/SKILL.md` the first
    /// time it is offered. Existing folder or flat skills with the same slug are never
    /// overwritten, and a default the user deleted is not re-created. Returns newly written slugs.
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
            let folder_dir = dir.join(default.slug);
            let flat_file = dir.join(format!("{}.md", default.slug));
            if fs::symlink_metadata(&folder_dir).is_err()
                && fs::symlink_metadata(&flat_file).is_err()
            {
                fs::create_dir_all(&folder_dir)
                    .map_err(|e| format!("create {}: {e}", folder_dir.display()))?;
                let dest = folder_dir.join(SKILL_FILE);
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
            let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if file_name.starts_with('.') || file_name.starts_with("._") {
                continue;
            }
            if path.is_dir() {
                let Some((skill_md, rel_file)) = find_folder_skill_file(&path) else {
                    continue;
                };
                let rel = format!("{SKILLS_DIR}/{file_name}/{rel_file}");
                match read_folder_skill_file(&skill_md, file_name, &rel) {
                    Ok(skill) => skills.push(skill),
                    Err(_) => continue,
                }
                continue;
            }
            if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let rel = format!("{SKILLS_DIR}/{file_name}");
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
        // Direct path under skills/ (reject traversal).
        if let Some(rest) = id_or_path.strip_prefix(&format!("{SKILLS_DIR}/")) {
            if rest.contains("..") || rest.contains('\\') {
                return Ok(None);
            }
            let path = self.skills_dir().join(rest);
            if path.is_dir() {
                if let Some((skill_md, rel_file)) = find_folder_skill_file(&path) {
                    let slug = rest.trim_end_matches('/');
                    let rel = format!("{SKILLS_DIR}/{slug}/{rel_file}");
                    return Ok(Some(read_folder_skill_file(&skill_md, slug, &rel)?));
                }
            }
            if path.is_file() {
                let rel = format!("{SKILLS_DIR}/{rest}");
                if let Some(slug) = skill_folder_slug(&rel) {
                    return Ok(Some(read_folder_skill_file(&path, slug, &rel)?));
                }
                return Ok(Some(read_skill_file(&path, &rel)?));
            }
        }
        Ok(None)
    }

    pub fn upsert_skill(&self, input: SkillInput) -> Result<Skill, String> {
        let _dir = self.ensure_skills_dir()?;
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
            // Preserve existing flat skills as flat; folder skills stay folders (FR1).
            let is_folder = is_folder_skill_path(&existing.path);
            let new_path_rel = if is_folder {
                self.unique_folder_path(title, Some(id))?
            } else {
                self.unique_flat_path(title, Some(id))?
            };
            let skill = Skill {
                id: existing.id.clone(),
                title: title.into(),
                tags,
                created: existing.created.clone(),
                updated: now,
                body: input.body,
                path: new_path_rel.clone(),
            };
            let dest = self.pack_root.join(&new_path_rel);
            if is_folder {
                if existing.path != new_path_rel {
                    let old_dir = self.pack_root.join(&existing.path).parent().map(Path::to_path_buf);
                    let new_dir = dest.parent().map(Path::to_path_buf);
                    if let (Some(old_d), Some(new_d)) = (old_dir, new_dir) {
                        if old_d != new_d && old_d.is_dir() && !new_d.exists() {
                            fs::rename(&old_d, &new_d)
                                .map_err(|e| format!("rename {}: {e}", old_d.display()))?;
                        }
                    }
                }
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("create {}: {e}", parent.display()))?;
                }
            }
            fs::write(&dest, serialize_skill(&skill))
                .map_err(|e| format!("write {}: {e}", dest.display()))?;
            if !is_folder && existing.path != new_path_rel {
                let old = self.pack_root.join(&existing.path);
                if old != dest && old.exists() {
                    let _ = fs::remove_file(old);
                }
            }
            return Ok(skill);
        }

        let path_rel = self.unique_folder_path(title, None)?;
        let skill = Skill {
            id: new_skill_id(),
            title: title.into(),
            tags,
            created: now.clone(),
            updated: now,
            body: input.body,
            path: path_rel.clone(),
        };
        let dest = self.pack_root.join(&path_rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
        }
        fs::write(&dest, serialize_skill(&skill))
            .map_err(|e| format!("write {}: {e}", dest.display()))?;
        Ok(skill)
    }

    pub fn delete_skill(&self, id_or_path: &str) -> Result<bool, String> {
        let Some(skill) = self.get_skill(id_or_path)? else {
            return Ok(false);
        };
        let path = self.pack_root.join(&skill.path);
        if is_folder_skill_path(&skill.path) {
            if let Some(parent) = path.parent() {
                if parent.parent() == Some(self.skills_dir().as_path()) && parent.exists() {
                    fs::remove_dir_all(parent)
                        .map_err(|e| format!("delete {}: {e}", parent.display()))?;
                    return Ok(true);
                }
            }
        }
        fs::remove_file(&path).map_err(|e| format!("delete {}: {e}", path.display()))?;
        Ok(true)
    }

    fn unique_folder_path(&self, title: &str, own_id: Option<&str>) -> Result<String, String> {
        let slug = skill_slug_from_title(title);
        let dir = self.skills_dir();
        let mut counter = 0u32;
        loop {
            let folder = if counter == 0 {
                slug.clone()
            } else {
                format!("{slug}-{counter}")
            };
            let candidate_dir = dir.join(&folder);
            let candidate_flat = dir.join(format!("{folder}.md"));
            let rel = format!("{SKILLS_DIR}/{folder}/{SKILL_FILE}");
            if !candidate_dir.exists() && !candidate_flat.exists() {
                return Ok(rel);
            }
            if let Some(id) = own_id {
                if let Some((skill_md, _)) = find_folder_skill_file(&candidate_dir) {
                    if let Ok(existing) = read_folder_skill_file(&skill_md, &folder, &rel) {
                        if existing.id == id {
                            return Ok(rel);
                        }
                    }
                }
            }
            counter += 1;
            if counter > 10_000 {
                return Err("could not allocate unique skill folder".into());
            }
        }
    }

    fn unique_flat_path(&self, title: &str, own_id: Option<&str>) -> Result<String, String> {
        let slug = skill_slug_from_title(title);
        let dir = self.skills_dir();
        let mut counter = 0u32;
        loop {
            let stem = if counter == 0 {
                slug.clone()
            } else {
                format!("{slug}-{counter}")
            };
            let name = format!("{stem}.md");
            let candidate = dir.join(&name);
            let candidate_dir = dir.join(&stem);
            let rel = format!("{SKILLS_DIR}/{name}");
            if !candidate.exists() && !candidate_dir.exists() {
                return Ok(rel);
            }
            if let Some(id) = own_id {
                if candidate.is_file() {
                    if let Ok(existing) = read_skill_file(&candidate, &rel) {
                        if existing.id == id {
                            return Ok(rel);
                        }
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

pub fn is_folder_skill_path(rel: &str) -> bool {
    skill_folder_slug(rel).is_some()
}

pub fn skill_folder_slug(rel: &str) -> Option<&str> {
    let mut parts = rel.split('/');
    let first = parts.next()?;
    let slug = parts.next()?;
    let file = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if first == SKILLS_DIR && !slug.is_empty() && (file == SKILL_FILE || file == SKILL_FILE_LOWER) {
        Some(slug)
    } else {
        None
    }
}

pub fn skill_slug(rel: &str) -> String {
    if let Some(slug) = skill_folder_slug(rel) {
        return slug.to_string();
    }
    let name = Path::new(rel)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(rel);
    name.strip_suffix(".md").unwrap_or(name).to_string()
}

fn find_folder_skill_file(dir: &Path) -> Option<(PathBuf, &'static str)> {
    // Check exact filename in directory listing on case-insensitive APFS so we prefer SKILL.md.
    if let Ok(entries) = fs::read_dir(dir) {
        let mut lower_match = None;
        for entry in entries.flatten() {
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if s == SKILL_FILE && entry.path().is_file() {
                return Some((entry.path(), SKILL_FILE));
            }
            if s == SKILL_FILE_LOWER && entry.path().is_file() {
                lower_match = Some((entry.path(), SKILL_FILE_LOWER));
            }
        }
        if lower_match.is_some() {
            return lower_match;
        }
    }
    let canonical = dir.join(SKILL_FILE);
    if canonical.is_file() {
        return Some((canonical, SKILL_FILE));
    }
    None
}

fn skill_slug_from_title(title: &str) -> String {
    let s = slugify_title(title);
    if s == "note" {
        "skill".to_owned()
    } else {
        s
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
        path: format!("{SKILLS_DIR}/{}/{SKILL_FILE}", default.slug),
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

/// Read `<pack>/skills/<slug>/SKILL.md`. Accepts full Paiku frontmatter as well as
/// agent-style (`name`/`description`) or plain Markdown `SKILL.md` files, deriving a
/// stable id from `slug` when `id` is absent.
fn read_folder_skill_file(path: &Path, slug: &str, rel: &str) -> Result<Skill, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    if let Ok(skill) = parse_skill(&raw, rel) {
        return Ok(skill);
    }
    let mtime = fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|t| DateTime::<Utc>::from(t).to_rfc3339())
        .unwrap_or_else(|| "1970-01-01T00:00:00Z".to_string());

    let (frontmatter, body) = if let Some(after) = raw
        .strip_prefix("---\n")
        .or_else(|| raw.strip_prefix("---\r\n"))
    {
        if let Some((fm, rest)) = after.split_once("\n---") {
            let body = rest
                .strip_prefix("\r\n")
                .or_else(|| rest.strip_prefix('\n'))
                .or_else(|| rest.strip_prefix('\r'))
                .unwrap_or(rest);
            let body = body.strip_prefix('\n').unwrap_or(body).to_owned();
            (Some(fm), body)
        } else {
            (None, raw.clone())
        }
    } else {
        (None, raw.clone())
    };

    let mut id = None;
    let mut title = None;
    let mut name = None;
    let mut tags = Vec::new();
    let mut created = None;
    let mut updated = None;
    if let Some(fm) = frontmatter {
        let mut reading_tags = false;
        for line in fm.lines() {
            if reading_tags {
                if let Some(value) = line.trim_start().strip_prefix("- ") {
                    if let Ok(t) = parse_scalar(value) {
                        tags.push(t);
                    }
                    continue;
                }
                reading_tags = false;
            }
            let Some((key, raw_value)) = line.split_once(':') else {
                continue;
            };
            let value = raw_value.trim();
            match key.trim() {
                "id" => id = parse_scalar(value).ok().filter(|s| !s.is_empty()),
                "title" => title = parse_scalar(value).ok().filter(|s| !s.is_empty()),
                "name" => name = parse_scalar(value).ok().filter(|s| !s.is_empty()),
                "tags" if value.is_empty() => reading_tags = true,
                "tags" if value == "[]" => tags.clear(),
                "created" => created = parse_scalar(value).ok().filter(|s| !s.is_empty()),
                "updated" => updated = parse_scalar(value).ok().filter(|s| !s.is_empty()),
                _ => {}
            }
        }
    }

    Ok(Skill {
        id: id.unwrap_or_else(|| format!("skill_{slug}")),
        title: title.or(name).unwrap_or_else(|| slug.to_string()),
        tags,
        created: created.unwrap_or_else(|| mtime.clone()),
        updated: updated.unwrap_or(mtime),
        body,
        path: rel.to_owned(),
    })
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

    // Sorted title order (list_skills sorts by title).
    const DEFAULT_SLUGS: [&str; 8] = [
        "p-ceo",
        "p-dev",
        "p-feature-skill",
        "p-grill",
        "p-helper",
        "p-pm",
        "p-qa",
        "p-writing-skill",
    ];

    #[test]
    fn bootstrap_seeds_default_p_skills_as_folders() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        let skills_dir = store.ensure_skills_dir().unwrap();
        assert!(skills_dir.is_dir());
        for slug in DEFAULT_SLUGS {
            assert!(
                skills_dir.join(slug).join("SKILL.md").is_file(),
                "{slug}/SKILL.md"
            );
            assert!(
                !skills_dir.join(format!("{slug}.md")).exists(),
                "legacy flat {slug}.md must not be created on fresh seed"
            );
        }
        let listed = store.list_skills().unwrap();
        let titles: Vec<_> = listed.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, DEFAULT_SLUGS);
        for skill in &listed {
            assert!(skill.id.starts_with("skill_"));
            assert_eq!(skill.path, format!("skills/{}/SKILL.md", skill.title));
            assert!(skill.body.starts_with(&format!("# {}", skill.title)), "{}", skill.body);
            assert!(skill.tags.contains(&"paiku".to_string()));
        }
        let raw = fs::read_to_string(skills_dir.join("p-helper/SKILL.md")).unwrap();
        assert!(raw.starts_with("---\nname: p-helper\ndescription: \"Save/retrieve "), "{raw}");
        let feature = store.get_skill("skills/p-feature-skill/SKILL.md").unwrap().unwrap();
        for needle in ["kb/", "research.md", "decisions.md", "status.md", "p-pm", "p-dev", "p-qa", "p-ceo", "p-grill", "p-helper", "Antigravity"] {
            assert!(feature.body.contains(needle), "p-feature-skill missing {needle}");
        }
        let ceo = store.get_skill("skills/p-ceo/SKILL.md").unwrap().unwrap();
        for needle in ["AGENTS.md", "CLAUDE.md", "spawn", "p-pm", "p-grill", "p-helper"] {
            assert!(ceo.body.contains(needle), "p-ceo missing {needle}");
        }
        let grill = store.get_skill("skills/p-grill/SKILL.md").unwrap().unwrap();
        for needle in ["clarify", "p-ceo", "p-pm", "done when"] {
            assert!(grill.body.contains(needle), "p-grill missing {needle}");
        }
        let helper = store.get_skill("skills/p-helper/SKILL.md").unwrap().unwrap();
        for needle in ["search_context", "get_note", "list_shelves", "127.0.0.1:8787", "maintenance", "p-ceo"] {
            assert!(helper.body.contains(needle), "p-helper missing {needle}");
        }
        let pm = store.get_skill("skills/p-pm/SKILL.md").unwrap().unwrap();
        for needle in ["p-grill", "p-helper", "maintenance notes"] {
            assert!(pm.body.contains(needle), "p-pm missing {needle}");
        }
    }

    #[test]
    fn default_seed_is_idempotent_and_keeps_user_edits() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        assert_eq!(store.seed_default_skills().unwrap().len(), 8);
        assert!(dir.path().join("_meta/default-skills.json").is_file());

        let helper = store.get_skill("skills/p-helper/SKILL.md").unwrap().unwrap();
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
        assert_eq!(after.path, "skills/p-helper/SKILL.md");
        assert_eq!(store.list_skills().unwrap().len(), 8);
    }

    #[test]
    fn deleted_default_is_not_reseeded() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        store.ensure_skills_dir().unwrap();
        assert!(store.delete_skill("skills/p-writing-skill/SKILL.md").unwrap());
        store.ensure_skills_dir().unwrap();
        assert!(!store.skills_dir().join("p-writing-skill").exists());
        assert_eq!(store.list_skills().unwrap().len(), 7);
    }

    #[test]
    fn existing_flat_or_folder_with_default_slug_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        fs::create_dir_all(store.skills_dir()).unwrap();
        // Legacy flat file with default slug
        let mine_flat = store.skills_dir().join("p-helper.md");
        fs::write(&mine_flat, "hand-written\n").unwrap();
        // Existing folder with default slug
        let mine_dir = store.skills_dir().join("p-writing-skill");
        fs::create_dir_all(&mine_dir).unwrap();
        fs::write(mine_dir.join("SKILL.md"), "# mine\n").unwrap();

        let written = store.seed_default_skills().unwrap();
        assert_eq!(
            written,
            vec!["p-feature-skill", "p-ceo", "p-grill", "p-pm", "p-dev", "p-qa"]
        );
        assert_eq!(fs::read_to_string(&mine_flat).unwrap(), "hand-written\n");
        assert!(!store.skills_dir().join("p-helper").exists());
        assert_eq!(fs::read_to_string(mine_dir.join("SKILL.md")).unwrap(), "# mine\n");
    }

    #[test]
    fn corrupt_marker_falls_back_to_skip_if_exists() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        store.ensure_skills_dir().unwrap();
        let helper = store.skills_dir().join("p-helper/SKILL.md");
        fs::write(&helper, "edited\n").unwrap();
        fs::write(dir.path().join("_meta/default-skills.json"), "{not json").unwrap();
        assert!(store.seed_default_skills().unwrap().is_empty());
        assert_eq!(fs::read_to_string(&helper).unwrap(), "edited\n");
    }

    #[test]
    fn lists_mixed_folder_and_legacy_flat_skills_and_hand_authored_skill_md() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillsStore::new(dir.path().to_path_buf());
        fs::create_dir_all(store.skills_dir().join("foo/kb")).unwrap();
        fs::write(
            store.skills_dir().join("foo/SKILL.md"),
            "---\nname: foo\ndescription: Foo skill\n---\n\n# foo\nUse kb/note.md.\n",
        )
        .unwrap();
        fs::write(store.skills_dir().join("foo/kb/note.md"), "# Note\n").unwrap();

        let legacy = Skill {
            id: "skill_legacy01".into(),
            title: "old-legacy".into(),
            tags: vec!["legacy".into()],
            created: "2026-01-01T00:00:00Z".into(),
            updated: "2026-01-01T00:00:00Z".into(),
            body: "# Old\nStill works.\n".into(),
            path: "skills/old-legacy.md".into(),
        };
        fs::write(store.skills_dir().join("old-legacy.md"), serialize_skill(&legacy)).unwrap();

        // Plain directory without SKILL.md is not a skill.
        fs::create_dir_all(store.skills_dir().join("not-a-skill")).unwrap();
        fs::write(store.skills_dir().join("not-a-skill/readme.md"), "hi\n").unwrap();

        let listed = store.list_skills().unwrap();
        let paths: Vec<_> = listed.iter().map(|s| s.path.as_str()).collect();
        assert!(paths.contains(&"skills/foo/SKILL.md"), "{paths:?}");
        assert!(paths.contains(&"skills/old-legacy.md"), "{paths:?}");
        assert!(paths.contains(&"skills/p-helper/SKILL.md"), "{paths:?}");
        assert!(!paths.iter().any(|p| p.contains("not-a-skill")), "{paths:?}");

        let foo = store.get_skill("skills/foo/SKILL.md").unwrap().unwrap();
        assert_eq!(foo.id, "skill_foo");
        assert_eq!(foo.title, "foo");
        // Stable id across repeated reads
        let foo_again = store.get_skill("skill_foo").unwrap().unwrap();
        assert_eq!(foo_again.path, "skills/foo/SKILL.md");

        // Updating legacy flat skill keeps it flat (no silent convert).
        let updated_legacy = store
            .upsert_skill(SkillInput {
                id: Some("skill_legacy01".into()),
                title: "old-legacy".into(),
                body: "Updated legacy body.".into(),
                tags: Some(vec!["legacy".into()]),
            })
            .unwrap();
        assert_eq!(updated_legacy.path, "skills/old-legacy.md");
        assert!(!store.skills_dir().join("old-legacy").exists());
    }

    #[test]
    fn create_list_get_update_delete_folder_skill_preserves_siblings() {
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
        assert_eq!(created.path, "skills/deploy-checklist/SKILL.md");
        assert!(dir.path().join("skills/deploy-checklist/SKILL.md").is_file());

        // Add co-located kb/ doc
        fs::create_dir_all(dir.path().join("skills/deploy-checklist/kb")).unwrap();
        fs::write(dir.path().join("skills/deploy-checklist/kb/runbook.md"), "runbook\n").unwrap();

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
        assert_eq!(updated.path, "skills/deploy-checklist/SKILL.md");
        assert!(updated.body.contains("then deploy"));
        assert!(dir.path().join("skills/deploy-checklist/kb/runbook.md").is_file());

        assert!(store.delete_skill(&created.id).unwrap());
        assert!(store.get_skill(&created.id).unwrap().is_none());
        assert!(!dir.path().join("skills/deploy-checklist").exists());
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
        assert_eq!(a.path, "skills/same-title/SKILL.md");
        assert_eq!(b.path, "skills/same-title-1/SKILL.md");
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
