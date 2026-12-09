# Paiku polish, restore reliability, MD preview, bundled skills — Requirements

**Date:** 2026-12-09  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.17** (2026-12-09) — paiku-pm parity gate PASS  
**Related:** `paiku-pm` inventory; [`paiku-terminal.md`](../../agent-kb/paiku-terminal.md); agent restore [`2026-12-08-paiku-native-agent-restore-requirements.md`](2026-12-08-paiku-native-agent-restore-requirements.md); ⌘P [`2026-12-08-paiku-native-cmd-p-quick-open-requirements.md`](2026-12-08-paiku-native-cmd-p-quick-open-requirements.md); explorer Shelves/Skills [`2026-12-07-paiku-native-explorer-skills-shelves-chrome-requirements.md`](2026-12-07-paiku-native-explorer-skills-shelves-chrome-requirements.md)  
**Target release:** **0.4.17** (ship P0+P1+P2 together if stable; slip only FR8 to 0.4.18 if needed — never block P0)  
**Product decisions (locked 2026-12-09):** FR7 **Option A** (active-line select/delete/click). Prefer correctness over novelty; no Option B. Parallel agents OK if file ownership split below.

## Problem

Several daily-friction gaps remain after **0.4.16**: Quick Open may feel unbounded vs the opened Terminal folder; quit→relaunch agent restore is not reliably injecting the resume command once the Terminal is ready; Shelves shows the pack `skills/` tree (duplicate of Skills); Shelves/Skills open `.md` as raw/gutter code instead of Markdown preview; GitHub Release install snippets that pin a version 404; TermView shows a `libghostty-vt` engine brand in the chrome; TermView lacks select→delete / click-to-edit convenience; and new packs lack first-party helper skills (`p-writing-skill`, `p-helper`, `p-feature-skill`).

## Goals

- ⌘P indexes **only** the active Terminal workspace folder (Open Terminal Folder root).
- Quit saves last live session; relaunch restores layout and, when auto-resume is on, injects the correct agent **resume command once** after the Terminal shell is ready.
- Shelves explorer shows shelf/note pack content — **not** `skills/`.
- Opening `.md` / `.markdown` / `.mdx` in Shelves or Skills uses the same **Markdown preview** path as Terminal.
- Release Install commands always use **unpinned** `…/main/scripts/install-*.sh|ps1` (latest); no version pin in the public Install block.
- Remove user-facing `libghostty-vt` branding from the Terminal chrome (bottom-right / status label).
- TermView: select a run of text, delete it in one action; click to place caret and type (**FR7 Option A locked**).
- Ship three **default pack skills** with Paiku: `p-writing-skill`, `p-helper`, `p-feature-skill` (seed into `~/Paiku/skills` / pack `skills/` on ensure, auto-symlink like other pack skills).

## Non-goals

- Restoring VT scrollback buffer / live process memory as a document.
- Editing arbitrary scrollback history as a freeform text editor (**Option B rejected**).
- Reintroducing GhosttyKit Metal / WKWebView / dual chrome.
- Full Shelves/Skills in-app CRUD chrome (explorer + preview remains).
- Cloud sync, accounts, embeddings.
- Pinning install by version in release notes (optional advanced pin may stay in script comments only, not the Install block).
- Renaming pipeline skills `paiku-*` or changing MCP protocol.

## Users & flows

1. **Quick Open:** Open Terminal Folder → ⌘P → results are files under that folder only (ignores still apply).
2. **Restore:** Work in agent tabs → Quit Paiku → Relaunch → Terminal loads → with `autoResumeAgentSessions` on, each tab with a captured session gets one resume inject (`claude --resume` / `codex resume` / `cursor-agent --resume`). Pref off → layout only.
3. **Shelves:** Open Shelves → see shelves/notes; no top-level `skills` folder. Skills tab still shows pack `skills/`.
4. **Preview:** Click a `.md` note or `SKILL.md` → rendered Markdown preview (not raw dump with only syntect gutters).
5. **Install:** Copy Install from Release notes → curl|bash succeeds against latest release (no 404 from pinned tag).
6. **Chrome:** Terminal pane has no engine brand label in the corner.
7. **Editing:** In Terminal, drag-select text → Delete/Backspace removes selection in one gesture; click then type at that insert point (per FR7).
8. **Default skills:** Fresh or ensured pack contains the three `p-*` skills; Skills tab lists them; agents can invoke them after auto-symlink.

## UX / parity

- Cream chrome; nav **Terminal | Shelves | Skills | MCP** unchanged.
- Match prior Paiku for restore semantics (shipped 0.4.12 design) — this slice is **reliability + mental-model alignment**, not a redesign.
- Shelves excluding `skills/` is a **user-approved product fix** (Skills owns that tree).
- MD preview-first for browse mirrors Terminal preview-first (parity).
- Removing engine branding is **user-approved**; keep debug logging / `backend_name()` for QA/devs only (stderr or hidden).
- Default skills are **new** first-party content — owner-approved novelty; names `p-*` as specified.

## paiku-pm user stories (acceptance-oriented)

