# p-feature-skill

Use when the user starts building a feature and wants a dedicated skill that keeps research, decisions, and progress for that feature in one place across agent sessions (Cursor, Claude Code, Codex, Antigravity).

## Scaffold

1. Pick a kebab-case feature name, e.g. `checkout-retry`.
2. Create the package in `<pack>/skills/<feature>/` (or the current project's `.cursor/skills/<feature>/`, `.agent/skills/<feature>/`, `.claude/skills/<feature>/`):

```text
<feature>/
├── SKILL.md
└── kb/
    ├── research.md    # where the feature fits: code paths, constraints, prior art
    ├── decisions.md   # dated decision log written while building
    └── status.md      # user stories, progress, next step, blockers
```

3. `SKILL.md`:

```markdown
---
name: <feature>
description: Use when working on <feature>. Read kb/ first; keep it current.
---

# <feature>

Goal: <one sentence>.

1. Read `kb/status.md`, then `kb/decisions.md`, then `kb/research.md`.
2. Work the next open user story in `kb/status.md`.
3. Log every non-obvious choice in `kb/decisions.md` (date, decision, why).
4. Update `kb/status.md` before you stop.
```

4. Fill `kb/research.md` now: find where the feature fits (entry points, files, data contracts, tests) and record it with paths.

## Pipeline

1. **p-grill** if the ask is vague — clarify goals / non-goals / done-when before locking stories.
2. **p-ceo / p-pm:** write user stories with priority and "done when" acceptance in `kb/status.md` (table: ID | Priority | Story | Done when). Agree on them with the user before coding. `p-ceo` owns the brief; `p-pm` drives completion. Use **`p-helper`** for research into the pack and for **maintenance notes** after a large feature PASSes.
3. **p-dev:** implement one story at a time; tests first when a contract changes; log decisions.
4. **p-qa:** verify each story's "done when" with evidence (commands, screenshots); record PASS/FAIL in `kb/status.md`.
5. Loop dev → qa until every story is PASS, then `p-pm` signs off (+ `p-helper` maintenance notes when the feature is large).

Invoke the role skills by name (`p-ceo`, `p-grill`, `p-pm`, `p-dev`, `p-qa`, `p-helper`) in Cursor or Antigravity; if they are not installed, follow the same steps yourself.

## Rules

- One feature per package; never mix features in one `kb/`.
- `kb/decisions.md` is append-only.
- Keep `SKILL.md` short (see `p-writing-skill`); detail goes in `kb/`.
