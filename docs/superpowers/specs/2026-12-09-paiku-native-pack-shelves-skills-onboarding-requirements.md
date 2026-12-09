# Pack layout `shelves/` + `skills/` + first-launch pack picker — Requirements

**Date:** 2026-12-09  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.19** (paiku-qa PASS + paiku-pm PASS)  
**Related:** Folder skills [`2026-12-09-paiku-native-folder-skills-pack-sync-requirements.md`](2026-12-09-paiku-native-folder-skills-pack-sync-requirements.md); pack format [`docs/pack-format.md`](../../pack-format.md); Capture sync  
**Target:** **0.4.19** if not yet shipped; else **0.4.20**

## Problem

1. **Pack shape is asymmetric.** Skills live under `skills/`; shelf notes still sit as **top-level** directories (`preferences/`, `work/`, …). Users expect the pack to be two clear trees: **`shelves/`** and **`skills/`**.
2. **First launch silently picks a pack** (`~/.paiku/paiku.json` → legacy `~/.personal-os/personal-os` → `~/Paiku` → create default). That surprises users and can bind an old/wrong tree without consent.
3. When the user **does** point at a folder that already has shelves/skills, Paiku must **discover, sync, link**, and surface anything that needs a **copyable Terminal prompt** — not fail silently.

## Goals

- Canonical pack layout: **`shelves/<shelf>/…`** for notes and **`skills/<slug>/SKILL.md`** (folder skills; flat legacy still dual-read).
- **First run / no saved pack:** show a clear **Choose Pack Folder…** flow (sheet). Do **not** silently create or bind `~/Paiku` / legacy paths without the user choosing (or explicitly confirming a suggested path).
- On pack select / change: ensure `shelves/` + `skills/` + `_meta/`; discover existing content; seed default skills only for **missing** slugs; auto-link skills; refresh Shelves/Skills/Connect.
- Linking / setup that cannot complete automatically → **Skills (and/or first-run) banner** with **Copy command** / optional **Add to Terminal** (parity with folder-skills FR3–FR5). Same pattern for any one-shot pack migrate prompt.
- Shelves explorer roots at **`pack/shelves`** (like Skills roots at `pack/skills`). Remove any **virtual** “club” tree hack if present.

## Non-goals

- Forcing a mass silent rewrite of every existing pack without dual-read / migrate path.
- In-app note/skill CRUD editors.
- Cloud sync / accounts.
- Re-enabling Cursor/Grok auto-resume.
- Changing Capture’s browser storage model beyond understanding the new on-disk paths for export/import (call out follow-up if Capture write path must move).

## Users & flows

1. **Fresh Mac / wiped `~/.paiku`:** Launch Paiku → no saved pack → **modal/sheet: Choose Pack Folder…** (Create New / Choose Existing). User picks (or creates) a folder → Paiku writes `packPath`, ensures layout, seeds defaults into `skills/`, empty `shelves/` (or default shelves if product already seeds them — prefer empty shelves + document), refreshes UI.
2. **Existing pack with legacy top-level shelves** (`preferences/foo.md` at pack root): On select, **dual-read** still loads notes; Shelves UI prefers `shelves/` when present. Offer **one optional migrate prompt** (copyable) to move top-level shelf dirs into `shelves/` — never destroy without user action.
3. **Existing pack already has `shelves/` + `skills/`:** Discover both; list in Shelves/Skills; auto-link skills; show link issues with copyable commands.
4. **File → Change Pack Folder…:** Same ensure + discover + link + refresh as first choose.

## UX / parity

- Nav **Terminal | Shelves | Skills | MCP** unchanged; cream chrome.
- Shelves header ≈ **“Shelves folder”**; tree rooted at `pack/shelves` (children = each shelf folder). Folder click does **not** open preview; note `.md` click does (keep current file-click preview rule).
- Skills unchanged from folder-skills slice (root `pack/skills`, link banner).
- First-launch chooser: AppKit sheet (`beginSheetModalForWindow`), not `runModal` while terminal ticks; cancel → app usable but Shelves/Skills empty-state explaining pack required (or re-prompt — prefer empty-state + menu **Change Pack Folder…** still enabled).
- Match prior Paiku? **N** for pack root layout and silent default pack — **user-approved**.

## Functional requirements

### FR1 — Canonical pack directories

- Ensure on pack bind:
  - `shelves/` (create if missing)
  - `skills/` (existing ensure + folder-skill seed rules)
  - `_meta/` as today