| ID | Priority | Story | Done when |
|----|----------|-------|-----------|
| US1 | P0 | As a coder, I ⌘P only within the folder I opened for Terminal so I am not flooded with unrelated paths. | Quick Open index root === Terminal workspace root; empty workspace → empty-state (existing). |
| US2 | P0 | As an agent user, when I quit with sessions open and relaunch, Paiku restores my tabs and runs the resume command once Terminal is ready. | Quit writes session; relaunch layout OK; pref-on → one inject per tab+session after shell ready; pref-off → no inject. |
| US3 | P0 | As a note taker, Shelves does not show the skills folder. | Pack tree under Shelves omits `skills` (and does not list skill bodies as shelf notes). |
| US4 | P0 | As a reader, Shelves/Skills `.md` opens as Markdown preview. | `set_markdown_preview` (or equivalent) for md extensions; non-md keeps gutter+syntect. |
| US5 | P0 | As an installer, Release Install curl does not 404. | Docs + release template Install block unpinned; checklist forbids `PAIKU_VERSION=…` in the public Install snippet. |
| US6 | P0 | As a user, I do not see libghostty-vt branding in the Terminal UI. | No bottom-right/status brand string in product chrome; pane still fills. |
| US7 | P1 | As a Terminal user, I can select text, delete the selection at once, click elsewhere in the input, and type. | See FR7; QA smoke with pointer + Delete + type. |
| US8 | P2 | As a new Paiku user, I get `p-writing-skill`, `p-helper`, and `p-feature-skill` in the pack without manual copy. | Skills seeded on pack ensure; visible in Skills; auto-symlink targets updated. |
| US9 | P2 | As a feature builder, `p-feature-skill` scaffolds a feature skill + co-located kb (research, decisions, status) and points me at owner→dev→qa→pm flow. | Skill body + template dirs documented; invoke instructions clear for Cursor/Antigravity. |

## Functional requirements

### FR1 — ⌘P scoped to Terminal folder (P0)

- Quick Open **must** call `index_workspace_files` only with the current Terminal workspace root (same root as the Terminal file tree / Open Terminal Folder).
- Must not index `~/Paiku` pack, home, or other folders when a Terminal folder is selected.
- No workspace → keep existing empty-state panel (menu still enabled).
- Caps/ignores unchanged (`.git` / `node_modules` / `target` / peers; ~2000 / ~50).

### FR2 — Last-session restore + resume inject (P0)

User mental model (required behavior):

1. On app quit / willTerminate: persist the **last unclosed** session (tabs, cwd, workspace, agent ids, previews) to `~/.paiku/session.json` (and previous-session swap as today).
2. On relaunch: restore layout into Terminal once UI/host are up.
3. When Terminal tab shell is **ready** and `autoResumeAgentSessions` is **true**: inject the matching restore/resume command **once** per tab+session (`claude --resume <id>` / `codex resume <id>` / `cursor-agent --resume <id>`).
4. Pref **false**: layout restore only — no inject.
5. ⌘⇧O follows the same pref after layout apply.

Reliability fixes in scope:

- Diagnose why restore “does not work” today (missing hooks, shell-ready race, inject path broken on TermView-only, session id not bound to tab, menu/prefs off, etc.) and fix the live path end-to-end.
- If hooks were never installed, surface a clear one-time hint (non-blocking) to run **Paiku → Install Agent Hooks…** — do not silently claim resume succeeded.
- Do not re-inject on every focus flip.

### FR3 — Shelves hides `skills/` (P0)

- Shelves explorer root remains the pack path **or** a shelves-oriented view, but the tree **must not show** the top-level `skills` directory (filter at list time).
- Skills route continues to root at pack `skills/`.
- Do not delete files; filter UI only.

### FR4 — Shelves/Skills Markdown preview (P0)

- In `ui/browse.rs` `open_file` (and Terminal if any regression): for `*.md` / `*.markdown` / `*.mdx`, call **Markdown preview** (`set_markdown_preview` / same helper Terminal uses), not `set_code_preview` alone.
- Non-Markdown text keeps gutter + syntect.
- Prefs editor theme still applies.

### FR5 — Release Install unpinned (P0)

- Canonical Install block (development.md, release checklist, any release-body generator / last-release paste instructions) **must** be the unpinned `main` script URLs only — no `PAIKU_VERSION=…` prefix in that block.
- Script may still support optional `PAIKU_VERSION` for advanced users (comments only).
- When cutting the next GitHub Release, paste the unpinned block; verify HTTP 200 for the install script URL and that the script resolves `/releases/latest` successfully.

### FR6 — Remove libghostty-vt UI branding (P0)

- Remove or blank the Terminal bottom-right / status label that shows `libghostty-vt + AppKit` (or similar) to end users.
- Keep internal `backend_name()` for tests/logs; optional quiet stderr on engine select is OK.
- Failures may still show a short “Terminal unavailable …” reason — not a permanent brand badge.

### FR7 — TermView select / delete / click-type (P1) — **Option A locked**

- Mouse drag selects a contiguous cell range on the TermView grid; selection is visible.
- **Delete** / **Backspace** with a non-empty selection: clear the selection and send the appropriate number of backspaces / delete sequence to the PTY so the shell removes that run when it lies on the **active input line**; if selection is only in scrollback/history, Copy remains primary — Delete clears the highlight without fabricating history edits.
- **Click** sets the TermView focus and, when clicking on the **active input line**, moves the shell caret via synthesized arrow/CSI moves when reasonably estimable; click in scrollback only clears/moves selection / focuses — does not rewrite history.
- Typing with a selection replaces selection (delete selection then send typed bytes) on the active line.
- **Do not** implement Option B (scrollback-as-editor).

### FR8 — Default bundled skills (P2)

Seed into pack `skills/` on `ensure_pack_layout` / first launch (idempotent: do not overwrite user-edited skill bodies if a marker/version file says customized; first install copies templates):

| Skill id | Role |
|----------|------|
| `p-writing-skill` | Rename/port of existing writing-skills guideline — how to write short, one-job agent skills. |
| `p-helper` | Save/retrieve knowledge via Personal OS MCP; create skills, shelves, notes; retrieve relevant info for the user. |
| `p-feature-skill` | When invoked, scaffolds a **feature-specific** skill package: skill file + co-located `kb/` (research on where the feature fits, decisions logged while building, status/progress). Instructs the agent to use **paiku-pm** user stories first, then hand off to **paiku-dev** + **paiku-qa** (Cursor or Antigravity). |

