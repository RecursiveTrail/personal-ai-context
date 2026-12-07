# Work-experience UX pack — Requirements

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Shipped in **0.4.8** (QA PASS + paiku-pm parity PASS)  
**Related:** Post-0.4.7; deferred editor richness from chrome/Cmd+P specs; `docs/agent-kb/paiku-terminal.md`; `paiku-pm` Terminal/preview inventory

## Problem

Daily Paiku work still feels thin next to Cursor/VS Code: the preview is a flat text dump (no line numbers or syntax), common terminal tab shortcuts are missing, Quick Open does not reveal the file in the tree, and open preview tabs vanish on quit. Those gaps slow “find → read → act in terminal” loops.

## Goals

- Make Terminal (and browse) previews easier to read: **line numbers** + **lightweight theme-aware syntax**.
- Add **⌘T / ⌘W** for terminal tabs (with sensible preview-close behavior).
- **Reveal-in-tree** when opening a file via Quick Open or tree/preview focus.
- **Persist open preview tabs** across quit/relaunch for the Terminal workspace.
- Ship as **0.4.8** after QA + PM PASS.

## Non-goals

- Full VS Code / LSP / IntelliSense / minimap / editable preview.
- ⌘⇧P command palette.
- True syntax highlighting of Ghostty agent PTY streams (beyond existing theme tokens).
- WKWebView / React chrome.
- Pack format changes.
- Multi-arch CI.

## Users & flows

1. Open a `.rs` / `.ts` / `.md` / `.json` file → preview shows gutter line numbers and colored tokens matching the editor theme.
2. ⌘T creates a new Terminal tab; ⌘W closes the active preview tab if any are open, otherwise closes the focused Terminal tab (never quits the app).
3. ⌘P → open `src/foo.rs` → tree expands/scrolls to that file and selects it.
4. Quit with three preview tabs open → relaunch → those paths reopen (missing files dropped quietly).

## UX / parity

- Cream chrome unchanged; Ghostty still owns the term grid.
- Preview remains **read-only**.
- Syntax theme maps to Preferences **editor** theme tokens (bg/fg + a small token palette derived from the preset — no separate syntax prefs this slice).
- Match prior Paiku? **N** for preview richness / shortcuts / persist — **owner-approved work-experience polish**.

## Functional requirements

### FR1 — Line numbers

- Terminal preview and Skills/Shelves browse preview show a stable **line-number gutter** for text files.
- Gutter uses muted ink; body uses editor theme colors; numbers stay aligned while scrolling (shared scroll or locked gutter).
- Binary/unreadable files: no fake gutter (keep existing message).

### FR2 — Lightweight syntax highlight

- Apply **read-only** syntax coloring for common extensions at minimum: `rs`, `ts`/`tsx`/`js`/`jsx`, `json`, `md`, `toml`, `sh`/`bash`, `py`, `css`/`html` (best-effort; plain text fallback OK).
- Use a Rust-side highlighter (e.g. syntect or equivalent) — **no WKWebView**.
- Colors follow the active editor theme (dark/light presets must remain readable).
- Large files: cap highlight work (e.g. first N KB or N lines) so open stays snappy; remainder plain or truncated with note.

### FR3 — Terminal tab shortcuts

- **⌘T**: new Terminal tab (same as `+`).
- **⌘W**: if ≥1 preview tab open → close active preview tab; else close focused Terminal tab (keep at least one Terminal tab or recreate default — match current close-tab behavior).
- Menu items under View or Terminal-equivalent File/View with key equivalents; must not steal Quit.

### FR4 — Reveal in file tree

- When a file is opened/focused in preview (tree click, Quick Open confirm, or preview tab switch), **reveal and select** that relative path in the Terminal outline when the path exists under the workspace (expand parents as needed). Failure to reveal is non-fatal.

### FR5 — Persist preview tabs

- Save `open_previews` + active preview path with session (or terminal prefs) on quit/save_session.
- On launch / session restore: reopen existing files; skip missing; restore active tab when possible.
- Clearing workspace clears preview tabs.