- **Do not** treat `skills/` or `_meta/` as shelves.

### FR2 — Dual-read shelves (additive pack contract)

- **Preferred note path:** `shelves/<shelf>/<note>.md` with frontmatter `shelf: <shelf>`.
- **Legacy:** top-level `<shelf>/<note>.md` (current v1) remains readable until migrated.
- Store / MCP / HTTP list+get must see **union** of both (stable ids; prefer `shelves/` path if the same id appears twice).
- New notes written by host/API go under **`shelves/<shelf>/`** (not top-level).
- Update `docs/pack-format.md` (version stays **1**, additive). Capture export/import follow-up called out if Capture still writes top-level.

### FR3 — Shelves UI roots at `shelves/`

- `ShelvesController` browse root = `pack_path.join("shelves")` (mirror Skills → `skills`).
- Hide/remove virtual club-root tree behavior if added experimentally.
- Empty `shelves/` → empty-state copy: choose/create shelves via Terminal / Capture.

### FR4 — First launch / no pack: ask, don’t assume

- If `~/.paiku/paiku.json` has **no** usable `packPath` (missing/empty/path gone):
  - **Do not** auto-bind legacy `~/.personal-os/personal-os` or auto-create `~/Paiku` without UI.
  - Present **Choose Pack Folder…** sheet with:
    - **Choose Existing…** (NSOpenPanel directory)
    - Optional **Use suggested** only as an explicit button (e.g. `~/Paiku`), never silent
    - **Cancel** → no pack bound; Shelves/Skills show “Choose a pack folder (File → Change Pack Folder…)”
  - On confirm: persist `packPath`, `ensure_pack_layout`, discover, auto-link, refresh.
- If saved `packPath` exists and is readable → keep current start (no chooser every launch).

### FR5 — Sync + link on pack select

- On first choose and **Change Pack Folder…**:
  1. Ensure FR1 dirs  
  2. Load notes (FR2 dual-read)  
  3. Discover skills (folder + flat); seed missing defaults only  
  4. `auto_link_pack_skills` → Skills banner on issues (existing FR3–FR5 from folder-skills)  
  5. Refresh Shelves / Skills / Connect  
- Optional migrate: if legacy top-level shelf dirs exist and `shelves/` is empty or missing those slugs, show a **copyable migrate prompt** (e.g. `mkdir -p shelves && mv preferences routines … shelves/`) via banner or alert with **Copy command** — user runs it; Paiku rediscovers on next show / Change Pack.

### FR6 — Preview / title hygiene (already partially shipped)

- Keep: folder click ≠ preview; `SKILL.md` / note click = preview.
- Keep: Markdown preview skips duplicate frontmatter title when body H1 matches.

## Performance requirements

- PR1 Launch: chooser sheet must not deadlock Ghostty/TermView (no `runModal` on main while PTY ticks).
- PR2 Pack switch: no main-thread Tokio panic (`set_pack_path` enters Host runtime handle — already required).
- PR3 Dual-read scan stays bounded (same order as today’s store load).

## Reliability / anti-regressions

- No WKWebView UI; no dual chrome; no half-pane.
- No `.expect` on pack/bind failures.
- Capture `:8787` preferred; graceful if busy.
- Do not wipe user shelves/skills on pack switch.
- Do not overwrite non-symlink skill link collisions (report + copyable command).
- Cursor/Grok auto-resume stays off (0.4.18).

## Technical constraints

- Touch: `apps/paiku-host` (store load paths, `ensure_pack_layout`, note write path, tests), `apps/paiku-native` (launch chooser, Shelves root, remove virtual club if any), `docs/pack-format.md`, fixtures as needed for dual-read tests.
- Pack format / MCP: **additive** dual-read; document in pack-format.
- Platforms: macOS native first.
- Prefer Antigravity for heavy impl when available (print-mode under PTY; no `apps/*/target` under repo).

## Acceptance criteria (for paiku-qa)