- Auto-symlink via existing `auto_link_pack_skills`.
- Templates live in-repo (e.g. `apps/paiku-native/resources/default-skills/` or `fixtures/…`) and are copied into the user pack.
- Pack format: still version 1 Markdown skills folders — no pack-core breaking change unless manifest listing is required (prefer plain folders).

## Performance requirements

- PR1 Launch interactive; restore inject only after shell ready (no typing into dead PTY).
- PR2 ⌘P re-index stays within existing caps; main thread not blocked on huge trees (reuse host indexer).
- PR3 TermView selection hit-testing must not stall Ghostty/vt tick or cause half-pane / blank tab regressions.
- PR4 Skill seeding is cheap (few small Markdown files); no network.

## Reliability / anti-regressions

- No WKWebView UI; no dual chrome; no half-pane; TermView remains sole product engine.
- No `.expect` on recoverable launch/bind.
- Capture `:8787` preferred; graceful fallback.
- Do not break: multi-tab last-tab recreate, always-forward typing, preview tabs, agent hooks install, prefs themes, MCP copy feedback.
- Do not silently stub restore as done without inject evidence when pref on + session id present.

## Technical constraints

- Touch: `apps/paiku-native` (quick_open, terminal status, browse preview, shelves filter, term_view selection, menus/release docs), `apps/paiku-host` (pack ensure / skill seed, session/resume if needed), `docs/development.md` / release checklist, optional `CHANGELOG`.
- Pack format / MCP: no breaking change; new default skill files only.
- Platforms: macOS native first.

## Acceptance criteria (for paiku-qa)

- [x] AC1 ⌘P with an opened Terminal folder lists only paths under that folder (spot-check nested file; pack-only paths absent).
- [x] AC2 Quit with agent session id on a tab + auto-resume on → relaunch → exactly one resume command appears in that tab after shell ready (log or screen).
- [x] AC3 Auto-resume off → relaunch restores layout; no resume inject.
- [x] AC4 Shelves tree has no top-level `skills` entry while Skills tab still lists skills.
- [x] AC5 Opening `SKILL.md` / shelf `.md` shows Markdown preview (headings/structure), not raw-only code gutter dump.
- [x] AC6 Install block in docs/release template has no `PAIKU_VERSION=`; curl of install script URL returns 200; script uses `/releases/latest` by default.
- [x] AC7 Terminal UI shows no persistent `libghostty-vt` brand/status badge.
- [x] AC8 (P1) Select text → Delete removes selection per FR7 Option A; click+type works on active line smoke.
- [x] AC9 (P2) Fresh pack (or ensured empty skills) contains `p-writing-skill`, `p-helper`, `p-feature-skill`; Skills lists them.
- [x] AC10 Launch smoke: no ANR / lock_slow; pane fills; typing still works after preview.

## Test plan sketch (for paiku-qa)

- Automated: `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib` (indexer root; skill seed idempotent; shelves filter helper if host-side); native unit tests for md extension → markdown preview branch; term_view selection if testable.
- Manual: `/Applications` or `dist/Paiku.app` @ build under test; US1–US7 smokes; restore with hooks installed; screenshot Shelves vs Skills; Release notes Install dry-run.
- Regressions: blank tab, always-forward keys, ⌘T/⌘W last tab, scrollback wheel.

## Out of scope follow-ups

- Option B freeform scrollback editing.
- Additional default skills beyond the three named.
- Linux/Windows ports of native chrome.
- Changing agent resume CLI flags.

## Slice plan (for pipeline)

| Slice | Contents | File ownership (parallel-safe) | Next role |
|-------|----------|--------------------------------|-----------|
| **0.4.17-A P0** | FR1–FR6 | `quick_open`, shelves filter, `browse` MD preview, Terminal status brand, session/resume inject, `docs/development.md` Install block | paiku-dev → paiku-qa → paiku-pm |
| **0.4.17-B P1** | FR7 Option A | `term_view.rs` (+ minimal key-forward hooks only if required) | paiku-dev → paiku-qa → paiku-pm |
| **0.4.17-C P2** | FR8 default skills | `paiku-host` ensure/seed + new `resources/default-skills/**` only | paiku-dev → paiku-qa → paiku-pm |

**Parallel rule:** A vs B+C may run concurrently; **one** `npm run build:paiku-native` / Paiku.app launch at a time (shared `~/.paiku` + `:8787`). Prefer separate `CARGO_TARGET_DIR` per agent if both compile.

## Handoff

- **Ready for paiku-dev** (Option A locked). Invoke **paiku-dev** on this path for slices A, B, and C (parallel OK per ownership table).
- After implementation notes: Invoke **paiku-qa** with the same path + AC1–AC10 + launch smoke.
- **paiku-pm** parity gate required (Terminal, Shelves, Skills, menus/docs) — PM drives to usable PASS; update `AGENTS.md` + `docs/agent-kb/` same turn on ship.

### Decisions log

- **2026-12-09:** User chose FR7 **Option A**. Owner authorized multitask agents; stay bug-free; product direction = parity + reliability over novelty.
- **2026-12-09 (coord, no user wait):** Owner drives pipeline end-to-end — both paiku-dev slices Ready → invoke paiku-qa + paiku-pm immediately. Do not park for user pings.
- **Shelves `_meta`:** Hide top-level `_meta/` in Shelves explorer alongside `skills/` (pack internals, not notes). Same filter mechanism; Skills tab unchanged.
- **Release notes 0.4.16 pin/404:** Do not rewrite historical release body unless easy; **must** paste unpinned Install block from `docs/development.md` when cutting **0.4.17**. Optional follow-up: edit 0.4.16 notes to remove `PAIKU_VERSION` / wrong owner.
- **AC2 real agent:** Pref-on inject smoke with fixture session id is sufficient for QA PASS; live `cursor-agent` resume is preferred evidence if PATH allows — not a P0 blocker if inject log proves once-only.
### paiku-dev implementation note (slices B + C — FR7 Option A, FR8)

