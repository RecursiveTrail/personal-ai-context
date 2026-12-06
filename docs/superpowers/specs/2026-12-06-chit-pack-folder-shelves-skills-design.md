# Chit pack folder, shelves UX, and skill linking

Date: 2026-12-06  
Scope: `apps/desktop` (Chit)

## Goals

1. First launch requires choosing a pack folder; that folder is the pack root.
2. Do not pre-create empty default shelf directories.
3. List only shelves that contain notes; never list `skills` or `_meta`.
4. Desk empty state explains shelves and offers Create note / New shelf.
5. View → Open Pack Folder; File → Change Pack Folder…; rename terminal folder menu item.
6. Per-skill Link to… / Unlink via symlink into a user-chosen directory.

## Pack path

- Persist `pack_path` (and optional `skill_links`) in `~/.personal-os/chit.json`.
- Resolve order: saved path → if missing, migrate existing `~/.personal-os/personal-os` when that directory exists → else blocking native folder picker. Cancel with no path exits the app.
- `ensure_pack_layout` only creates the pack root directory.
- Suggested shelf names remain UI-only chips (`preferences`, `routines`, `ai-collaboration`, `goals`, `work`, `personal`).

## Shelves

- `Store::scan` inserts a shelf only when at least one note parses in that directory.
- Skip reserved top-level dirs: `_meta`, `skills`.
- Reject `skills` as a note shelf name on write.
- New shelf: UI starts a new note with the shelf field set; directory created on first save.

## Skill linking

- `link_skill(skill_id, target_dir)` creates `<target_dir>/<filename>.md` → absolute pack skill path.
- Refuse overwrite of regular files; replace existing symlink after check.
- `unlink_skill` removes a symlink only when it points at our skill file.
- Record links in `chit.json` for UI; re-validate on list.

## Menus

| Item | Action |
|------|--------|
| View → Open Pack Folder | Reveal/open pack root in OS file manager |
| File → Open Terminal Folder… | Existing terminal workspace picker |
| File → Change Pack Folder… | Pick folder, `set_pack_path`, persist |

## Out of scope

- Auto-detect agent skill directories
- Moving files when changing pack folder
- React first-run wizard