- [x] AC1 Fresh `~/.paiku` (no packPath) → launch shows Choose Pack Folder sheet; no silent bind to legacy/default.
- [x] AC2 User chooses empty folder → pack gets `shelves/`, `skills/` (with default folder skills), `_meta/`; Shelves rooted at `shelves/`; Skills lists defaults.
- [x] AC3 User chooses pack that already has `shelves/` + `skills/` → both appear; notes open; skills list; auto-link attempted.
- [x] AC4 Legacy top-level shelf dirs still list/open notes (dual-read) without data loss.
- [x] AC5 New note via host/API lands under `shelves/<shelf>/`.
- [x] AC6 Skill link collision → copyable command / Add to Terminal (no silent fail).
- [x] AC7 Cancel chooser → app runs; Shelves/Skills empty-state; Change Pack Folder… still works.
- [x] AC8 Launch smoke: alive, no `lock_slow`, `:8787` health when pack bound; no crash on chooser.
- [x] AC9 Host unit tests cover dual-read + ensure `shelves/` + no silent resolve when config empty (where testable).

## Test plan sketch (for paiku-qa)

- Automated: `cargo test` host store/pack dual-read; native unit tests for preview title dedupe if touched.
- Manual: wipe `~/.paiku` only; launch → chooser; pick temp pack; confirm trees; pick legacy fixture pack; confirm dual-read; force skill link collision; copy command.
- Regressions: folder skills, MCP optional copy, Terminal typing, Capture sync when pack bound.

## Out of scope follow-ups

- Capture UI writing notes under `shelves/` by default (if still top-level today).
- One-click in-app migrate button that moves dirs without Terminal (Copy command is enough for PASS).
- Renaming pack root folder itself.

## Decisions log

- **2026-12-09:** User: pack should have two folders — **shelves** and **skills**. First install must **ask** for pack folder (not silent). If shelves/skills already present → sync + link; for linking/work, ask user to run a prompt.
- **2026-12-09:** Virtual UI-only “club” under Shelves is **not** the product solution — prefer real `shelves/` on disk + dual-read legacy.

## Handoff

- Next: **paiku-dev** implements against this doc (TDD host pack/store first; then native chooser + Shelves root).
- Then: **paiku-qa** AC1–AC9 + launch smoke.
- Parity: **paiku-pm** gate required (Shelves/Skills/host/pack inventory) — drive to usable PASS; update `AGENTS.md` + `docs/agent-kb/` + `docs/pack-format.md` same turn on PASS.
- Preferred executor: **Antigravity** for impl/QA loops when available; owner stays triage in Cursor.

### Antigravity kickoff prompt (paste)

```text
Act as paiku-dev for Personal Context OS.
Read and follow: .cursor/skills/paiku-dev/SKILL.md
Requirements: docs/superpowers/specs/2026-12-09-paiku-native-pack-shelves-skills-onboarding-requirements.md
Repo: /Volumes/T7/ex-work/work/personal-ai-context
Implement FR1–FR6. Remove virtual Shelves club-root if present; use real shelves/ + dual-read.
First launch: ask for pack folder (no silent default). Sync + link existing shelves/skills; copyable prompts on link/migrate needs.
TDD host first. CARGO_TARGET_DIR=$TMPDIR/paiku-native-target-pack DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
Append paiku-dev note; then paiku-qa; then paiku-pm. Do not wait for the user between FAIL→fix.
```

### paiku-dev implementation note

