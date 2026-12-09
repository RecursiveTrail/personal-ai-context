# Folder skills + pack skills sync + Skills-tab setup prompts — Requirements

**Date:** 2026-12-09  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.19** (included with pack shelves/skills onboarding)  
**Related:** Default skills FR8 in [`2026-12-09-paiku-native-polish-restore-skills-requirements.md`](2026-12-09-paiku-native-polish-restore-skills-requirements.md); explorer Skills [`2026-12-07-paiku-native-explorer-skills-shelves-chrome-requirements.md`](2026-12-07-paiku-native-explorer-skills-shelves-chrome-requirements.md); pack format [`docs/pack-format.md`](../../pack-format.md)  
**Target:** **0.4.19** (or next minor after 0.4.18)

## Problem

Pack skills today are flat `skills/<slug>.md`. That blocks co-located supporting docs (`kb/`, examples) and mismatches how Cursor/Claude/Agents expect skills (`<name>/SKILL.md`). When a user points Paiku at an existing pack that already has a `skills/` tree, discovery and linking are incomplete for folder-shaped skills. Silent auto-symlink also gives no clear recovery when linking fails or needs a one-time install step the user should run in Terminal.

## Goals

- Prefer **folder skills**: `skills/<slug>/SKILL.md` (+ optional siblings like `kb/`).
- Keep **flat** `skills/<slug>.md` as legacy read support (no forced mass rewrite of user packs).
- Seeded defaults (`p-writing-skill`, `p-helper`, `p-feature-skill`) ship as **folders**.
- On **Change Pack Folder** / pack ensure: discover existing `skills/` (folder + flat), list them in Skills, and sync links into agent skill dirs when possible.
- Skills tab shows a clear **setup / link status** with **copyable Terminal commands** when install or linking still needs a user step (or auto-link failed).
- MCP / Connect page copy: MCP is an **optional add-on**; agents can read/write shelves and skills on disk without MCP.

## Non-goals

- In-app skill CRUD editor (edit via Terminal remains).
- Cloud sync of skills.
- Importing arbitrary `.cursor/skills` from a random project **into** the pack as a one-click merge (optional follow-up — see Out of scope).
- Removing MCP / Capture `:8787` (keep optional).
- Changing Capture note/shelf format.
- Re-enabling Cursor/Grok auto-resume (stays 0.4.18 policy).
- WKWebView / dual chrome.

## Users & flows

1. Fresh pack → ensure seeds `skills/p-helper/SKILL.md` (etc.) as folders; Skills tab lists them; auto-link attempts agent dirs.
2. User **File → Change Pack Folder…** to a pack that already has `skills/foo/SKILL.md` and/or legacy `skills/bar.md` → Skills shows both; Paiku uses them without wiping user content; links refresh.
3. Auto-link cannot create a symlink (collision, missing parent, permission) → Skills tab banner/panel lists what’s missing + a command the user can paste into Terminal (or “Add to Terminal”).
4. User opens `SKILL.md` or a co-located `kb/*.md` → Markdown preview (parity with existing MD preview).
5. User opens **MCP** → sees that MCP is optional; pack files are enough for agents; MCP remains for search/structured tools / Capture sync.

## UX / parity

- Nav **Terminal | Shelves | Skills | MCP** unchanged; cream chrome.
- Skills remains explorer + read-only preview (no New/Save CRUD chrome).
- Match prior Paiku? **N** for skill **on-disk shape** — **user-approved**: folder + `SKILL.md` preferred; flat legacy OK.
- Match prior Paiku? **N** for Connect framing — **user-approved**: MCP optional add-on copy.
- Setup prompt: short, actionable, cream-compatible; primary actions = **Copy command** (clipboard + visible feedback) and optionally **Add to Terminal** (inject/focus) — no silent-only failure.

## Functional requirements

### FR1 — Folder skill layout (pack contract, additive)

- Canonical new skill path: `skills/<slug>/SKILL.md` (case-sensitive `SKILL.md` preferred; accept `skill.md` only if already needed for robustness — prefer documenting `SKILL.md` only).
- Co-located files under `skills/<slug>/` (e.g. `kb/`) are part of the skill package; explorer shows the folder tree.
- `SkillsStore::list_skills` / get / upsert / delete / seed understand folders:
  - **List:** each directory under `skills/` that contains `SKILL.md` is one skill; each top-level `*.md` (not inside a skill folder) remains one legacy skill.
  - **Id/path:** stable id from slug; path points at `skills/<slug>/SKILL.md` for folders.
  - **Upsert (MCP/API):** create/update as folder form for new skills; do not convert existing flat files unless an explicit migrate is requested (non-goal for silent convert).
- Default seed writes **folders** (and updates `_meta/default-skills.json` accordingly). Do not overwrite existing folder or flat skill with the same slug.