- Requirements: `docs/superpowers/specs/2026-12-09-paiku-native-polish-restore-skills-requirements.md`
- Changed:
  - `apps/paiku-native/src/term_view.rs` — FR7 Option A, TermView-local only (no `ui/terminal.rs` / `app.rs` / key-monitor changes). `mouseDown`/`mouseDragged`/`mouseUp` → viewport-cell stream selection painted as a bg highlight (`mix(bg, fg, 0.32)`). Pure helpers `plan_selection_edit` / `plan_click_caret` (unit-tested): selection on the **cursor row** of the live primary screen (viewport pinned, cursor visible, not alt-screen) → caret moves to selection end via `ESC[C`/`ESC[D`, then one DEL (`0x7f`) per char (wide glyphs = 1). Input end = contiguous glyph run from the caret, trailing spaces trimmed, stops at never-written cells (right prompts excluded). Delete/Backspace with selection on the active line → send that; scrollback / other-row / alt-screen selection → Delete only clears the highlight (no PTY write). Printable typing (and ⌘V paste) with an active-line selection → delete prefix + text; other keys clear the selection and pass through. Plain click (no drag, single click) on the active line → arrow moves to the clicked cell (clamped to input end); click elsewhere → focus + clear selection only. ⌘C copies selection text (`paiku_host::clipboard::write_text`). Selection clears on wheel/PageUp/Down scroll, re-pin from history, grid resize, tab switch, and when output grows scrollback. New `VtTerminalApi::alt_screen()` (libghostty-vt `ACTIVE_SCREEN`; vt100 `alternate_screen()`). All new AppKit entry points wrapped in `catch_unwind`; grid access via `try_borrow`.
  - `apps/paiku-host/src/skills.rs` — FR8 `DEFAULT_SKILLS` (`p-writing-skill`, `p-helper`, `p-feature-skill`) embedded via `include_str!`; `seed_default_skills()` called from `ensure_skills_dir()` (non-fatal). Writes flat `skills/<slug>.md` (Paiku frontmatter + agent `name`/`description` keys; title = slug) only when the file is absent; records offered slugs+version in `<pack>/_meta/default-skills.json` so user edits are never overwritten and deleted defaults are not re-created. Replaces the old `writing-skills-guideline` seed for new packs (existing files untouched).
  - `apps/paiku-host/src/lib.rs` — `ensure_pack_layout` also seeds skills (first launch / pack switch); errors logged, never fatal.
  - `apps/paiku-host/src/skill_links.rs` — auto-link test counts updated for 3 defaults (no behavior change; `auto_link_pack_skills` picks the new skills up via `list_skills`).
  - New `apps/paiku-host/resources/default-skills/{p-writing-skill,p-helper,p-feature-skill}.md`.
- Tests run:
  - `CARGO_TARGET_DIR=$TMPDIR/paiku-native-target-p12 cargo test --manifest-path apps/paiku-host/Cargo.toml --lib` → **98 passed, 0 failed** (new: `bootstrap_seeds_default_p_skills`, `default_seed_is_idempotent_and_keeps_user_edits`, `deleted_default_is_not_reseeded`, `existing_file_with_default_slug_is_not_overwritten`, `corrupt_marker_falls_back_to_skip_if_exists`, `ensure_pack_layout_seeds_default_skills`).
  - `cargo test --manifest-path apps/paiku-native/Cargo.toml` → **30 passed, 0 failed** (new `fr7_*` incl. `fr7_native_active_line_edits_match_bridge` on real libghostty-vt: DEL counts, caret clamp, right-prompt exclusion, alt-screen read-only).
  - `cargo check --manifest-path apps/paiku-native/Cargo.toml` → OK (no new warnings).
  - Not launched Paiku.app (left `:8787` / `~/.paiku` free for slice A smoke).
- Known gaps vs acceptance:
  - FR7 is single-row only: wrapped input spanning rows or a selection across rows is treated as read-only (Delete clears highlight). Caret estimate assumes a readline/zle-style editor where arrows move one char and extra backspaces at input start are no-ops; trailing typed spaces after the caret are not counted as input.
  - No double-click word select, no drag auto-scroll, no mouse reporting to TUI apps (out of scope).
  - Default skills are flat pack files (same as all pack skills), so agent loaders that require `<name>/SKILL.md` directories see the symlinked `.md` the same way existing pack skills are linked today. Editing a default skill through Paiku/MCP upsert drops the extra `name`/`description` keys (pack parser ignores them).
  - `<pack>/_meta/` is created for packs that lacked it; slice A's Shelves filter may want to hide `_meta` alongside `skills`.
  - Dev smoke defaults in `app.rs` still point at `skills/writing-skills-guideline.md` (env-overridable; not touched — slice A owns `app.rs`).
- QA smoke for AC8: in a zsh/bash tab type `echo hello world`, drag over `world` → Delete → line reads `echo hello `; drag over `hello` → type `bye` → `echo bye `; click on `echo` → type `x` inserts there; scroll up, select history → Delete only clears highlight; ⌘C copies; wheel scroll / typing / blank-tab still OK. AC9: fresh pack (or delete `_meta/default-skills.json` + the three files) → Skills lists `p-feature-skill`, `p-helper`, `p-writing-skill`; `~/.claude/skills/p-helper.md` symlink after auto-link.
- Ready for: paiku-qa

### paiku-dev implementation note (slice A — FR1–FR6)