- Requirements: `docs/superpowers/specs/2026-12-09-paiku-native-pack-shelves-skills-onboarding-requirements.md` (plus keeping `2026-12-09-paiku-native-folder-skills-pack-sync-requirements.md`)
- Changed:
  - `apps/paiku-host/src/paiku_config.rs`: removed silent fallback to `~/.personal-os/personal-os` / `~/Paiku` and silent `~/.personal-os/chit.json` migration; `resolve_pack_path` now returns `Some(path)` only when `pack_path` is set and exists on disk.
  - `apps/paiku-host/src/store.rs`: added `SHELVES_DIR = "shelves"`, reserved `shelves` alongside `_meta` and `skills`, implemented dual-read `scan` (union of legacy `<shelf>/*.md` and `shelves/<shelf>/*.md`, preferring `shelves/` on duplicate id), routed new/moved note writes to `shelves/<shelf>/<slug>.md`, added `Store::unbound()`, and added `legacy_shelf_migration` detection + copyable `mv` command.
  - `apps/desktop/src-tauri/src/store.rs`: mirrored dual-read `shelves/` + legacy scan and `shelves/<shelf>/` write path so bundled `personal-os-mcp` reads and writes the same pack layout.
  - `apps/paiku-host/src/lib.rs`: `ensure_pack_layout` now creates `shelves/`, `_meta/`, and `skills/` (seeding missing default folder skills); added `Host::start_opt` / `start_preferring_opt` for unbound startup without creating `~/Paiku`, `Host::pack_path() -> Option<PathBuf>`, `Host::legacy_shelf_migration()`, and `resolve_startup_pack() -> Result<Option<PathBuf>, String>`.
  - `apps/paiku-native/src/ui/file_tree.rs` & `browse.rs`: removed the virtual `shelves` club-root (`is_virtual_club`, `club_root_name`, `set_club_root_name`), added `Option<PathBuf>` browse root support (no `create_dir_all` when unbound) and distinct empty states for unbound (`"Choose a pack folder (File → Change Pack Folder…)"`) vs empty `shelves/`.
  - `apps/paiku-native/src/ui/banner.rs`: extracted shared `ActionBanner` (`Copy command` + `Add to Terminal` + copy feedback).
  - `apps/paiku-native/src/ui/shelves.rs` & `skills.rs`: rooted `ShelvesController` at `pack/shelves`, wired `ActionBanner` to `ShelvesController` (legacy top-level shelf migration prompt) and `SkillsController` (skill link issues).
  - `apps/paiku-native/src/ui/connect.rs`: handled unbound pack state cleanly.
  - `apps/paiku-native/src/ui/pack_chooser.rs` & `mod.rs`: added non-blocking AppKit sheet `PackChooserController` (`beginSheet_completionHandler`) with `Choose Existing…`, `Use ~/Paiku`, and `Cancel`.
  - `apps/paiku-native/src/app.rs`: wired unbound launch → first-launch `Choose Pack Folder…` sheet, unified `apply_pack_folder` for first choose and `File → Change Pack Folder…` (with `canCreateDirectories = true`), added `shelvesCopyMigrateCmd:` / `shelvesAddMigrateToTerminal:`, updated `run_dev_folder_skills_smoke` for real `shelves/`, and added `PAIKU_DEV_SMOKE_PACK_ONBOARDING`.
  - `docs/pack-format.md`: documented additive version 1 `shelves/` layout, dual-read precedence, and Capture zip follow-up.
- Tests run:
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib`: 106 passed, 0 failed
  - `cargo test --manifest-path apps/paiku-native/Cargo.toml --bin paiku-native`: 33 passed, 0 failed
  - `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib store::tests`: 11 passed, 0 failed
- Known gaps vs acceptance: none (pending bundle + `paiku-qa` AC1–AC9 + launch smoke)
- Ready for: paiku-qa

### paiku-qa report

- Build under test: `dist/Paiku.app` (`CFBundleShortVersionString` `0.4.18`, `codesign --verify --deep --strict` OK, built with `./scripts/bundle-paiku-native.sh` + fresh `personal-os-mcp`)
- Requirements: `docs/superpowers/specs/2026-12-09-paiku-native-pack-shelves-skills-onboarding-requirements.md`
- Acceptance criteria: 9 passed / 9 total (AC1–AC9)
- Launch smoke: PASS — `ALIVE=yes`, `LOCK_SLOW=0`, `HEALTH={"notes":0,"ok":true}`, `PAIKU_HOME_EXISTS=no`, `PAIKU_JSON_EXISTS=no`, `ALIVE_ON_8787_BUSY=yes`, `CRASH=none` (isolated `HOME=/tmp/paiku-qa-home-launch`)
- Automated:
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib`: 106 passed, 0 failed
  - `cargo test --manifest-path apps/paiku-native/Cargo.toml --bin paiku-native`: 33 passed, 0 failed
  - `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib store::tests`: 11 passed, 0 failed
  - `PAIKU_DEV_SMOKE_PACK_ONBOARDING=1` (`HOME=/tmp/paiku-qa-home-onboarding`): `RESULT pass=true` (`AC1_chooser_no_silent_bind_ok=true`, `AC7_cancel_empty_state_ok=true`, `AC2_empty_pack_ok=true`, `AC3_ok=true`, `AC5_new_note_under_shelves_ok=true`, `AC4_legacy_shelves=["preferences"] banner=true copied=true`, `AC6_skills_banner=true copied=true`, `AC8_health_ok=true health="{\"notes\":1,\"ok\":true}"`, `ONBOARDING_CRASH=none`)
  - `PAIKU_DEV_SMOKE_FOLDER_SKILLS=1` (`HOME=/tmp/paiku-qa-home-skills`): `RESULT pass=true` (`AC1`–`AC7`, `AC9` all `true`, `shelves_tree=["preferences"]`, `SKILLS_CRASH=none`)
  - Bundled `./dist/Paiku.app/Contents/MacOS/personal-os-mcp` stdio MCP test on dual-read pack: `list_shelves` returned `["preferences","work"]`, `get_note("shelves/work/canon.md")` returned `note_canon`, `get_note("note_leg")` returned `preferences/legacy.md`.