### FR2 — Existing pack skills sync on pack select / ensure

- When pack root is set or changed (`Change Pack Folder…`, launch ensure, pack switch):
  1. Ensure `skills/` exists (create empty if missing).
  2. Discover folder + flat skills (FR1).
  3. Seed defaults only for **missing** slugs (existing user skills win).
  4. Run **auto-link** into Claude / Cursor / Agents / workspace `.cursor/skills` (existing targets), treating folder skills as symlink **of the skill directory** (or of `SKILL.md` if a target requires a file — prefer directory symlink when the agent expects `<name>/SKILL.md`).
- Skills tab `on_shown` refreshes discovery + link status (not only silent link).

### FR3 — Skills-tab setup / link prompts

- Skills surface shows a compact status strip or empty-adjacent panel when action is needed, e.g.:
  - “N skills in pack; M linked to Cursor / Claude / Agents”
  - Failures: “Could not link `p-helper` → `~/.cursor/skills/p-helper` (file exists and is not a symlink)”
- For each actionable gap, provide a **copyable shell command** (and clipboard feedback), e.g. mkdir + `ln -s` examples matching Paiku’s intended targets, or `Paiku → Install Agent Hooks…` reminder only if hooks are relevant (hooks are not required for skill link — keep skill prompts about **skill linking**, not agent-resume).
- Optional: **Run in Terminal** / **Add to Terminal** injects the command into the focused Terminal tab (parity with preview Add to Terminal). If inject is hard this slice, Copy alone is enough for PASS; Add to Terminal is P1.
- When everything is healthy: hide or collapse the prompt (no nag).

### FR4 — Migration / dual-read

- Packs with only flat `.md` keep working.
- Packs with mix of flat + folder work.
- Document in pack-format / agent-kb: folder preferred; flat legacy.
- No breaking pack version bump if additive (record “backward-compatible version 1 addition”).

### FR5 — Tests

- Host: list discovers folder `SKILL.md` + flat `.md`; seed creates folders; seed skips existing; auto-link links directories; association/link report exposes failures for UI.
- Native: Skills tree shows folders; setup panel copy path smoke (unit or light UI).

### FR6 — MCP Connect optional framing

- Connect / MCP page blurb (and setup prompt intro if present) states clearly that **MCP is optional**: agents can read and write shelves and skills as files in the pack; MCP is an add-on for search / structured tools / Capture localhost sync.
- Do not remove Connect or the copy buttons.

## Performance requirements

- PR1 Pack switch / Skills show: discovery capped reasonably (same order as today’s list; no recursive whole-disk walk outside `skills/`).
- PR2 Auto-link remains idempotent; main thread not blocked on large trees (defer/heavy work off UI if needed).
- PR3 Terminal / Ghostty tick unaffected.

## Reliability / anti-regressions

- No WKWebView; no dual chrome; no half-pane.
- Never delete user skill bodies/folders on seed.
- Never overwrite non-symlink collisions in agent dirs (report + prompt instead).
- Capture `:8787` unchanged; graceful bind.
- Shelves still hides `skills/` and `_meta/`.

## Technical constraints

- Touch: `apps/paiku-host` (`skills.rs`, `skill_links.rs`, pack ensure), `apps/paiku-native` (`ui/skills.rs`, browse empty/hint, maybe host API for link status), `apps/paiku-host/resources/default-skills/` (folder templates), docs (`pack-format.md`, agent-kb), tests.
- Pack format / MCP: **additive** — list/get paths may include `skills/<slug>/SKILL.md`; confirm MCP skill tools still resolve.
- Platforms: macOS native first.

## Acceptance criteria (for paiku-qa)

- [x] AC1 New seed → `skills/p-writing-skill/SKILL.md`, `p-helper/SKILL.md`, `p-feature-skill/SKILL.md` exist (folders).
- [x] AC2 Pack with only legacy flat `skills/old.md` still lists and opens in Skills.
- [x] AC3 Pack with `skills/foo/SKILL.md` + `kb/note.md` lists `foo`; tree can open `SKILL.md` / `kb` files; MD preview works.
- [x] AC4 Change Pack Folder to a pack that already has skills → Skills shows them without wiping; defaults only fill missing slugs.
- [x] AC5 Auto-link creates agent-dir entries for folder skills; collision → Skills tab shows failure + copyable command (clipboard feedback).
- [x] AC6 Healthy link state → no nagging setup banner (or collapsed).
- [x] AC7 Launch smoke / Skills route / cream chrome / Shelves still hides `skills/`.
- [x] AC8 Host unit tests for list/seed/link folder + flat pass.
- [x] AC9 MCP page states MCP is optional / agents can use pack files directly.

## Test plan sketch (for paiku-qa)