- Requirements: `docs/superpowers/specs/2026-12-09-paiku-native-polish-restore-skills-requirements.md`
- **FR2 root cause (diagnosed on this Mac):** `~/.claude/settings.json`, `~/.codex/hooks.json`, `~/.cursor/hooks.json` all carry the Paiku hook entry pointing at `~/.paiku/hooks/paiku-record-session.sh`, but that script and every `~/.paiku/*-hook-sessions.json` were **missing** (`~/.paiku` had been reset at 08:41). Hooks fired into nothing → no session ids → `session.json` tabs had `agentSessionId: null` → nothing to resume. Secondary causes: resume inject fired on a fixed 450 ms timer and `inject_text` errors were dropped (lost forever if the PTY was not up); quit/updater did not sync the latest hook ids before saving; updater exits via `process::exit` (no `applicationWillTerminate`) and the post-update restart snapshot replaced tabs with **new UUIDs and no agent ids**; `which` under a Finder-launched app only sees `/usr/bin:/bin:…`, so Install Agent Hooks skips `~/.local/bin` / Homebrew CLIs.
- Changed:
  - `apps/paiku-host/src/agent_hooks.rs` — `hook_configs_installed_at`, `ensure_agent_hooks_healthy[_at]` (rewrite missing/stale capture script only when configs reference it; never creates hooks for non-installers), one-time hint `should_show_install_hint_at` / `mark_install_hint_shown_at` / `take_install_hint` (marker `~/.paiku/agent-hooks-hint-shown`), `fallback_bin_dirs` + `find_binary_in_dirs` used by `which_on_path`.
  - `apps/paiku-host/src/workspace_fs.rs` — FR1: `index_workspace_files` no longer walks symlinked dirs whose canonical path leaves the root (pack-linked `.cursor/skills/*`, cycles; visited set). FR3: `SHELVES_HIDDEN_DIRS = ["skills"]` + `hide_top_level_dirs` (dirs only, case-insensitive).
  - `apps/paiku-native/src/pty_term.rs` — per-PTY `last_output_ms`; `shell_ready(id, quiet)` / `age(id)`.
  - `apps/paiku-native/src/ui/terminal.rs` — `drain_pending_resumes` injects only when the tab's shell has printed output and been quiet ≥300 ms (fallback: PTY age ≥8 s); not-ready → requeue + re-drain; no PTY → keep queued until activation (dropped if the tab was closed); inject failure → requeue. Still once per `tabId:sessionId` (`resumed_agent_keys`); pref off clears queue. Appends `/tmp/paiku-dev-evidence/agent-restore/resume-inject.log` (one line per inject) for AC2 counting. FR6: removed the `libghostty-vt + AppKit` status badge + `is_engine` styling; engine name logged via `term_view.backend_name()`; status label = errors/hints only (`show_hint` / `clear_hint`). FR4 parity: `preview_file` uses shared `set_text_file_preview`.
  - `apps/paiku-native/src/app.rs` — bootstrap calls `ensure_agent_hooks_healthy()`; one-time non-blocking hint in the Terminal status label when configs were never installed and auto-resume is on (auto-clears after 20 s / on Install Agent Hooks); `applicationWillTerminate` and the updater exit path run `sync_hooks_from_disk()` + `save_session()`; browse dev smoke now asserts `.md` → Markdown mode.
  - `apps/paiku-native/src/state.rs` — post-update restart snapshot is ignored when `session.json` has tabs (keeps tab ids + agent ids); restart fallback workspace = session/prefs Terminal folder, never first tab cwd (FR1: ⌘P could index `$HOME`).
  - `apps/paiku-native/src/ui/preview_text.rs` — `is_markdown_path`, `set_text_file_preview`; markdown preview fits the text view to the scroll viewport (a prior wide code preview no longer blocks wrapping).
  - `apps/paiku-native/src/ui/browse.rs` / `ui/file_tree.rs` / `ui/shelves.rs` — FR4 `open_file` → `set_text_file_preview`; FR3 `set_hidden_top_level(SHELVES_HIDDEN_DIRS)` on Shelves only (Skills unchanged).
  - `docs/development.md` — FR5: release Install block wrapped in `release-install-block` markers, fenced commands, explicit "verbatim, no `PAIKU_VERSION=`, no owner change, verify HTTP 200" rule. `scripts/test_paiku_release_asset.py` — `test_release_install_block_is_unpinned`.
  - `CHANGELOG.md` — `[Unreleased]` bullets for FR1–FR6 only.
