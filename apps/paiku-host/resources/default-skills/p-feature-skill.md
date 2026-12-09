# p-feature-skill

Use when the user starts building a feature and wants a dedicated skill that keeps research, decisions, and progress for that feature in one place across agent sessions (Cursor, Claude Code, Codex, Antigravity).

## Scaffold

1. Pick a kebab-case feature name, e.g. `checkout-retry`.
2. Create the package in the current project (use the folder your agent reads skills from):
   - Cursor: `.cursor/skills/<feature>/`
   - Antigravity: `.agent/skills/<feature>/`
   - Claude Code: `.claude/skills/<feature>/`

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

1. **paiku-pm first:** write user stories with priority and "done when" acceptance in `kb/status.md` (table: ID | Priority | Story | Done when). Agree on them with the user before coding.
2. **paiku-dev:** implement one story at a time; tests first when a contract changes; log decisions.
3. **paiku-qa:** verify each story's "done when" with evidence (commands, screenshots); record PASS/FAIL in `kb/status.md`.
4. Loop dev → qa until every story is PASS, then paiku-pm signs off.

Invoke the role skills by name (`paiku-pm`, `paiku-dev`, `paiku-qa`) in Cursor or Antigravity; if they are not installed, follow the same steps yourself.

## Rules

- One feature per package; never mix features in one `kb/`.
- `kb/decisions.md` is append-only.
- Keep `SKILL.md` short (see `p-writing-skill`); detail goes in `kb/`.
