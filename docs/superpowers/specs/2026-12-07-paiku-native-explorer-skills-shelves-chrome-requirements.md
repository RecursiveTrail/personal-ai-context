# Explorer-first Skills/Shelves + header chrome — Requirements

**Date:** 2026-12-07  
**Owner:** paiku-owner  
**Status:** Shipped in **0.4.4** (QA PASS + paiku-pm parity PASS)  
**Related:** Post-0.4.3 install feedback; `paiku-pm` inventory (nav, Shelves, Skills, Terminal tree/preview); prior Skills Link to… / Unlink; `docs/agent-kb/paiku-terminal.md`

### Owner decision (2026-12-07, no user ask)

- **P0:** Fix AC4 — Skills/Shelves `.md` click must show read-only preview (currently explorer lists files; empty-hint stays after click). Ship blocker for 0.4.4.
- **Then:** paiku-qa AC1–AC9 + paiku-pm usable PASS; bump/tag/release **0.4.4** DMG.
- **Not now:** rich MD editor, Link UI return, multi-arch CI.
- **Needs user decision?:** No.

## Problem

After installing 0.4.3, Skills still feels like a custom CRUD form: pill/grey buttons, editable title field, New/Save/Delete, and opaque **Link to… / Unlink** controls. Users expect a file-explorer + Markdown preview of the pack’s `skills/` (and shelves) folders, with editing done in the Terminal. The app header puts tabs before the workspace name and exposes a separate **Tree** nav toggle instead of an in-explorer collapse/expand. Manual skill linking is the wrong default — agents should pick up pack skills via automatic symlinks.

## Goals

- Skills and Shelves are **browse + preview** surfaces (explorer + MD preview), not in-app editors.
- Remove useless Skills chrome (heading, New/Save/Delete, Link/Unlink buttons, editable title).
- **Auto-install** pack skills into known agent skill directories via symlink (Claude, Cursor, and other supported agents) by default.
- Header: **selected workspace folder name first**, then `Terminal | Shelves | Skills | MCP`.
- Remove nav **Tree**; explorer gains **collapse / expand** (narrow rail ↔ normal width).
- Encourage create/edit/delete of notes and skills from the Terminal for now.

## Non-goals

- Full rich Markdown WYSIWYG editing in the preview pane.
- Bringing back WKWebView / React as the Paiku window.
- Redesigning Ghostty keyboard/tick behavior.
- Pack-format version bump (skills stay `<pack>/skills/*.md`; shelves stay pack notes on disk).
- Multi-arch release CI in this slice.
- Replacing Terminal’s panes/Ghostty with a different grid.

## Users & flows

1. Open **Skills** → see file explorer rooted at `<pack>/skills` → click a `.md` → Markdown preview (read-only). Edit the file from Terminal if needed.
2. Open **Shelves** → same explorer pattern rooted at the pack shelves / notes tree → click a note `.md` → read-only MD preview. Edit from Terminal.
3. On launch / pack change / skill file change: Paiku ensures pack skills are symlinked into default agent skill dirs (Claude, Cursor, …) without a manual Link picker.
4. On **Terminal**: workspace folder name is visible first in the chrome; file explorer is always available with collapse (thin) / expand (normal ~25% default width). No separate Tree tab.
5. Switch routes using tabs after the folder name: Terminal | Shelves | Skills | MCP.

## UX / parity

- Labels for tabs: **Terminal**, **Shelves**, **Skills**, **MCP** (drop **Tree**).
- Cream / themed chrome unchanged.
- Explorer: source-list style (`NSOutlineView` / existing file tree), not pill buttons.
- Preview: padded Markdown (or plain text fallback) — **read-only**.
- Match prior Paiku? **N** for Skills/Shelves chrome and Link UI — **user-approved redesign** (install feedback 2026-12-07). Explorer+preview pattern matches Terminal’s tree/preview spirit.
- Collapse control: obvious affordance on the explorer (e.g. chevron / Collapse / Expand); collapsed ≈ narrow rail; expanded ≈ prior normal explorer width (~25% of body when Terminal).

## Functional requirements

### FR1 — Header chrome