- Tests run (`CARGO_TARGET_DIR=$TMPDIR/paiku-native-target-p0`, `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`):
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib` → **98 passed, 0 failed** (new: `health_not_installed_on_fresh_home`, `health_repairs_missing_capture_script_when_configs_reference_it`, `health_rewrites_stale_capture_script`, `install_hint_shows_once_only_when_hooks_never_installed`, `find_binary_in_gui_fallback_dirs`, `index_stays_inside_terminal_root_and_skips_outside_symlinks`, `hide_top_level_dirs_only_filters_named_dirs`).
  - `cargo test --manifest-path apps/paiku-native/Cargo.toml` → **30 passed, 0 failed** (new: `markdown_extensions_open_markdown_preview`, `terminal_chrome_has_no_engine_brand_status`).
  - `cargo check --manifest-path apps/paiku-native/Cargo.toml` → OK (pre-existing warnings only).
  - `python3 scripts/test_paiku_release_asset.py` → ok. `curl` 200 for `RecursiveTrail/…/main/scripts/install-paiku.sh` and `/releases/latest`; script defaults to `/releases/latest`.
  - Launch smoke (debug binary, real HOME, no other Paiku running): event loop reached, no `lock_slow` in `sample`, `:8787` bound, pane fills, **no engine badge**; log `capture script was missing/stale — repaired` → `~/.paiku/hooks/paiku-record-session.sh` now exists (0755) on this Mac.
  - FR2 end-to-end under an **isolated temp HOME**: `PAIKU_DEV_SMOKE_AGENT_RESTORE=1` → pref-off no-op, pref-on exactly 1 inject `claude --resume smoke-claude-sess`; then plain relaunch from the saved `session.json` → **exactly 1** inject typed at the ready prompt over 7 s (hook poll + drains ran); pref off (`autoResumeAgentSessions:false`) relaunch → **0** injects; fresh HOME → hint visible bottom-left of Terminal pane, marker written once.
  - `PAIKU_DEV_SMOKE_BROWSE_GUTTER=1` on the real pack: `skills_mode_ok=true shelves_mode_ok=true` (`.md` → Markdown, headings rendered); Shelves tree shows `_meta, ai-collaboration, goals, personal, preferences, routines, work` — no `skills`. `~/.paiku/session.json` / `previous-session.json` restored byte-for-byte after smokes.
- Known gaps vs acceptance:
  - AC2 with a **real** agent not exercised (no `claude`/`codex` on this PATH; only `cursor-agent`). QA: Install Agent Hooks (or rely on the self-heal) → start `cursor-agent` in a Paiku tab → confirm `~/.paiku/cursor-hook-sessions.json` gets the tab id → ⌘Q → relaunch → one `cursor-agent --resume <id>`.
  - Hint is one-time per HOME, shown only when no agent config carries the Paiku marker; it does not detect "configs installed but agent never run".
  - The **live 0.4.16 GitHub Release body** still pins `PAIKU_VERSION=0.4.16` and uses the wrong owner `abhicode1/…` (404). Not edited (public release; owner/PM decision) — paste the block from `docs/development.md` when cutting 0.4.17 or edit 0.4.16 notes.
  - Shelves still shows `_meta/` (FR8 may create it on more packs); only `skills/` is in FR3 scope — PM call whether to add `_meta` to `SHELVES_HIDDEN_DIRS`.
  - `README.md` keeps its "Optional version pin" sentence outside the Install code blocks (not a paste target); left as-is.
- Proposed agent-doc updates (not applied; ask before editing `AGENTS.md` / `docs/agent-kb/`): launch hook self-heal + one-time hint; resume inject gated on shell-ready (output + 300 ms quiet, 8 s fallback) with requeue; restart snapshot never overrides `session.json` tabs; Shelves hides `skills/`; Shelves/Skills MD preview-first; no engine badge in Terminal chrome; release Install block rule.
- Ready for: paiku-qa

### paiku-pm fix note (2026-12-09, during gate)

- **FR2 wrong-session resume (P0, found in PM smoke):** on this Mac `~/.paiku/cursor-hook-sessions.json` held `tabId: null` entries whose `cwd` = this repo — written by **Cursor IDE** agent chats (they share `~/.cursor/hooks.json` with `cursor-agent`; one id was the PM agent's own conversation). `match_hook_to_tab` fell back to **cwd**, bound the newest IDE chat to a Paiku tab, and a real-HOME launch typed `cursor-agent --resume <IDE chat id>` into the user's shell. Fix: `apps/paiku-host/src/agent_hooks.rs` `match_hook_to_tab` binds **only** by `tabId` (`PAIKU_TAB_ID`, exported into every Paiku PTY — hook processes inherit it); no cwd fallback. Tests: `match_requires_paiku_tab_id`, `associations_ignore_sessions_without_tab_id`. Verified the capture script records `PAIKU_TAB_ID` from env.
- **FR3 follow-on:** `SHELVES_HIDDEN_DIRS = ["skills", "_meta"]` — FR8 now creates `<pack>/_meta/` on every pack; `_meta` is pack metadata (loader skips it), never a shelf.
- QA: re-run AC2/AC3/AC4 against a build that includes these two changes.
- **AC8 / AC10 on a locked screen:** added `PAIKU_DEV_SMOKE_SELECTION=1` (`app.rs` `selection_smoke_step`, chained main-queue steps; TermView dev probes `dev_cursor_line` / `dev_cell_window_point` / `dev_has_selection`; `TerminalController::term_view()`). Every gesture goes through `NSApp.sendEvent` (window hit-test → TermView mouse handlers; local key monitor → `on_key`) with a Markdown preview open. Run: isolated HOME with `.zshrc` `PROMPT='$ '`, `PAIKU_DEV_SMOKE_WORKSPACE=/tmp/pm-ws PAIKU_DEV_SMOKE_PREVIEW=readme.md PAIKU_DEV_SMOKE_EVIDENCE=/tmp/paiku-pm-evidence/fr7`. First run wrapped `echo hello world` in the narrow terminal column (FR7 is single-row by design), so step 0 widens the window.

### paiku-qa report
- Build under test: working tree on `f811ad0` (0.4.16 + uncommitted slices A, B+C and the PM fix note: tabId-only hook binding, Shelves hides `_meta`). Debug `paiku-native` built at `$TMPDIR/paiku-native-target-qa`. First pass at 20:11; rebuilt at 20:20 after the PM's `agent_hooks.rs` change, and AC2/AC3 re-run on that build. `dist/Paiku.app` is a stale 0.4.16 build (09:25) and was **not** used. `Cargo.toml` is still `0.4.16` (bump at ship).
- Requirements: `docs/superpowers/specs/2026-12-09-paiku-native-polish-restore-skills-requirements.md`
- Acceptance criteria: **8 passed / 10 total; 0 failed; 2 UNKNOWN live** (AC8, and AC10's "typing after preview" part). The Mac's screen is locked (`loginwindow` is frontmost), so no pointer or keyboard smoke was possible.
- Launch smoke: **PASS**. 11 launches under an isolated `HOME=/tmp/paiku-qa-home`, so the user's real `~/.paiku` was not touched. Each reached `-[NSApplication run]`, `sample` showed 0 `lock_slow`, `/health` returned `{"ok":true}`, and the Terminal pane fills with no half-pane. `:8787` was checked before every launch; one launch was deferred while another agent's `paiku-native` held the port. Early "exits" were the Shell tool reaping background jobs, not Paiku. A renamed or long-lived copy stays alive, and there was no crash log or DiagnosticReport.
- Automated:
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib`: **99 passed, 0 failed** (re-run after the PM fix; includes `match_requires_paiku_tab_id`, `associations_ignore_sessions_without_tab_id`, the seed and idempotency tests, `index_stays_inside_terminal_root_and_skips_outside_symlinks`, `hide_top_level_dirs_only_filters_named_dirs`).
  - `cargo test --manifest-path apps/paiku-native/Cargo.toml`: **30 passed, 0 failed** (the `fr7_*` tests run on real libghostty-vt, plus `markdown_extensions_open_markdown_preview` and `terminal_chrome_has_no_engine_brand_status`).
  - `python3 scripts/test_paiku_release_asset.py`: ok.
  - `curl` returned 200 for the `main` scripts `install-paiku.sh`, `install-paiku-linux.sh`, `install-paiku.ps1` and for the API `/releases/latest`.
