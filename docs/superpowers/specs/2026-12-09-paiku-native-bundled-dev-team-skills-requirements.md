# Bundled software-dev team skills (project-agnostic) — Requirements

**Date:** 2026-12-09  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.20** (host seed + skill bodies; update via Check for Updates)  
**Related:** Folder skills / default seed [`2026-12-09-paiku-native-folder-skills-pack-sync-requirements.md`](2026-12-09-paiku-native-folder-skills-pack-sync-requirements.md)  
**Target:** **0.4.20**

## Problem

The software-dev pipeline skills today live only in this repo’s `.cursor/skills/` as `paiku-owner` / `paiku-pm` / `paiku-dev` / `paiku-qa` and are written as Paiku-native rewrite specialists. Users who pack-sync skills do not get a reusable software team, and agents on arbitrary projects do not systematically load that project’s `AGENTS.md` / `CLAUDE.md` / KB or follow that repo’s practices. Parallel feature work also lacks an explicit spawn model (CEO → many PM teams; PM → many Dev–QA teams). Vague asks need a clarify step; research and post-feature maintenance notes need a durable pack path.

## Goals

- Bundle **team folder skills** with the app (seeded into every new/missing pack slug like other defaults): **`p-ceo`**, **`p-grill`**, **`p-pm`**, **`p-dev`**, **`p-qa`** (not `paiku-*` slugs).
- Skills are **project-agnostic**: work on any repo; before coding, read repo agent docs and follow that repo’s practices.
- Clear org model: **`p-ceo` = CEO / Product Owner**; **`p-grill` = clarify until unambiguous**; **`p-pm` = feature manager**; **`p-dev`** implements; **`p-qa`** verifies. CEO may spawn **multiple PM→Dev→QA** feature teams; PM may spawn **multiple Dev→QA** task teams.
- **`p-ceo` / `p-pm` use `p-helper`** for research/knowledge and for **maintenance notes after large features**.
- Keep existing defaults (`p-helper`, `p-writing-skill`, `p-feature-skill`); update `p-feature-skill` to point at the `p-*` pipeline including grill/helper.
- Auto-link into agent skill dirs (existing `auto_link_pack_skills`).

## Non-goals

- Renaming this repo’s local `.cursor/skills/paiku-*` in the same slice (optional follow-up: thin stubs that point at pack `p-*`).
- Building an in-app “team orchestrator” UI.
- Changing pack format version.
- Replacing Capture / MCP helper skills.

## Users & flows

1. Fresh pack → seed includes `skills/p-ceo|p-grill|p-pm|p-dev|p-qa/SKILL.md` (+ existing helpers) → auto-link → Cursor/Claude/Codex/Antigravity can invoke them on any project cwd.
2. User: “/p-ceo build X for this repo” → if vague, CEO invokes `p-grill` → CEO may invoke `p-helper` for research → writes requirements → spawns PM (or multiple PMs) → each PM drives Dev→QA → after large PASS, `p-helper` maintenance notes.
3. User asks for two features in parallel → CEO starts two PM lines without blocking on the first.

## UX / parity

- Skills tab lists the new slugs; cream chrome unchanged.
- Match prior Paiku? **N** for skill content (user-approved: project-agnostic team) — seed mechanism unchanged.

## Functional requirements

### FR1 — Default skill assets

- Add under `apps/paiku-host/resources/default-skills/`:
  - `p-ceo/SKILL.md`
  - `p-grill/SKILL.md`
  - `p-pm/SKILL.md`
  - `p-dev/SKILL.md`
  - `p-qa/SKILL.md`
- Enrich `p-helper/SKILL.md` for CEO/PM research + post-feature maintenance notes.
- Register in `DEFAULT_SKILLS` (folder bodies via `include_str!`); version **1** for new slugs.
- Never overwrite existing pack skill with same slug (existing seed rule).

### FR2 — Project bootstrap (team skills)

Each of `p-ceo` / `p-grill` / `p-pm` / `p-dev` / `p-qa` must instruct, at start of work on a codebase:

1. Detect project root (workspace / git root / user-stated path).
2. **Read if present** (do not fail if missing): `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, `.cursorrules`, `CONTRIBUTING.md`, `README.md` (coding sections), `docs/agent-kb/**`, `.cursor/rules/**`, `.agents/**`, and any path those docs link as required reading.
3. **Follow that repo’s coding practices**, test commands, and doc hygiene — repo docs override generic defaults when they conflict.
4. Prefer the project’s package manager / build / test scripts over inventing new ones.

### FR3 — Role model & spawning

| Role | Title | Does | Does not |
|------|--------|------|----------|
| `p-ceo` | CEO / Product Owner | Priority, requirements, spawn **N** PM feature teams; invoke grill/helper | Implement product code; self-certify done |
| `p-grill` | Clarifier | Ask until goals / non-goals / done-when are clear | Code or invent unanswered scope |
| `p-pm` | Feature manager | Drive slice to usable PASS; spawn **N** Dev→QA task teams; completion/parity gate; grill + helper | Invent scope without CEO/user brief |
| `p-dev` | Developer | Implement against requirements; TDD when contracts change | Claim product complete |
| `p-qa` | QA | Evidence-backed PASS/FAIL vs acceptance | Implement features in QA mode |
| `p-helper` | Pack knowledge | Research/save notes; post-large-feature maintenance notes when CEO/PM ask | Own product completion |

- **CEO spawn:** for each concurrent feature → one PM line (PM + Dev + QA). Do not serialize unrelated features unless user asks.
- **PM spawn:** for independent tasks under one feature → multiple Dev→QA pairs; PM keeps a punch list and does not idle between FAIL→fix.
- Handoff language stays explicit (“Invoke **p-dev** with …”).
- Vague work → **`p-grill`** before locking requirements or Dev work.
- Research / lasting notes → **`p-helper`** (required after large feature PASS unless user defers by name).

### FR4 — Clean content (strip product-only hard-coding from bundled text)

- Bundled skills must **not** require a specific app stack (e.g. Ghostty/AppKit) as universal rules.
- Instead: treat those as *repo-specific* constraints loaded from that project’s AGENTS.md when present.
- Keep pipeline discipline: requirements before code; evidence before PASS; no idle handoff.

### FR5 — Local repo skills (optional same turn)

- This repo may keep `.cursor/skills/paiku-*` as Paiku-specific overrides; pack defaults are **`p-ceo` / `p-pm` / `p-dev` / `p-qa`** only.

## Performance / reliability

- Seed remains non-fatal; auto-link collisions still report copyable commands.
- No launch-path changes required beyond seed list growth.

## Acceptance criteria (for paiku-qa)

- [ ] AC1 Fresh pack seeds `skills/p-ceo|p-grill|p-pm|p-dev|p-qa/SKILL.md` (folders).
- [ ] AC2 Existing pack without those slugs gains them on ensure; existing edited slugs not overwritten.
- [ ] AC3 Bundled SKILL bodies mention AGENTS.md/CLAUDE.md (or equivalent) bootstrap and CEO/PM spawn model.
- [ ] AC4 Bundled bodies do not hard-require a single product stack as universal law.
- [ ] AC5 Auto-link creates directory links for the team skills when targets allow.
- [ ] AC6 Host `cargo test` skills seed tests updated/pass (8 defaults).
- [ ] AC7 `p-helper` / `p-writing-skill` still seed; `p-feature-skill` references `p-ceo` / `p-grill` / `p-pm` / `p-dev` / `p-qa` / `p-helper`.
- [ ] AC8 `p-ceo` and `p-pm` instruct using `p-grill` when vague and `p-helper` for research + post-large-feature maintenance notes.
- [ ] AC9 `p-helper` documents research-for-team and maintenance-notes sections.

## Test plan sketch

- Automated: extend `ensure_pack_layout` / seed tests for new slugs (incl. `p-grill`).
- Manual: wipe pack skills marker for new slugs or use temp pack; open Skills tab; confirm team folders + link.

## Out of scope follow-ups

- GUI for “spawn team” in Paiku chrome.
- Renaming slugs away from `paiku-*` brand.

## Decisions log

- **2026-12-09:** User: promote software-dev team skills bundled with app; clean + project-agnostic; read AGENTS.md/CLAUDE.md/KB; follow repo practices; Owner=CEO can spawn multiple PM-Dev-QA; PM can spawn multiple Dev-QA.
- **2026-12-09:** Slugs are **`p-ceo`**, **`p-pm`**, **`p-dev`**, **`p-qa`** (not `paiku-owner` etc.).
- **2026-12-09:** Add **`p-grill`**; **`p-ceo` / `p-pm`** must use **`p-helper`** for research and post-large-feature maintenance notes.

## Handoff

- Next: **p-qa** AC1–AC9 (resources + `DEFAULT_SKILLS` + tests already updated).
- Parity: **p-pm** if Skills seed/docs inventory touched — update `AGENTS.md` / agent-kb same turn on PASS.