- Automated: `cargo test -p paiku-host --lib` (skills + skill_links).
- Manual: fresh `~/Paiku`, Change Pack to fixture with mixed flat/folder, open Skills, force a non-symlink collision and verify prompt + copy.
- Regressions: Shelves filter, MD preview, auto-link idempotent re-entry.

## Out of scope follow-ups

- One-click import from a project’s `.cursor/skills` **into** the pack.
- Interactive in-app skill authoring UI.
- Silent convert of all flat skills to folders.
- Grok-native skill resume / Cursor auto-resume (separate).

## Product notes (owner)

- **Good idea?** Yes — matches agent ecosystems and unlocks co-located kb for `p-feature-skill`.
- **Doable?** Yes — mostly `paiku-host` discovery/link + Skills chrome for status/commands; additive pack contract; dual-read avoids data loss.

## Decisions log

- **2026-12-09:** User approved folder skills + pack sync + Skills setup prompts; MCP stays optional add-on with Connect copy; implement now (owner → paiku-dev).
- **2026-12-09:** Prefer **Antigravity** (or project Terminal agents) for **paiku-dev / paiku-qa** execution to save Cursor token cost. Owner keeps requirements + triage here; heavy impl/verify runs outside Cursor when possible.

## Handoff

- Preferred executor: **Antigravity** acting as **paiku-dev** (then **paiku-qa**) against this doc — follow `.cursor/skills/paiku-dev/SKILL.md` / `paiku-qa/SKILL.md`.
- Then: **paiku-pm** parity gate (can stay in Cursor or Antigravity) — drive to usable PASS; update `AGENTS.md` + `docs/agent-kb/` same turn on ship.
- Owner in Cursor: coordinate, decide product questions, paste Antigravity prompts — do not burn Cursor on full implement loops unless Antigravity is unavailable.

### Antigravity kickoff prompt (paste)

```text
Act as paiku-dev for Personal Context OS.
Read and follow: .cursor/skills/paiku-dev/SKILL.md
Requirements (implement all FRs FR1–FR6): docs/superpowers/specs/2026-12-09-paiku-native-folder-skills-pack-sync-requirements.md
Repo root: this workspace.
Hard rules: apps/paiku-host + apps/paiku-native only; folder skills skills/<slug>/SKILL.md + flat legacy; seed defaults as folders; Skills-tab link status + copyable commands; MCP Connect copy = optional add-on; no WKWebView; no Cursor/Grok auto-resume; TDD host; CARGO_TARGET_DIR=$TMPDIR/paiku-native-target-skills; DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer.
When done: append ### paiku-dev implementation note to the requirements doc; then switch to paiku-qa (same path, AC1–AC9) per .cursor/skills/paiku-qa/SKILL.md; then paiku-pm parity gate per .cursor/skills/paiku-pm/SKILL.md and update AGENTS.md + docs/agent-kb/ same turn.
Do not wait for the user between FAIL→fix cycles.
```

### paiku-dev implementation note

- Requirements: `docs/superpowers/specs/2026-12-09-paiku-native-folder-skills-pack-sync-requirements.md`
- Changed:
  - `apps/paiku-host/resources/default-skills/{p-writing-skill,p-helper,p-feature-skill}/SKILL.md` (replaced flat `.md` templates with folder templates)
  - `apps/paiku-host/src/skills.rs` (folder `skills/<slug>/SKILL.md` + legacy flat `skills/<slug>.md` dual-read, folder default seeding without overwriting existing folder or flat slugs, folder upsert/rename preserving co-located files like `kb/`, folder delete)
  - `apps/paiku-host/src/skill_links.rs` (symlink folder skills as directories `<target>/<slug>` → `<pack>/skills/<slug>`, directory collision checks, `SkillLinkIssue` + `AutoLinkReport` summary/details/commands)
  - `apps/paiku-host/src/lib.rs` (updated `ensure_pack_layout` + added `set_pack_path` discovery test)
  - `apps/paiku-native/src/ui/skills.rs` (Skills link status/setup banner when linking has issues with Copy command + clipboard feedback + Add to Terminal; hidden when healthy)
  - `apps/paiku-native/src/app.rs` (`changePackFolder:` refreshes pack skills/auto-link/Shelves/Connect; wired `skillsCopyLinkCmd:` and `skillsAddLinkToTerminal:`; added `PAIKU_DEV_SMOKE_FOLDER_SKILLS`)
  - `apps/paiku-native/src/ui/{file_tree,browse,shelves,connect}.rs` (test/smoke accessors + optional MCP copy unit test)
  - `docs/pack-format.md` (documented backward-compatible version 1 folder skill addition)