- Manual checks (per AC):
  - **AC1 PASS.** The ⌘P menu path passes `state.workspace_cwd` (`app.rs` ~350). The real `index_workspace_files`, probed against `/tmp/paiku-qa-ws`, whose `.cursor/skills/p-*.md` are auto-link symlinks into the pack, returned only `README.md` and `src/nested/deep_qa.rs`, so pack files are excluded. The restart fallback no longer uses a tab's cwd (`state.rs`).
  - **AC2 PASS.** A session with `qa-tab-1` carrying `claude` / `qa-claude-sess-1` and auto-resume on produced **exactly 1** `claude --resume qa-claude-sess-1` per launch: 9 injects over 9 pref-on launches, 0 on focus flips. The screenshot shows it typed at a ready prompt. The hook path was checked on the rebuilt binary. The capture script with `PAIKU_TAB_ID=qa-tab-2` bound `qa-hook-sess-3` to tab 2 **live** within 3 seconds and never to tab 1. A `tabId:null` entry with a matching cwd (`qa-ide-chat-NOTAB`) was **not** bound or injected, which confirms the PM fix. Caveats: graceful ⌘Q (`applicationWillTerminate` → `sync_hooks_from_disk` + `save_session`) was verified by code only, since the apps were killed rather than quit. A real `claude`/`codex` CLI was not exercised (not installed). The resume for a background tab is queued until that tab is activated and its shell is ready; that matches the design, but it was not observed live.
  - **AC3 PASS.** With `autoResumeAgentSessions:false` and route Terminal, the layout restored (Agent and Plain tabs, tree, prompt) with **0** injects, on both the original and the rebuilt binary.
  - **AC4 PASS.** In the Shelves screenshot the tree shows only `preferences`: no `skills`, and no `_meta` (`SHELVES_HIDDEN_DIRS = ["skills","_meta"]`). The Skills tab lists `p-feature-skill.md`, `p-helper.md`, `p-writing-skill.md`.
  - **AC5 PASS.** `PAIKU_DEV_SMOKE_BROWSE_GUTTER` on the QA pack gave `skills_mode_ok=true shelves_mode_ok=true`. Screenshots show a rendered H1/H2, bold text, and bullets for the shelf note and `p-helper.md`, with no gutter. Evidence is in `/tmp/paiku-qa-evidence/browse/`.
  - **AC6 PASS (docs/template).** The `release-install-block` in `development.md` has no `PAIKU_VERSION=`, has 3 canonical `main` URLs, and is test-guarded. The script defaults to `/releases/latest`. ⚠️ The **live v0.4.16 Release body** still says `abhicode1/…| PAIKU_VERSION=0.4.16 bash`. The owner/PM must paste the canonical block when cutting 0.4.17 (or edit 0.4.16 notes).
  - **AC7 PASS.** Terminal screenshots show no engine badge in the corner. The engine name appears only on stderr (`Terminal engine: libghostty-vt`).
  - **AC8 UNKNOWN (live) / unit PASS.** The `fr7_*` tests cover DEL counts, caret moves, right-prompt exclusion, wide glyphs, and the alt-screen and scrollback read-only cases. In code, the key path is unchanged when there is no selection (`plan_edit` returns `None`). The live drag → Delete → click+type smoke was **not run** because the screen is locked.
  - **AC9 PASS.** A fresh `HOME` produced `Paiku/skills/{p-feature-skill,p-helper,p-writing-skill}.md` and `_meta/default-skills.json`. Auto-link symlinked all three into `~/.claude/skills`, `~/.cursor/skills`, `~/.agents/skills`, and the workspace `.cursor/skills`.
  - **AC10 PARTIAL.** No ANR or `lock_slow`, and the pane fills. "Typing still works after preview" was **not** exercised live (screen locked).
- Regressions found: **none blocking.** Non-blocking notes:
  1. Default skills show a duplicate heading in preview (frontmatter title `p-helper` plus body `# p-helper`). Cosmetic.
  2. Inline code inside list items renders with raw backticks in the Markdown preview. Likely pre-existing, not a regression from this slice.
  3. Untracked files must **not** be committed: `apps/paiku-host/target/` (not gitignored), `.cursor/skills/p-*.md` and `writing-skills-guideline.md` (auto-link symlinks into `~/.personal-os`), `.cursor/mcp.json`, `.codex/`. `._*` files are already gitignored.
  4. `app.rs` dev smoke defaults still point at `skills/writing-skills-guideline.md` (env-overridable).