## Performance requirements

- PR1: Opening a typical source file to highlighted preview < ~300ms after first syntect load; no ANR.
- PR2: Ghostty tick alive during highlight; do heavy parse off the hottest path if needed (bounded sync OK if capped).
- PR3: Syntax/line-number path must not deadlock mutexes / RefCell.

## Reliability / anti-regressions

- No WKWebView; no dual chrome; no half-pane.
- No `.expect` on parse/FS failures.
- Cmd+V paste rules unchanged; ⌘P Quick Open unchanged except reveal.
- Capture `:8787` preferred; graceful fallback.
- Outline void actions: direct `msg_send!` only.

## Technical constraints

- Touch: `apps/paiku-native` (preview, terminal, browse, menus), optionally `apps/paiku-host` (session fields / highlight helper with tests).
- Pack format / MCP: **none**.
- Platforms: macOS native first.
- Prefer cargo feature/deps already friendly to release builds; keep binary size reasonable.

## Acceptance criteria (for paiku-qa)

- [ ] AC1 Preview shows line numbers for a multi-line source file (Terminal + at least one of Skills/Shelves).
- [ ] AC2 Syntax colors visible on a `.rs` or `.ts` / `.md` file and change with editor theme Save (spot-check).
- [ ] AC3 ⌘T adds a Terminal tab; ⌘W closes preview tab first when previews open, else closes a Terminal tab without quitting.
- [ ] AC4 Quick Open (or tree open) of a nested file reveals/selects it in the outline.
- [ ] AC5 Quit with multiple preview tabs → relaunch restores those that still exist.
- [ ] AC6 Launch smoke ALIVE after using preview+shortcuts; `:8787` health or fallback; no `lock_slow`.

## Test plan sketch (for paiku-qa)

- Manual: open repo → ⌘P files → verify gutter/syntax → theme switch → ⌘T/⌘W → quit/relaunch tabs.
- Manual: Skills `.md` line numbers.
- Automated: host tests for any highlight/session helpers; launch smoke.
- Build on T7 target if system disk is tight: `CARGO_TARGET_DIR` under the repo / T7 volume.

## Out of scope follow-ups

- Ghostty cell-palette live theme deepening.
- Persist Quick Open history / MRU ranking.
- Full Markdown WYSIWYG.
- ⌘⇧P palette.

## Handoff

- Next: **paiku-dev** implements against this doc  
- Then: **paiku-qa** verifies AC1–AC6  
- Parity: **paiku-pm** gate required — drive to usable PASS; no idle handoff  
- Owner ships **0.4.8** after PASS

### Owner decisions (locked)

| Idea | In this slice? |
|------|----------------|
| Preview line numbers + light syntax | **Yes** — primary |
| ⌘T / ⌘W tab shortcuts | **Yes** |
| Reveal in tree on open | **Yes** |
| Persist preview tabs | **Yes** |
| Ghostty PTY syntax | **No** |
| Command palette | **No** |
| Needs user decision | **No** |

### paiku-dev implementation note

- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-work-experience-ux-requirements.md`
- Changed:
  - `apps/paiku-host/src/preview_highlight.rs` (new; syntect + gutter + caps) + `Cargo.toml` / `lib.rs`
  - `apps/paiku-host/src/session.rs` (`openPreviews` / `activePreview`)
  - `apps/paiku-native/src/ui/preview_text.rs` (new; NSAttributedString apply)
  - `apps/paiku-native/src/ui/{terminal,browse,file_tree,menus}.rs`, `state.rs`, `app.rs`, `Cargo.toml`, `ui/mod.rs`
  - Agent docs: `AGENTS.md`, `docs/agent-kb/paiku-terminal.md`
- Tests run:
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib` → **79 passed**
  - `cargo test … preview_highlight` → 5 passed; `session::tests` → 4 passed
  - `cargo build --release --manifest-path apps/paiku-native/Cargo.toml` (T7 `CARGO_TARGET_DIR`)
  - Smoke: `/tmp/PaikuDev.app` (adhoc codesign, AppleDouble stripped) → pid ALIVE, `GET :8787/health` `{"ok":true}`; evidence `/tmp/paiku-dev-evidence/work-ux-2026-12-08/`