- Tests run:
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib`: 102 passed, 0 failed
  - `cargo test --manifest-path apps/paiku-native/Cargo.toml --bin paiku-native`: 31 passed, 0 failed
- Known gaps vs acceptance: none (pending bundle + `paiku-qa` AC1–AC9 + launch smoke)
- Ready for: paiku-qa

### paiku-qa report

- Build under test: `dist/Paiku.app` (`CFBundleShortVersionString` `0.4.18`, built with `./scripts/bundle-paiku-native.sh`)
- Requirements: `docs/superpowers/specs/2026-12-09-paiku-native-folder-skills-pack-sync-requirements.md`
- Acceptance criteria: 9 passed / 9 total (AC1–AC9)
- Launch smoke: PASS — `ALIVE=yes`, `LOCK_SLOW=0`, `HEALTH_8787={"notes":1,"ok":true}`, `CRASH_LOG=none` (isolated `HOME=/tmp/paiku-qa-home-launch`)
- Automated:
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib`: 102 passed, 0 failed
  - `cargo test --manifest-path apps/paiku-native/Cargo.toml --bin paiku-native`: 31 passed, 0 failed
  - `PAIKU_DEV_SMOKE_FOLDER_SKILLS=1` on `dist/Paiku.app/Contents/MacOS/Paiku` (`HOME=/tmp/paiku-qa-home-skills`): `RESULT pass=true` (`AC1_seed_folders_ok=true`, `AC2_legacy_flat_ok=true`, `AC3_folder_kb_md_ok=true`, `AC4_change_pack_ok=true`, `AC5_autolink_collision_copy_ok=true`, `AC6_healthy_banner_hidden_ok=true`, `AC7_shelves_hides_skills_ok=true`, `AC9_mcp_optional_ok=true`, `SKILLS_CRASH_LOG=none`)
- Manual checks:
  - Visually inspected `/tmp/paiku-dev-evidence/folder-skills/01-skills-collision.png`, `02-skills-healthy.png`, `03-mcp.png`: cream chrome, pill nav, unclipped wrapped command box with `Copy command` / `Add to Terminal` / `✓ Copied command`, banner disappears when healthy, `KB Note` renders in Markdown preview, MCP blurb + prompt show optional add-on copy.
- Regressions found:
  - Initial QA run caught a Tokio runtime panic in `Host::set_pack_path` (`watch::spawn_watcher` called from AppKit main thread without entering Tokio runtime) and slight vertical clipping on the wrapped command box in `01-skills-collision.png`. Both were returned to `paiku-dev`, fixed, rebuilt, and re-verified PASS.
- paiku-pm parity needed?: yes — gate: PASS
- Verdict: PASS
- Next: ship

### paiku-pm parity gate

- Slice: Folder skills + pack skills sync + Skills-tab setup prompts (FR1–FR6)
- Features touched: `paiku-host` (`skills.rs`, `skill_links.rs`, `lib.rs`, `resources/default-skills/`), `paiku-native` (`ui/skills.rs`, `app.rs`, `ui/connect.rs`, `ui/browse.rs`, `ui/file_tree.rs`, `ui/shelves.rs`), `docs/pack-format.md`
- Checklist items verified:
  - App shell/nav: **Terminal | Shelves | Skills | MCP** intact, cream chrome, `dist/Paiku.app` launch smoke + `:8787` health PASS
  - Host/pack: default folder seed, dual-read (`skills/<slug>/SKILL.md` + legacy `skills/<slug>.md`), `Host::set_pack_path` Tokio handle enter + non-destructive discovery
  - Shelves: hides `skills/` and `_meta/` (`shelves_tree=["preferences"]`), read-only MD preview
  - Skills: folder tree + `kb/` MD preview, directory auto-symlink, collision setup banner with `Copy command` (clipboard + status feedback) + `Add to Terminal`, hidden when healthy
  - MCP / Connect: optional add-on copy in blurb + setup prompt, `Copy setup prompt` / `Copy Cursor JSON` feedback verified
- Usability smoke (touched surfaces): [x] pass — `dist/Paiku.app` launched clean (`LOCK_SLOW=0`, `HEALTH_8787={"notes":1,"ok":true}`), Skills collision banner & healthy collapse + clipboard copy + Shelves filter + MCP copy visually verified via screenshots
- UX checks: [x] single chrome  [x] no half-pane  [x] cream parity  [x] labels match
- Agent docs updated same turn (`AGENTS.md` / `docs/agent-kb/`): [x] yes (`AGENTS.md`, `docs/agent-kb/paiku-terminal.md`, `docs/pack-format.md`)
- Anti-regressions clear: [x] yes (no WKWebView, no dual chrome, no Cursor/Grok auto-resume changes, no overwrite of user skills or non-symlink collisions)
- Gaps / follow-ups: none
- Completion: drove to PASS without idle handoff? [x] yes
- Verdict: PASS