- paiku-pm parity needed?: **yes** (Terminal, Shelves, Skills, menus/docs). Gate: **pending**. The PM must also complete the same-turn `AGENTS.md` and `docs/agent-kb/` updates (the dev listed them, not yet applied) and run a ~1-minute manual smoke on an unlocked Mac: AC8 (in zsh, `echo hello world` → drag over `world` → Delete → `echo hello `; drag `hello` → type `bye`; click on `echo` → type `x`; select scrollback → Delete only clears the highlight) and AC10 (open a preview → type in Terminal).
- Verdict: **PASS (conditional)**. No failures. AC8 live and AC10's typing-after-preview are UNKNOWN only because the display is locked.
- Next: **hand to paiku-pm to finish the gate** (run the AC8/AC10 manual smoke, update agent docs, bump to 0.4.17, and paste the unpinned Install block into the Release body). Return to paiku-dev only if that smoke fails.

### paiku-pm parity gate
- Slice: 0.4.17 polish / restore reliability / browse Markdown preview / default skills / TermView selection (FR1–FR8; sub-slices A, B, C).
- Features touched: Terminal (⌘P root, resume inject + hook binding + self-heal hint, status label, TermView selection, preview path), Shelves (hide `skills/` + `_meta/`, Markdown preview), Skills (Markdown preview, seeded `p-*` defaults, auto-symlink), session/quit/updater persistence, release docs (Install block).
- Checklist items verified:
  - **AC1–AC10 all PASS.** QA covered AC1–AC7 and AC9 (isolated HOME, 11 launches, 0 `lock_slow`, `/health` ok). PM added AC2/AC3 (`/tmp/paiku-pm-evidence/restore/SUMMARY.txt`: pref on → exactly 1 `cursor-agent --resume pm-sess-on`; pref off → 0; a `tabId`-bound entry next to a `tabId:null` IDE entry → exactly 1 inject of the bound id). PM added AC4/AC5 on the real pack (`browse/0{1,2}-*.png`: Shelves = shelves only, Skills lists `p-*`, `.md` rendered). PM added AC8 and AC10 typing-after-preview (`fr7/SUMMARY.txt` `RESULT pass=true`: `echo hello world` → Delete over `world` → `echo hello` → select `hello` + type `bye` → `echo bye` → click on `echo` + `x` → `xecho bye`; scrollback select + Delete leaves the line unchanged and clears the highlight; screenshot shows preview open, pane filled, no engine badge).
  - Inventory rows: N1–N3, T1–T4, T9–T11, T13–T14, **T16 (new)**, A1–A6, S1–S2, K1–K3, **K6 (new)**, MN1/MN3/MN4 not regressed.
  - Automated: `cargo test` host **99/99**, native **30/30**; `scripts/test_paiku_release_asset.py` ok; `curl` 200 for `main/scripts/install-paiku.sh` + `/releases/latest`.
- Usability smoke (touched surfaces): [x] pass | [ ] fail. Terminal: default route, pane fills, typing works with a preview open, selection/caret edits usable, resume types once at a ready prompt. Shelves/Skills: click `.md` shows rendered Markdown; Shelves no longer duplicates `skills/`. The screen was locked for this run, so HID was via in-app `NSApp.sendEvent` (the accepted bar per the inventory's HID notes).
- UX checks: [x] single chrome  [x] no half-pane  [x] cream parity  [x] labels match (`Terminal | Shelves | Skills | MCP`).
- Agent docs updated same turn (`AGENTS.md` / `docs/agent-kb/`): [x] yes. `AGENTS.md` has a new 0.4.17 bullet and the agent-restore binding is changed to tabId-only. `paiku-terminal.md` covers no badge, FR7, MD preview path, Shelves hide + default skills, ⌘P root, hook binding / self-heal / shell-ready / quit-updater persistence, and the selection smoke. `overview.md` and `paiku-native-feature-inventory.md` are updated (T2/T9/T16/A3/A4/S1/S2/K2/K3/K6, counts 46 PASS / 7 UNKNOWN / 3 N/A). `CHANGELOG.md` gained FR7/FR8 and the wrong-session fix.
- Anti-regressions clear: [x] yes. No WKWebView, no dual chrome, TermView is the sole engine, no `.expect` added on launch paths, and Capture `:8787` still binds.
- PM fixes during gate:
  1. **P0 FR2:** hook ids bound by cwd let Cursor IDE chats (shared `~/.cursor/hooks.json`, `tabId:null`) be resumed into a Paiku tab on relaunch. `match_hook_to_tab` is now tabId-only, with tests.
  2. Shelves also hides `_meta/` (FR8 creates it on every pack).
  3. Added the `PAIKU_DEV_SMOKE_SELECTION` evidence harness.
- Gaps / follow-ups (none block this slice; none is a deferred AC):
  - **Ship (owner, needs user approval):** bump `Cargo.toml` to 0.4.17. Paste the `docs/development.md` Install block into the 0.4.17 Release body; the live **v0.4.16** body still has `abhicode1/… PAIKU_VERSION=0.4.16` (404), so edit it too if the user approves touching the public release.
  - Do not commit untracked `apps/paiku-host/target/`, `.cursor/skills/p-*.md` / `writing-skills-guideline.md` (auto-link symlinks), `.cursor/mcp.json`, or `.codex/`.
  - Real `claude` / `codex` CLIs are not installed here. Resume was proven through the capture script with `PAIKU_TAB_ID` plus isolated relaunches. `cursor-agent` on this Mac (Grok CLI 2.0.15) did not fire `~/.cursor/hooks.json` in `-p` mode.
  - Cosmetic (P3): default skills show the title twice in preview (frontmatter title + `# h1`). Inline code in list items renders raw backticks (pre-existing renderer).
  - FR7 is single-row by design (wrapped input is read-only). Existing `~/.paiku/cursor-hook-sessions.json` keeps stale `tabId:null` entries, which are now ignored.
- Completion: drove to PASS without idle handoff? [x] yes. QA was polled, then PM re-ran AC2–AC5/AC8/AC10 itself, fixed the FR2 P0 and the `_meta` leak, and updated docs.
- Verdict: **PASS** (slice 0.4.17 only; the native rewrite is **not** declared complete; 7 inventory rows remain UNKNOWN).
