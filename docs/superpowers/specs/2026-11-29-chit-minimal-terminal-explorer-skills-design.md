# Paiku minimal terminal UI, Explorer, and pack skills

Date: 2026-11-29  
Status: approved for planning  
Scope: desktop app (`apps/desktop`) — minimal headers, Explorer shell, skills stored in `<pack>/skills`, and View menu toggles

## Goal

Make the terminal experience minimal and task-focused: remove branding-heavy chrome, add an Explorer side panel that shows reusable skills from the pack, and add View menu toggles for visibility controls.

## Decisions

| Choice | Decision |
|--------|----------|
| App header style | Minimal (no branding block/tagline) |
| Terminal header style | Minimal compact strip |
| Skills source | `<pack>/skills/` (same pack location model) |
| Explorer shell | Present now with tabs: `Skills` (live) and `Files` (placeholder) |
| Skills interaction | Clicking a skill inserts invocation text into active terminal |
| View controls | Add in native View menu: show/hide app header, terminal header, explorer panel |
| Persistence | Store view prefs with terminal prefs file (`~/.personal-os/chit-terminal.json`) |

## Non-goals

- Full file viewer implementation (Files tab remains placeholder)
- Skill execution runtime or parser beyond text insertion
- Cloud sync for skills
- Advanced skill authoring UX (markdown preview, versioning)
- Pack/MCP protocol changes

## Architecture

```text
App shell
├─ Minimal top header (compact nav only)
├─ Terminal area
│  ├─ Minimal terminal header (tabs + cwd + actions)
│  └─ PTY panes
└─ Explorer panel (right)
   ├─ Skills tab (pack-backed)
   └─ Files tab (placeholder)

Pack root
└─ skills/
   ├─ writing-skills-guideline.md (seed)
   └─ <slug>.md
```

Skills live in the pack so they travel with the user’s context folder and can be reused across sessions and agents.

## Skills data model

Each skill is a Markdown file in `<pack>/skills/`:

- Filename: slug (`<slug>.md`)
- Frontmatter fields:
  - `title`
  - `tags` (`string[]`)
  - `created`
  - `updated`
- Body: skill instructions/guidance text

Seed file in `<pack>/skills/writing-skills-guideline.md` contains baseline guidance adapted from the superpowers writing-skills idea.

## UI and interaction

### Minimal headers

1. Remove brand/title/tagline block from top app header.
2. Keep compact route nav (Home, Connect MCP, Terminal).
3. Keep terminal tab strip/actions compact with reduced vertical spacing.

### Explorer panel

1. Right-side panel on Terminal route.
2. Tabs:
   - `Skills`: searchable list + create/edit/delete + insert action.
   - `Files`: placeholder view with “Coming soon: file viewer for skills/code/docs”.
3. Fixed width in v1 (resizable later).

### Skills insertion

Clicking a skill inserts invocation text into active terminal session input stream (same path as typed input).  
Default inserted text shape in v1:

```text
/skill <slug>
```

If no active terminal tab exists, show inline status error and do not insert.

## Native View menu

Add toggleable view items:

- `Show App Header`
- `Show Terminal Header`
- `Show Explorer Panel`

Menu state reflects current prefs and updates live.

## Rust/Tauri API additions

### Skills commands

- `list_skills() -> Skill[]`
- `get_skill(id_or_path: String) -> Option<Skill>`
- `upsert_skill(input: SkillInput) -> Skill`
- `delete_skill(id_or_path: String) -> { ok: bool }`

### Terminal insertion

- `terminal_insert_text(id: String, text: String) -> Result<(), String>`

### View prefs

Extend terminal prefs with:

```json
{
  "view": {
    "showAppHeader": true,
    "showTerminalHeader": true,
    "showExplorerPanel": true
  }
}
```

Emit `terminal://view-prefs` after menu-driven changes so frontend stays in sync.

## Error handling

- Missing `<pack>/skills/`: create automatically on startup or first skill operation.
- Invalid/corrupt skill markdown/frontmatter: skip file, continue listing others, surface non-blocking warning.
- Slug collision on create: append numeric suffix.
- Insert with missing/closed session: return clean error and show UI status.

## Testing

- **Rust**
  - Skills folder bootstrap and seed file creation
  - CRUD for skills, parse/serialize round-trip
  - Slug collision suffixing
  - `terminal_insert_text` write path and unknown-id behavior
  - View menu toggle updates prefs and emits event
- **Frontend**
  - Minimal header render states and toggle behavior
  - Explorer tab switching (`Skills` / `Files`)
  - Skills insert action invokes terminal insert API
  - View menu event sync updates visibility
- **Manual**
  - Toggle View menu options live
  - Create/edit/delete skill in Skills tab
  - Insert skill into active terminal
  - Switch pack path and verify `<pack>/skills` follows pack

## Docs

- Update `apps/desktop/README.md` and `CHANGELOG.md` during implementation.
- Ask before changing `AGENTS.md` / `docs/agent-kb/` per doc hygiene.