- Version: **left at 0.4.7** (no 0.4.8 bump / ship)
- Known gaps vs acceptance: manual AC1–AC5 UI (gutter/syntax/⌘T⌘W/reveal/persist) needs **paiku-qa**; `sample(1)` on this host hung/empty — process state `S` + health used instead
- Ready for: **paiku-qa**

### paiku-qa report
- Build under test: `/tmp/PaikuDev.app` CFBundleShortVersionString **0.4.7** (adhoc codesign; binary from `CARGO_TARGET_DIR=/Volumes/T7/ex-work/work/personal-ai-context/.paiku-native-target/release/paiku-native`); commit `60c2aa7`
- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-work-experience-ux-requirements.md`
- Acceptance criteria: **5 passed / 6 total** (AC1 FAIL)
- Evidence dir: `/tmp/paiku-qa-evidence/work-ux-2026-12-08/`
- Launch smoke: **PASS** — process state `S`, `GET http://127.0.0.1:8787/health` → `{"notes":1,"ok":true}`; `sample` hung/empty on this host (same as dev); no new crash log entries. Note: `ghostty show failed (ghostty_surface_new failed); PTY fallback` in launch log.
- Automated: `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib` → **79 passed**; `preview_highlight` filter → 5 passed
- Manual checks:
  - **AC1 FAIL** — Terminal preview gutter **PASS** (e.g. `ac5-restore-previews.png`, `ac3-after-cmdw-preview.png`: lines 1–5 / 1–3). Skills + Shelves routes reachable (`ac1-skills-route.png`, `ac1-shelves-route.png`) but **no MD selected** — System Events `window count=0`, CGEvent clicks ineffective, Computer Use blocked (Accessibility + Screen Recording off). Shared code path `browse::open_file` → `preview_text::set_code_preview` exists; **not observed**.
  - **AC2 PASS** — Rust syntax colors visible (keywords/strings/comments). Theme spot-check: solarized-dark → monokai via `editorThemeId` + relaunch (`ac2-monokai-relaunch.png` — `main` yellow vs prior white; charcoal bg). Preferences UI opened (`ac2-prefs.png`); popup Save not AX-drivable.
  - **AC3 PASS** — File menu **New Terminal Tab** / **Close Tab** with key equivalents `t` / `w` (`menus.txt`). Menu invoke: added `Terminal 2`; Close closed preview first (`openPreviews` 3→2→0) without quitting (`session-after-close1.json`, `ac3-after-cmdt.png`, `ac3-after-cmdw-preview.png`). Synthetic ⌘T/⌘W keystrokes did not deliver (AX); menu equivalents verified.
  - **AC4 PASS** — Restored/focused `src/main.rs` / `util.rs` selected in outline with `src` expanded (`ac5-restore-previews.png`, `ac3-after-cmdw-preview.png`).
  - **AC5 PASS** — Quit Paiku with `openPreviews: [src/main.rs, preview-demo.ts]` → relaunch restored both (`session-after-quit.json` → `session-after-relaunch.json`, `ac5-quit-relaunch.png`).
  - **AC6 PASS** — ALIVE after preview + tab shortcuts; `:8787` health ok; no `lock_slow` evidence (sample empty).
- Regressions found:
  1. Ghostty surface init fails → PTY fallback (blank/dark term pane) — launch still OK.
  2. AppKit AX tree appears broken for PaikuDev (`window count=0`, recursive AXApplication) — blocks UI automation of outline/Skills clicks.
- paiku-pm parity needed?: **yes** — gate: **pending** (AC1 incomplete)
- Verdict: **FAIL**
- Next: return to **paiku-dev** only if Skills/Shelves gutter is missing on manual click; otherwise **hand to paiku-pm** after short manual AC1 Skills/Shelves confirm — **do not ship 0.4.8**