- Leftmost (after traffic lights area / leading chrome): **selected Terminal workspace folder basename** (or “No folder” / pack-aware placeholder when unset). Clear Open folder updates this name.
- Then tabs in order: **Terminal | Shelves | Skills | MCP**.
- **Remove Tree** from the nav bar.
- Do not show a redundant page title like “Skills” / “Shelves” above toolbars on those routes.

### FR2 — Explorer collapse / expand

- File explorer participates on Terminal (and is the primary list UI on Shelves/Skills).
- Provide **Collapse** and **Expand** (or a single toggle) on the explorer itself — not a top-nav Tree button.
- Collapsed: narrow width (icons/rail or minimal strip) so the term/preview gains space; must not ANR.
- Expanded: restore prior/normal width (default explorer ~25% on Terminal when expanded).
- Persist collapsed vs expanded preference under `~/.paiku/` with other terminal prefs if straightforward; otherwise session-stable is acceptable for v1 of this slice (document choice).

### FR3 — Skills = skills folder explorer + read-only preview

- Skills route shows explorer rooted at `<pack>/skills` (create dir if missing).
- Selecting a `.md` (or skill folder’s `SKILL.md` if present) loads **read-only** Markdown preview in the preview pane.
- **Remove:** New skill, Save, Delete, Link to…, Unlink, editable title `NSTextField`, pill/grey skill row buttons.
- No in-app skill body editor. Empty selection → short hint (“Select a skill markdown file”) or education copy in the preview pane only.

### FR4 — Shelves = pack notes explorer + read-only preview

- Shelves route uses the **same explorer + preview pattern**, rooted at the on-disk pack layout users already have (shelf folders / note `.md` files). Prefer browsing real files over the old dual NSTextView shelf/note lists + in-app editor.
- Selecting a note `.md` → read-only MD preview.
- **Remove** in-app title/shelf fields and Save/Delete/Create toolbars for this slice (create/edit via Terminal). Optional: keep a minimal empty-state explanation in the preview when nothing is selected (what shelves are) — education text only, not a form.
- Empty shelves (no notes) remaining hidden from pack *logical* shelf lists is unchanged at the host/pack layer; the file tree simply reflects what exists on disk.

### FR5 — Default agent skill installation (replace manual Link/Unlink)

- Remove user-facing **Link to… / Unlink** buttons.
- By default, Paiku **symlinks** each pack skill file into well-known agent skill directories when the pack loads / skills change / app becomes active (idempotent; do not overwrite non-symlink files).
- Initial target set (implement as a small registry; skip missing parents gracefully):
  - Claude Code user skills: `~/.claude/skills` (or current Claude Code convention if docs differ — verify at implement time).
  - Cursor user/project skills: prefer user-global Cursor skills dir if documented; also support project `.cursor/skills` when a Terminal workspace is open (symlink into workspace `.cursor/skills`).
  - Codex / Agents: `~/.agents/skills` when that convention exists.
- Record links in existing `~/.paiku/paiku.json` skill_links (or extend) so repair/idempotency stays possible.
- Surface a quiet status or Connect/MCP-adjacent one-liner is optional; **no** modal per skill. On failure (permission / non-symlink collision): log + non-blocking alert only if all targets fail.
- Manual “pick any folder” Link UI is out of this slice (can return later as advanced).

### FR6 — Terminal editing encouragement

- Preview is read-only everywhere this slice touches.
- Do not remove Terminal Open folder / Ghostty; that remains the edit surface.

## Performance requirements

- PR1: Expanding/collapsing explorer and switching Shelves/Skills must not ANR or deadlock Ghostty.
- PR2: Auto-symlink pass must be off the AppKit main-thread hot path (background or quick bounded work); large skill counts must not beachball launch.
- PR3: Tree listing still capped (~400) as today.

## Reliability / anti-regressions

- No WKWebView UI; no dual chrome; Ghostty owns term grid on Terminal.
- No `.expect` on recoverable bind/symlink failures.
- Capture `:8787` preferred; graceful fallback if busy.
- Open folder sheet remains non-blocking (`beginSheetModalForWindow`).
- Do not break multi-tab Terminal, preview Add ref / Copy location, or Capture sync.

## Technical constraints

- Touch: `apps/paiku-native` (chrome/nav, terminal explorer, shelves, skills, preview), `apps/paiku-host` (skill_links defaults / auto-link API).
- Pack format / MCP contract: **none** (files already on disk).
- Platforms: macOS native first.
- Reuse existing `file_tree` / preview / splitter where possible; Shelves/Skills should not invent a second tree stack.

