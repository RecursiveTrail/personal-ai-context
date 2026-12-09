# Pack format

The pack is the portable contract between capture, storage or sync mechanisms, and agent-facing readers. Version 1 is a directory named `personal-os` containing shelf directories, Markdown notes, and metadata.

## Layout

Canonical Paiku pack layout puts shelf notes under `shelves/` and agent skills under `skills/`:

```text
Paiku/
├── shelves/
│   ├── preferences/
│   │   └── prefer-short-answers.md
│   ├── routines/
│   │   └── morning-routine.md
│   └── ...
├── skills/
│   └── p-helper/
│       └── SKILL.md
└── _meta/
    ├── manifest.json
    └── default-skills.json
```

Legacy top-level shelf directories (for example `personal-os/preferences/prefer-short-answers.md`) remain readable as a backward-compatible version 1 layout:

```text
personal-os/
├── preferences/
│   └── prefer-short-answers.md
├── routines/
│   └── morning-routine.md
├── ai-collaboration/
│   └── confirm-before-push.md
├── goals/
│   └── ship-v1.md
├── work/
│   └── current-project-context.md
├── personal/
│   └── weekend-priorities.md
└── _meta/
    └── manifest.json
```

- **Paiku host / HTTP / `personal-os-mcp`:** Dual-reads the union of `shelves/<shelf>/*.md` and legacy top-level `<shelf>/*.md` (ignoring `_meta`, `skills`, `shelves`, and dot-prefixed directories). If the same note `id` appears in both places, the `shelves/` entry wins. New notes written by the host or API land under `shelves/<shelf>/`.
- **Node loader (`@personal-os/pack-core` / Capture export-import):** Scans immediate, non-hidden top-level directories other than `_meta` (follow-up: update Capture zip export/import when moving browser-exported packs to `shelves/` by default). Note paths use forward slashes and are relative to the pack root.

## Note contract

Every note is UTF-8 Markdown with YAML frontmatter followed by a prose body.

| Field | Type | Version 1 rule |
| --- | --- | --- |
| `id` | string | Required, non-empty, and stable for the note's lifetime. Capture generates `note_` plus 12 UUID-derived hex characters. IDs should be unique in a pack. |
| `title` | string | Required and non-empty. A short human- and agent-readable label. |
| `shelf` | string | Required and non-empty. Must match the note's parent directory for a valid pack. The current loader trusts this field and does not reject a mismatch. |
| `tags` | string array | Optional when hand-authoring; missing becomes `[]`, and a scalar is normalized to a one-item array. Serialization always writes an array. |
| `created` | string | Required, non-empty ISO 8601 timestamp. |
| `updated` | string | Required, non-empty ISO 8601 timestamp; change it whenever note content or metadata changes. |

The in-memory `Note` also has `body` and `path`. They are derived from the Markdown content and filesystem location, not additional frontmatter fields.

### Complete example

```markdown
---
id: note_pref_short
title: "Prefer short answers"
shelf: preferences
tags:
  - "style"
created: 2026-09-04T10:00:00.000Z
updated: 2026-09-04T10:00:00.000Z
---

I prefer concise bullet answers over long essays.
```

Prefer atomic notes: put one durable preference, routine, goal, or collaboration rule in each file. Atomic notes produce focused search excerpts, can be updated without rewriting unrelated context, and give agents a precise unit to quote.

## Manifest contract

`_meta/manifest.json` has this version 1 shape:

```json
{
  "version": 1,
  "notes": [
    {
      "id": "note_pref_short",
      "path": "preferences/prefer-short-answers.md",
      "shelf": "preferences",
      "title": "Prefer short answers",
      "updated": "2026-09-04T10:00:00.000Z"
    }
  ]
}
```

`notes` is an array with one entry per note. Each entry repeats the note's `id`, pack-relative `path`, `shelf`, `title`, and `updated` value. Capture rebuilds this file during every export. The shipped Node loader scans directories and currently neither reads nor validates the manifest, but other consumers may rely on it as an inventory.

## Optional shelves file

`_meta/shelves.json` is optional shelf metadata written by capture's plugin export. It has this shape:

```json
{
  "version": 1,
  "shelves": [
    {
      "slug": "preferences",
      "name": "Preferences",
      "description": "How I like to work",
      "color": "#a1b2c3",
      "order": 0,
      "isDefault": true
    }
  ]
}
```

Each shelf has a `slug`, `name`, `description`, a `color` written as `#` plus six hex digits, an `order`, and `isDefault`. The Node loader does not read this file. Missing or invalid files are ignored by the server. Capture uses it on import to restore shelf names, descriptions, and colors. The pack `version` stays 1.

## Adding a custom shelf

1. Choose a lowercase, filesystem-safe name such as `reading-notes`; do not use `_meta`, `skills`, `shelves`, a dot-prefixed name, or a slash.
2. Create `<pack>/shelves/reading-notes/` (legacy top-level `<pack>/reading-notes/` also remains readable).
3. Place `.md` notes directly inside it and set each note's `shelf: reading-notes`.
4. Add matching entries to `_meta/manifest.json` if hand-authoring. Capture exports regenerate the manifest.
5. Validate by starting the context server and checking `list_shelves` or `GET /shelves`.

The loader supports custom shelves without code changes. The capture desk can also create a custom shelf in the browser. That shelf's slug is the note `shelf` value. Its description and color stay in browser storage and are exported only in the optional `_meta/shelves.json`, not in the notes. Adding a new built-in shelf still follows [development.md](development.md#add-a-default-shelf).

## Versioning and compatibility

The manifest `version` identifies the pack contract, not an application release.

- Keep `version: 1` for additive custom shelves, new notes, reordered manifest entries, new tags, changed bodies, or optional metadata that version 1 readers can safely ignore.
- Keep `version: 1` for the backward-compatible `shelves/` addition: `shelves/<shelf>/<note>.md` is preferred for new writes, while legacy top-level `<shelf>/<note>.md` remains dual-read by Paiku host/MCP/HTTP without a breaking version bump.
- Keep `version: 1` for the backward-compatible `skills/` addition: folder skills (`skills/<slug>/SKILL.md`, plus optional co-located docs such as `kb/`) are preferred, while legacy flat `skills/<slug>.md` files remain readable without a breaking version bump.
- Keep stable IDs when renaming, moving, or editing a note; update `path`, `shelf`, `title`, and `updated` in the manifest as applicable.
- Bump the version only for a breaking contract change, such as removing or changing the meaning/type of a required field, changing path/layout rules, or requiring readers to interpret note bodies differently.
- Before introducing version 2, update types, parser/serializer, exporter, loader, fixtures, MCP behavior if affected, and this document. Decide explicitly whether readers reject, migrate, or support both versions.

Adding unknown JSON or frontmatter fields is structurally backward compatible with the shipped parser, which ignores them. Consumers outside this repository may be stricter, so document additions and test representative packs.