#### FAIL repro (AC1 Skills/Shelves)
1. Launch `/tmp/PaikuDev.app` (kill other Paiku first).
2. Click **Skills** (or Shelves).
3. Select `writing-skills-guideline.md` (or any multi-line pack `.md`).
4. Expect muted line-number gutter in browse preview (same as Terminal).
5. If gutter missing → product FAIL for paiku-dev; if present → re-run QA AC1 → likely PASS.

### paiku-dev AC1 re-proof (Skills/Shelves gutter)
- **Code status:** not broken — `browse::open_file` already called `preview_text::set_code_preview` (same as Terminal). Prior FAIL was **unproven** (HID/AX could not select a pack MD).
- Changed (proof only):
  - `apps/paiku-native/src/ui/{browse,skills,shelves}.rs` — `preview_text_dump` / `open_file` exposure for non-HID smoke
  - `apps/paiku-native/src/app.rs` — `PAIKU_DEV_SMOKE_BROWSE_GUTTER=1` → Skills + Shelves open known pack MD, dump `N │` prefix + screenshots under `/tmp/paiku-dev-evidence/work-ux-ac1/`
- Evidence: `SUMMARY.txt` `ac1_browse_gutter_ok=true`; `skills-preview-prefix.txt` / `shelves-preview-prefix.txt` show `1 │` / `2 │`; PNGs `01-skills-gutter.png`, `02-shelves-gutter.png`
- Build: `/tmp/PaikuDev.app` from `CARGO_TARGET_DIR=…/.paiku-native-target` (AppleDouble stripped, adhoc codesign)
- Ready for: **paiku-qa** (do not ship)

### paiku-qa report (AC1 re-verify)
- Build under test: `/tmp/PaikuDev.app` CFBundleShortVersionString **0.4.7** (adhoc codesign; binary mtime aligns with AC1 smoke rebuild); commit `60c2aa7`
- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-work-experience-ux-requirements.md`
- Acceptance criteria: **6 passed / 6 total**
- Evidence: `/tmp/paiku-dev-evidence/work-ux-ac1/` (AC1); `/tmp/paiku-qa-evidence/work-ux-ac1-reverify/` (AC6 spot-check); prior AC2–AC5 in `/tmp/paiku-qa-evidence/work-ux-2026-12-08/`
- Launch smoke: **PASS** — pid `89038` state `SN`, `GET http://127.0.0.1:8787/health` → `{"notes":1,"ok":true}`; no panic/SIGABRT in launch log; `sample` empty on this host (same limitation); no `lock_slow` evidence. Ghostty surface still fails → PTY fallback (known, non-blocking for this slice).
- Automated: prior host lib suite **79 passed** (including `preview_highlight`) stands; AC1 smoke dumps + `host-highlight-prefix.txt` confirm `N │` gutter from shared highlight path.
- Manual / evidence checks:
  - **AC1 PASS** — Terminal gutter already proven prior. Skills: `01-skills-gutter.png` + `skills-preview-prefix.txt` show muted line numbers (`1 │`…`14 │`) on `writing-skills-guideline.md`. Shelves: `02-shelves-gutter.png` + `shelves-preview-prefix.txt` same on `react-component-file-structure.md`. `SUMMARY.txt` `ac1_browse_gutter_ok=true`. Non-HID smoke acceptable given AX/HID blocked on this host.
  - **AC2–AC5 PASS** — stand from prior QA report (syntax/theme, ⌘T/⌘W menus, reveal-in-tree, quit/relaunch preview restore); no code path change claimed beyond browse smoke exposure.
  - **AC6 PASS** — re-verified ALIVE after launch of rebuilt binary; `:8787` health ok; no `lock_slow`.
- Regressions found:
  1. Ghostty `ghostty_surface_new` failure → PTY fallback (unchanged).
  2. AppKit AX / HID automation still ineffective for PaikuDev — mitigated by smoke dump + screencapture.
- paiku-pm parity needed?: **yes** — gate: **pending** (QA PASS; PM must finish parity / usable PASS)
- Verdict: **PASS**
- Next: **hand to paiku-pm** to finish parity gate — **do not ship 0.4.8**