## Acceptance criteria (for paiku-qa)

- [x] AC1 Header shows workspace folder basename **before** Terminal | Shelves | Skills | MCP; **Tree** tab absent.
- [x] AC2 Explorer Collapse makes it narrow; Expand restores usable width; works on Terminal without Ghostty half-pane/ANR.
- [x] AC3 Skills: explorer shows `<pack>/skills` files; no New/Save/Delete/Link/Unlink; no editable title field; no pill list.
- [x] AC4 Skills: click `.md` → read-only preview of contents.
- [x] AC5 Shelves: explorer + click note `.md` → read-only preview; no in-app note editor/toolbars from the old CRUD chrome.
- [x] AC6 After pack with skills loads, symlinks exist under at least one default agent dir (Claude or Cursor) pointing at pack skill files; re-run is idempotent.
- [x] AC7 Auto-link does not delete/overwrite a regular (non-symlink) file that collides; failure is non-fatal to launch.
- [x] AC8 Launch smoke ALIVE; `:8787` health (or fallback); no `lock_slow`.
- [x] AC9 Agent docs updated same turn (`AGENTS.md` / `docs/agent-kb/`) for nav + explorer-first Shelves/Skills + auto-link.

## Test plan sketch (for paiku-qa)

- Manual: install/build native → Open a workspace folder → confirm header name → Collapse/Expand explorer on Terminal.
- Manual: Skills route browse + preview; Shelves route browse + preview; attempt to type in preview (must be read-only).
- Manual: confirm default symlinks under `~/.claude/skills` and/or `.cursor/skills` after launch.
- Automated: host unit tests for idempotent auto-link + refuse overwrite of regular files; `cargo test -p paiku-host --lib`.
- Launch smoke as usual.

## Out of scope follow-ups

- In-preview “Open in Terminal” / `cd` + `$EDITOR` convenience actions.
- Advanced per-agent link management UI.
- Ghostty cell palette live theme (prior P1).
- Restoring Create note / New skill buttons later if users miss them.

## Handoff

- Next: **paiku-dev** implements against this doc  
- Then: **paiku-qa** verifies AC1–AC9 + launch smoke  
- **paiku-pm** parity gate required before done — PM must drive until **usable** PASS (header, explorer collapse, Shelves/Skills browse+preview, auto-link). No idle handoff. Manual Link/Unlink removal is intentional (user-approved).

### Open product defaults (implement unless user overrides)

| Agent | Default symlink directory |
|-------|---------------------------|
| Claude Code | `~/.claude/skills` |
| Cursor (workspace) | `<terminal-workspace>/.cursor/skills` when workspace set |
| Cursor (user) | `~/.cursor/skills` if that path is the product convention |
| Codex / Agents | `~/.agents/skills` |

If a path’s parent is missing, create it when safe; if a collision is a non-symlink file, skip that target.

### paiku-dev implementation note
- Requirements: this doc
- Changed:
  - `apps/paiku-host/src/skill_links.rs` + `lib.rs` — `auto_link_pack_skills` / `default_agent_skill_dirs` / `Host::auto_link_skills_to_agents`
  - `apps/paiku-native/src/ui/browse.rs` — shared explorer + read-only preview
  - `apps/paiku-native/src/ui/{skills,shelves}.rs` — browse-only surfaces
  - `apps/paiku-native/src/ui/{terminal,file_tree}.rs` + `app.rs` — folder-first nav, no Tree tab, Collapse/Expand, auto-link on launch
  - Agent docs: `AGENTS.md`, `docs/agent-kb/{overview,workflows,paiku-terminal}.md`
- Tests run: `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib skill_links` PASS; `cargo build` paiku-native OK
- Known gaps vs acceptance: visual QA pending (AC1–AC8 GUI)
- Ready for: paiku-qa