- Manual checks:
  - Inspected screenshots `/tmp/paiku-dev-evidence/pack-onboarding/01-first-launch-chooser.png` .. `05-skills-collision.png`: non-blocking cream `Choose Pack Folder…` sheet over live TermView prompt (`Cancel`, `Use ~/Paiku`, `Choose Existing…`); unbound Skills/Shelves show `Choose a pack folder (File → Change Pack Folder…)`; real `shelves/` roots at `work` with MD preview (no virtual club root); legacy pack shows dual-read migration banner with `Copy command` (`✓ Copied command`) + `Add to Terminal`; Skills collision banner renders cleanly with `Copy command` (`✓ Copied command`).
- Regressions found: none
- paiku-pm parity needed?: yes — gate: PASS
- Verdict: PASS
- Next: ship

### paiku-pm parity gate

- Slice: Pack layout `shelves/` + `skills/` + first-launch pack picker (FR1–FR6; preserving folder-skills FR1–FR6)
- Features touched: `paiku-host` (`paiku_config.rs`, `store.rs`, `lib.rs`), `apps/desktop/src-tauri/src/store.rs`, `paiku-native` (`ui/pack_chooser.rs`, `ui/banner.rs`, `ui/file_tree.rs`, `ui/browse.rs`, `ui/shelves.rs`, `ui/skills.rs`, `ui/connect.rs`, `ui/mod.rs`, `app.rs`), `docs/pack-format.md`
- Checklist items verified:
  - App shell / nav: **Terminal | Shelves | Skills | MCP** intact, cream chrome, **File → Change Pack Folder…** (`canCreateDirectories = true`), **View → Open Pack Folder** handles unbound state cleanly
  - Host / pack: `ensure_pack_layout` creates `shelves/`, `skills/` (folder defaults), `_meta/`; `Store` + `personal-os-mcp` dual-read `shelves/` + legacy top-level (preferring `shelves/` on duplicate id); new notes write under `shelves/<shelf>/`; `resolve_pack_path` / `resolve_startup_pack` never silently bind `~/Paiku` or legacy paths; unbound startup serves `:8787/health` without creating disk packs
  - First-launch chooser: non-blocking `beginSheet_completionHandler` sheet with `Choose Existing…`, explicit `Use ~/Paiku`, `Cancel`; key monitor/focus guards keep sheet responsive without deadlocking TermView
  - Shelves: roots directly at `<pack>/shelves` (virtual club-root removed), empty-state for unbound vs empty `shelves/`, copyable migration banner (`Copy command` + `Add to Terminal`) when legacy top-level shelf dirs exist
  - Skills: folder skills `skills/<slug>/SKILL.md` + legacy flat dual-read, `ActionBanner` on link collisions, hidden when healthy, folder-skills smoke PASS
  - MCP / Connect: optional add-on copy preserved, handles unbound pack state cleanly
- Usability smoke (touched surfaces): [x] pass — `dist/Paiku.app` launch smoke (`LOCK_SLOW=0`, `:8787` health + busy contention), `PAIKU_DEV_SMOKE_PACK_ONBOARDING=1`, `PAIKU_DEV_SMOKE_FOLDER_SKILLS=1`, `personal-os-mcp` dual-read stdio check, and 5 visual screenshots verified
- UX checks: [x] single chrome  [x] no half-pane  [x] cream parity  [x] labels match (user-approved new `shelves/` root & first-launch chooser per requirements)
- Agent docs updated same turn (`AGENTS.md` / `docs/agent-kb/`): [x] yes (`AGENTS.md`, `docs/agent-kb/paiku-terminal.md`, `docs/pack-format.md`)
- Anti-regressions clear: [x] yes (no WKWebView, no dual chrome, no `apps/*/target`, Cursor/Grok auto-resume stays off, no silent overwrite of user skills/shelves or non-symlink collisions)
- Gaps / follow-ups: none (Capture browser UI writing under `shelves/` by default remains an out-of-scope follow-up in the requirements doc)
- Completion: drove to PASS without idle handoff? [x] yes
- Verdict: PASS