### paiku-dev implementation note (AC4 hotfix, 2026-12-07)
- Requirements: this doc (P0 AC4 only; owner: hand off, do not ship)
- Root cause: outline selection invoked the AppDelegate via `performSelector:withObject:` for **void** actions — undefined on ARM64, so Skills/Shelves selection often no-oped and left the empty hint. Route-dispatched `termOutlineSelect:` compounded fragility.
- Changed:
  - `apps/paiku-native/src/ui/file_tree.rs` — direct `msg_send!` to `skillsOutlineSelect:` / `shelvesOutlineSelect:` / `termOutlineSelect:` (no `performSelector`)
  - `apps/paiku-native/src/ui/browse.rs` — wire dedicated select selector; open any selected file; raise preview above empty hint
  - `apps/paiku-native/src/ui/{skills,shelves}.rs` — wire `skillsOutlineSelect:` / `shelvesOutlineSelect:`
- Tests run:
  - `cargo build --manifest-path apps/paiku-native/Cargo.toml --release` OK (`CARGO_TARGET_DIR=$TMPDIR/paiku-native-target`)
  - Install `/tmp/PaikuDev.app` + `codesign --force --deep --sign -`; launch via Terminal; `:8787` health 200
  - Manual AX/CG smoke: Skills select `writing-skills-guideline.md` → preview body; Shelves select `.md` → preview body
  - Proof: `/tmp/paiku-ac4-skills-preview.png`, `/tmp/paiku-ac4-shelves-preview.png`
- Known gaps vs acceptance: AC1–AC3/AC5–AC9 full QA still required; did not bump version / release / edit AGENTS.md this hotfix
- Proposed docs (await yes): none required for the fix itself; optional note in `docs/agent-kb/paiku-terminal.md` that outline actions must use direct `msg_send!` (never `performSelector` for void targets)
- Ready for: paiku-qa

### paiku-qa report (prior — superseded)
- Build under test: `/tmp/PaikuDev.app` (`CFBundleShortVersionString` 0.4.3-dev, `dev.paiku.native.debug`), binary sha256 `f5d7ff40e1f4fd1fb42781ad369f23e2da85348aa0cdce75a47a9289484002d2`, PID 54641 (Terminal.app launch); workspace HEAD `725123f` (unreleased native AC4 hotfix tree)
- Acceptance criteria: **8 passed / 9 total** (AC2 FAIL — Terminal Collapse missing under hidden toolbar)
- Verdict: **FAIL** → returned to paiku-dev (AC2)
- Ready for paiku-pm?: **no**

### paiku-qa report (AC2 re-verify, 2026-12-07)
- Build under test: `/tmp/PaikuDev.app` (`CFBundleShortVersionString` 0.4.3-dev, `dev.paiku.native.debug`), binary sha256 `50d49e84193a9ff11357bb1c6e6a524303ce746cf77a511806a4a0f4ea74ab63`, PID 63209 (running `/tmp/PaikuDev.app/Contents/MacOS/Paiku`)
- Requirements: this doc
- Acceptance criteria: **9 passed / 9 total**
- Launch smoke: **PASS** — ALIVE; `sample` lock_slow=0; `curl http://127.0.0.1:8787/health` → `{"ok":true}` HTTP 200
- Automated: prior host `skill_links` 4/4 PASS still stands (AC6/AC7); not re-run this turn
- Manual checks:
  - **AC1 PASS** — stands (prior evidence); header still `personal-os` then `Terminal | Shelves | Skills | MCP` in AC2 screenshots
  - **AC2 PASS** — Terminal Collapse visible on root; AX `Collapse explorer` → outline width **322 → 114 → 322**; labels Collapse↔Expand↔Collapse; Ghostty pane intact; no ANR. Evidence: `/tmp/paiku-qa-ac2-terminal-expanded.png`, `/tmp/paiku-qa-ac2-terminal-collapsed.png`, `/tmp/paiku-qa-ac2-terminal-restored.png`, `/tmp/paiku-qa-ac2-term-collapse.txt`, `/tmp/paiku-qa-ac2-ax-buttons.txt` (dev proofs also match: `/tmp/paiku-dev-ac2-terminal-*.png`)
  - **AC3 PASS** — stands; Skills still no New/Save/Delete/Link/Unlink in AX button scan
  - **AC4 PASS** (spot-check) — select `writing-skills-guideline.md` → AXTextArea preview body (frontmatter + skill text); empty hint cleared. Evidence: `/tmp/paiku-qa-ac4-skills.png`
  - **AC5–AC7 PASS** — stand from prior QA (not re-exercised this turn beyond AC4/AC8)
  - **AC8 PASS** — launch smoke above (post AC2 toggle + Skills select still ALIVE / health 200 / lock_slow=0)
  - **AC9 PASS** — stands; `AGENTS.md` + `docs/agent-kb/paiku-terminal.md` still document folder-first nav, Collapse/Expand, explorer-first Shelves/Skills, auto-symlink
- Regressions found: **none** (prior Terminal Collapse FAIL cleared by `btn_tree` on Terminal root)
- Note: Terminal collapsed outline width ~114px (vs Shelves ~44px prior) — still clearly narrow vs ~25% expanded; meets AC2
- paiku-pm parity needed?: **yes** — gate: **pending** (QA PASS; PM must finish usable parity before ship 0.4.4)
- Verdict: **PASS**
- Next: hand to **paiku-pm** to finish parity gate (do not ship from QA)
- Ready for paiku-pm?: **yes**

### paiku-pm parity gate (2026-12-07)
- Slice: Explorer-first Skills/Shelves + header chrome + auto-link + AC4/AC2 hotfixes
- Features touched: folder-first nav (no Tree); explorer Collapse/Expand (Terminal/Skills/Shelves); Shelves/Skills browse + read-only preview; pack skill auto-symlink; outline `msg_send!` select fix; Terminal Collapse on root
- Checklist items verified: AC1–AC9 (qa PASS); nav Terminal|Shelves|Skills|MCP; Terminal collapse 322→114→322; Skills/Shelves preview; auto-link under `~/.claude/skills` + `~/.cursor/skills`; launch `:8787` health 200
- Usability smoke (touched surfaces): [x] pass — screenshots `/tmp/paiku-qa-ac1-header.png`, `/tmp/paiku-qa-ac2-terminal-*.png`, `/tmp/paiku-qa-ac4-skills.png`, `/tmp/paiku-qa-ac5-shelves*.png`; live health + symlinks spot-checked
- UX checks: [x] single chrome  [x] no half-pane  [x] cream parity  [x] labels match (Tree removed + no Skills CRUD — user-approved)
- Agent docs updated same turn (`AGENTS.md` / `docs/agent-kb/`): [x] yes
- Anti-regressions clear: [x] yes
- Gaps / follow-ups: none (out-of-scope: rich MD editor, Link UI return, multi-arch CI — already non-goals)
- Completion: drove to PASS without idle handoff? [x] yes
- Verdict: **PASS**
- Ready to ship 0.4.4?: **yes** (release owns bump/tag/DMG; PM does not ship)

### paiku-dev implementation note (AC2 Terminal Collapse, 2026-12-07)
- Requirements: this doc (AC2 only; owner/QA: hand off, do not ship)
- Root cause confirmed: `btn_tree` was `toolbar.addSubview(...)` while `relayout` keeps `toolbar.setHidden(true)` — AppKit hides all descendants, so Collapse never appeared on Terminal despite `btn_tree.setHidden(false)`.
- Changed:
  - `apps/paiku-native/src/ui/terminal.rs` — add `btn_tree` to Terminal `root` (header-adjacent, same pattern as `browse.rs`); remove from hidden `toolbar`
- Tests run:
  - `cargo build --manifest-path apps/paiku-native/Cargo.toml --release` OK (`CARGO_TARGET_DIR=$TMPDIR/paiku-native-target`)
  - Install `/tmp/PaikuDev.app` (`CFBundleExecutable` Paiku) + `codesign --force --deep --sign -`; launch via Terminal.app; `:8787` health 200; `sample` lock_slow=0
  - AX: Terminal has `Collapse explorer` → press → `Expand explorer` → press → `Collapse explorer`; explorer width ~322 → narrow rail → ~322
  - Proof: `/tmp/paiku-dev-ac2-terminal-expanded.png`, `/tmp/paiku-dev-ac2-terminal-collapsed.png`, `/tmp/paiku-dev-ac2-terminal-restored.png`, `/tmp/paiku-dev-ac2-term-collapse.txt`, `/tmp/paiku-dev-ac2-ax-buttons.txt`
- Known gaps vs acceptance: AC2 visual/AX re-verify by paiku-qa; did not bump version / release / edit AGENTS.md this hotfix
- Ready for: paiku-qa
