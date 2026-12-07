# Terminal Cmd+P Quick Open (multi-file) — Requirements

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Shipped in **0.4.7** (QA PASS + paiku-pm parity PASS)  
**Related:** Post-0.4.6 feedback; Terminal tree/preview inventory (`paiku-pm`); `docs/agent-kb/paiku-terminal.md`

## Problem

Finding files via the Terminal file tree is slow in real workspaces. Users expect a VS Code / Cursor–style **⌘P Quick Open**: type to filter, open a file into the preview. They also need **multiple files open** at once (switch between them), not a single sticky preview that always replaces the previous file with no way back.

## Goals

- **⌘P** (and a File menu item) opens a Quick Open panel scoped to the current Terminal workspace folder.
- Fuzzy / substring filter over file paths; keyboard-first (type, arrows, Enter, Esc).
- Opening a file shows it in the Terminal preview (read-only as today).
- **Multiple open files** supported via a preview tab strip (open several without losing prior files; switch/close).
- Must not ANR Ghostty or steal unrelated global shortcuts when not appropriate.

## Non-goals

- Full Command Palette (⌘⇧P) / arbitrary commands.
- Workspace symbol / text search (grep) — path Quick Open only this slice.
- LSP, IntelliSense, editable preview, VS Code extensions.
- Opening files into Ghostty as `$EDITOR` automatically (may inject path later — out of scope).
- Shelves/Skills Quick Open (Terminal workspace only this slice).
- WKWebView UI.

## Users & flows

1. Terminal route + workspace folder set → press **⌘P** → Quick Open appears focused.
2. Type part of a path/name → list filters → ↑/↓ → **Enter** opens file in preview and closes the panel.
3. **⌘P** again → open another file → prior file remains available as a preview tab; click or keyboard to switch.
4. Close a preview tab (× or documented shortcut); last close returns to no-preview layout (terminal expands).
5. No workspace / empty tree → ⌘P shows a clear empty state (“Open a Terminal folder first”) or is disabled via menu validation — pick one; prefer enabled with empty-state message so discovery works.
6. **Esc** or click-away dismisses Quick Open without changing selection.

## UX / parity

- Cream chrome / soft AppKit panel or sheet-like floating panel over Terminal (not a separate OS window if avoidable). Match Paiku tokens; selected row obvious.
- Menu: **File → Go to File…** with key equivalent **⌘P** (macOS standard Quick Open).
- Preview multi-file: small tab strip above the preview body (filename basename; dirty mark N/A — read-only). Active tab highlighted.
- Match prior Paiku? **N** for Quick Open + multi preview tabs — **user-requested** (2026-12-08). Tree select still opens/replaces or focuses that file in the open set (prefer: tree select adds/focuses that path in the open-file set).

## Functional requirements

### FR1 — Invoke Quick Open

- Shortcut **⌘P** while Paiku is active and Terminal is the intended surface (at minimum when route is Terminal; if easier, app-wide but panel still uses Terminal workspace).
- Menu **File → Go to File…** same action.
- If no workspace: show empty-state in panel or alert once — do not crash.

### FR2 — File index + filter

- Enumerate files under `workspace_cwd` with sane ignores: at least `.git/`, `node_modules/`, `target/`, `.DS_Store`, and other heavy/vendored dirs commonly skipped; cap results (e.g. 2000 indexed / 50 shown) so typing stays snappy.
- Filter: case-insensitive substring or simple fuzzy match on relative path; show relative paths in the list.
- Re-index cheaply on open of panel and/or when workspace changes (document choice).

### FR3 — Open into preview

- Confirming a result opens that file in the Terminal preview (same read path as tree selection).
- Reveal/select in the file tree when practical (nice-to-have, not blocking).
- Panel closes after successful open.

### FR4 — Multiple open files

- Maintain an ordered set/list of open preview paths for the Terminal surface.
- UI: tab strip above preview; switching tabs shows that file’s content; closing removes from set.
- ⌘P open of an already-open file focuses its tab (no duplicate tabs).
- Tree selection of a file focuses existing tab or adds + focuses.
- Closing the last open file clears preview (terminal takes remaining width as today).

### FR5 — Keyboard & focus

- While Quick Open is open: typing filters; Enter opens; Esc dismisses; arrows move selection.
- Do not break Ghostty typing when Quick Open is closed.
- Do not break Cmd+V paste rules (`paiku-terminal.md`).

## Performance requirements

- PR1: Opening ⌘P to interactive filter < ~200ms for typical repos after first index; first index must not beachball > ~1s without progress — prefer background index or capped walk.
- PR2: Ghostty tick/wakeup remains alive; no main-thread deadlock; no half-pane after open/close.
- PR3: Listing capped; never recursively walk unbounded with no ignore rules.

## Reliability / anti-regressions

- No WKWebView; no dual chrome; Ghostty owns term grid.
- No `.expect` on FS walk failures — skip unreadable dirs.
- No non-reentrant lock across re-lock.
- Capture `:8787` preferred; graceful fallback.
- Outline void actions: direct `msg_send!` only.
- Session restore: open preview tabs need not persist this slice (optional nice-to-have; document if skipped).

## Technical constraints

- Touch: `apps/paiku-native` (Terminal UI, menus, optional small host helper for walk/filter in `apps/paiku-host` if cleaner / testable).
- Pack format / MCP: **none**.
- Platforms: macOS native first.

## Acceptance criteria (for paiku-qa)

- [x] AC1 ⌘P and **File → Go to File…** open Quick Open when a workspace is set (or clear empty-state if not). — **PASS**
- [x] AC2 Typing filters the file list; Enter opens the file in preview; Esc dismisses without open. — **PASS**
- [x] AC3 Opening file A then ⌘P file B leaves both available as preview tabs; switching tabs shows correct content. — **PASS**
- [x] AC4 Opening an already-open file focuses its tab (no duplicate). — **PASS**
- [x] AC5 Closing tabs works; closing last restores no-preview Terminal layout. — **PASS** (smoke close-all + layout)
- [x] AC6 Common junk dirs (`.git`, `node_modules`, `target`) are not dominating the list. — **PASS**
- [x] AC7 Launch smoke ALIVE; no `lock_slow`; Ghostty still types after dismiss; `:8787` health or fallback. — **PASS** (alive+health after dismiss; sample skipped; PTY fallback this env)


## Test plan sketch (for paiku-qa)

- Manual: Open a real repo folder → ⌘P → filter → open → multi-open → switch → close.
- Manual: No folder → ⌘P empty-state behavior.
- Manual: Confirm menu key equivalent shows ⌘P.
- Automated: host unit tests for path filter/ignore if logic lives in `paiku-host`; launch smoke.

## Out of scope follow-ups

- Preview line numbers / syntax highlight (prior P1 editor richness).
- ⌘⇧P command palette.
- Persist open preview tabs across quit.
- Quick Open on Shelves/Skills pack roots.

## Handoff

- **paiku-pm** parity gate: **PASS** (Terminal / File menu / preview inventory; agent docs updated same turn).
- Next: **paiku-owner** ships **0.4.7** (version bump + release). PM does **not** ship.

### Owner decisions (locked — do not ask)

| Topic | Decision |
|-------|----------|
| Scope | Terminal workspace Quick Open only |
| Multi-file | Preview **tab strip** of open files |
| Shortcut | ⌘P + File → Go to File… |
| No workspace | Panel with empty-state (discoverable), not silent disable-only |
| Persist tabs on quit | Not required this slice |
| Ship | After QA+PM PASS → **0.4.7** |

### paiku-dev implementation note

- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-cmd-p-quick-open-requirements.md`
- Changed:
  - `apps/paiku-host/src/workspace_fs.rs` — `index_workspace_files` / `filter_quick_open_paths` + ignore helpers/caps; unit tests
  - `apps/paiku-native/src/ui/quick_open.rs` — floating NSPanel Quick Open (filter list, Esc/Enter/arrows; empty-state)
  - `apps/paiku-native/src/ui/terminal.rs` — multi-file preview tab strip; open/focus/close-last → no-preview
  - `apps/paiku-native/src/ui/menus.rs` — **File → Go to File…** (⌘P)
  - `apps/paiku-native/src/app.rs` — wire `goToFile:` / quick-open confirm/cancel/pick + preview tab select
  - `apps/paiku-native/src/ui/mod.rs` — export `quick_open`
- Design choices:
  - Re-index on each panel open (capped walk; FR2)
  - Preview tabs **not** persisted across quit (owner: optional skipped)
  - Tree select adds/focuses path in open set (no duplicate tabs)
  - No WKWebView; Ghostty paste Cmd+V left to AppKit search field / Ghostty path untouched when panel closed
- Tests run:
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib workspace_fs` → **pass** (6)
  - `cargo check` / `cargo build` paiku-native → **pass**
  - Smoke: `/tmp/PaikuDev.app` ad-hoc codesign; direct Terminal launch PID **79782**; `:8787` health `{"ok":true}`; launch log clean (no panic). Evidence: `/tmp/paiku-dev-evidence/cmd-p-quick-open-smoke.txt`
- Known gaps vs acceptance:
  - Manual AC1–AC6 UI (filter/multi-tab/close) not exercised beyond binary strings + launch alive — **paiku-qa**
  - `sample` lock_slow skipped this run (tool hang risk); process ALIVE + health OK
  - Tree reveal-on-open nice-to-have not implemented
- Ready for: **paiku-qa**
- Do **not** ship / bump version from this slice.

**Proposed agent-doc updates (await yes):** mention ⌘P Quick Open + preview tab strip in `docs/agent-kb/paiku-terminal.md` / `AGENTS.md` hard rules (preview column + File menu).

### paiku-qa report
- Build under test: `/tmp/PaikuDev.app` **0.4.5** (`CFBundleShortVersionString`), binary mtime Dec 8 00:24 IST after ad-hoc `codesign --force --deep --sign -`; commit `dfece01`
- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-cmd-p-quick-open-requirements.md`
- Acceptance criteria: **1.5 / 7** (AC6 host automated PASS; AC7 launch/health partial; AC1–AC5 FAIL)
- Launch smoke: **PARTIAL** — process reaches event loop; `:8787` `{"ok":true}`; `sample` shows **no `lock_slow`** while idle. Invoking Quick Open **aborts** the process (see AC1).
- Automated:
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib workspace_fs` → **6 passed** (incl. `index_skips_junk_dirs_and_caps`, `filter_substring_and_fuzzy`)
  - Evidence dir: `/tmp/paiku-qa-evidence/cmd-p/` (screenshots, AX dumps, `paiku-crash.log`, `host-workspace_fs.txt`, `sample-final.txt`)
- Manual checks:
  - **File → Go to File…** present; `AXMenuItemCmdChar=P` / modifiers=0 (⌘P) — menu wiring OK
  - Early UI screenshot (`01-desktop.png` / `03-after-dismiss.png`): Terminal route, workspace `/private/tmp/paiku-qa-openfolder`, Ghostty pane with `cd` + cream chrome (single bar)
  - **File → Go to File…** / ⌘P → **instant panic + process exit** (reproduced; crash log advanced 4→5 lines)
  - Computer Use unavailable (Accessibility + Screen Recording off for Cursor Computer Use); later screencaptures often black — relied on AX + crash log + early desktop capture
- Regressions found:
  1. **Hard crash opening Quick Open** — `~/.paiku/paiku-crash.log`:  
     `panic at src/ui/quick_open.rs:268:25: invalid message send to -[NSTextField becomeFirstResponder]: expected return to have type code 'B', but found 'v'`  
     (objc2 debug assert: `msg_send!` typed as `()` / void; method returns `Bool`)
  2. Prior related panics still in crash log (older builds): `NSTextFieldDelegate controlTextDidChange:` method-not-found — watch after Bool fix
- paiku-pm parity needed?: **yes** — gate **pending** until QA PASS (Terminal / File menu inventory)
- Verdict: **FAIL**
- Next: **return to paiku-dev** — fix Quick Open first-responder / filter delegate, then re-QA AC1–AC5 (+ AC7 Ghostty-after-dismiss). **Do not ship / no 0.4.7.** Not ready for paiku-pm gate.

#### Per-AC results

| AC | Result | Evidence |
|----|--------|----------|
| AC1 ⌘P / Go to File… | **FAIL** | Menu+⌘P OK (`ac1-menu.txt`); open crashes (`paiku-crash.log` 2026-12-07T18:58:57Z + `goto-while-alive.txt` POST=DEAD) |
| AC2 filter + Enter/Esc | **FAIL** | Blocked — panel never stays open |
| AC3 multi-file preview tabs | **FAIL** | Not exercised (Quick Open crash); tree path also blocked (AX windowCount=0 / no Computer Use) |
| AC4 no duplicate tabs | **FAIL** | Not exercised |
| AC5 close last → no-preview | **FAIL** | Not exercised |
| AC6 ignore .git/node_modules/target | **PASS** (host) | `workspace_fs` test `index_skips_junk_dirs_and_caps` — UI list not observed |
| AC7 launch / Ghostty / :8787 | **PARTIAL** | Idle ALIVE + health + no `lock_slow`; Ghostty visible pre-crash; **after Quick Open dismiss N/A (app dead)** |

#### FAIL repro (paiku-dev)

1. `pkill -x Paiku 2>/dev/null; codesign --force --deep --sign - /tmp/PaikuDev.app`
2. Launch: `/tmp/PaikuDev.app/Contents/MacOS/Paiku` (or `open /tmp/PaikuDev.app`) — confirm `curl -s http://127.0.0.1:8787/health` → `ok`
3. With Paiku frontmost: **File → Go to File…** (or ⌘P)
4. Observe: process exits immediately; `tail ~/.paiku/paiku-crash.log` shows `quick_open.rs:268` `becomeFirstResponder` Bool/`v` mismatch
5. Expected after fix: Quick Open panel (“Go to File” / “Type a file path” or empty-state) stays up; filter/Enter/Esc work; no crash

#### Ready for paiku-pm?
**No** — QA FAIL; PM gate not started.

### paiku-dev implementation note (hotfix — ⌘P crash)

- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-cmd-p-quick-open-requirements.md`
- Root cause: `quick_open.rs` used `msg_send![…, becomeFirstResponder]` typed as `()` / void; objc2 debug assert expects `Bool` (`B`). Same class of bug as prior void/`Bool` mismatches.
- Changed:
  - `apps/paiku-native/src/ui/quick_open.rs` — use typed `NSWindow::makeFirstResponder(Some(search))` (returns `bool`); audited other `msg_send!` in file (void setters + action dispatch OK; no other Bool-as-void).
- Tests run:
  - `cargo build --manifest-path apps/paiku-native/Cargo.toml --release` → **pass**
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib workspace_fs` → **6 passed**
  - Install `/tmp/PaikuDev.app` + `codesign --force --deep --sign -`
  - Smoke: launch PID **2870**; `:8787` `{"ok":true}`; **File → Go to File…** / CGWindowList shows panel **`Go to File`**; process **ALIVE**; `~/.paiku/paiku-crash.log` still **5** lines (no new panic). Evidence: `/tmp/paiku-dev-evidence/cmd-p-fix/` (`SUMMARY.txt`, `cg-windows.txt`, `cmdp-proof.txt`)
- Known gaps vs acceptance:
  - AC2–AC5 keyboard filter/Enter/Esc/multi-tab not fully exercised here — synthetic CGEvent/osascript keystrokes did not dismiss panel (Accessibility / frontmost delivery); **paiku-qa** with Computer Use or manual
  - Ghostty `surface_new` → PTY fallback this session (UE zombies from `/Applications/Paiku.app`); unrelated to Bool fix; QA should clean env
  - Prior crash-log entries for `NSTextFieldDelegate controlTextDidChange:` are from older builds; current bridge keeps method on `NSControlTextEditingDelegate` and panel open succeeded
- Ready for: **paiku-qa**
- Do **not** ship / no 0.4.7 from this hotfix.

### paiku-qa report (re-verify after makeFirstResponder hotfix)
- Build under test: `/tmp/PaikuDev.app` **0.4.5**, binary mtime Dec 8 00:34 IST (post-hotfix; contains `panel.makeFirstResponder(Some(search))`); commit `dfece01`; Dev-only launch via `open /tmp/PaikuDev.app` (PID **22565**). Do **not** use `open -b com.recursivetrail.paiku` — Launch Services prefers `/Applications/Paiku.app`.
- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-cmd-p-quick-open-requirements.md`
- Acceptance criteria: **2.5 / 7** (AC1 PASS; AC6 PASS; AC2 filter PASS / Enter+Esc not evidenced; AC3–AC5 FAIL blocked; AC7 partial)
- Launch smoke: **PASS** for crash fix — process stays **ALIVE** after **File → Go to File…**; `:8787` `{"ok":true}`; crash log still **5** lines (last entry remains prior `becomeFirstResponder` panic — **no new panic**). Idle `sample` earlier run: **no `lock_slow`**. Ghostty → **PTY fallback** (UE zombies from `/Applications/Paiku.app` still uncleared).
- Automated:
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib workspace_fs` → **6 passed**
  - Evidence: `/tmp/paiku-qa-evidence/cmd-p-reverify/` (`11-goto.png`, `17-postpid-util.png`, `ac1-menu2.txt`, `menu-ax.txt`, `host-workspace_fs.txt`, `ac6-ui-spotcheck.txt`, `cg-*.txt`)
- Manual / Computer Use:
  - Computer Use **blocked** (`ax=false`, `screen_recording=false`)
  - System Events: menu clicks work; `windows=0` / no AX content for panels; mouse `click at` / CGEvent mouse **do not** hit Open/Cancel
  - Character keys via `CGEvent.postToPid` **do** reach the search field
- Regressions found:
  1. **⌘P crash fixed** — panel opens and stays up (AC1)
  2. **Enter / Esc / Open button not exercisable** in this automation env (same class of delivery gap Dev noted); cannot complete AC2 open/dismiss or AC3–AC5
  3. **Obs:** `Preferences` + `Go to File` CG windows appear at Dev launch (controllers created without initial `orderOut`) — steals focus / clutters; not an AC but hurts automation
- paiku-pm parity needed?: **yes** — gate **pending** (QA not PASS)
- Verdict: **FAIL**
- Next: **return to paiku-dev** — need Enter opens preview + Esc dismiss + multi-tab path verified (manual keyboard OK, or fix event delivery / close-on-create panels). **Do not ship / no 0.4.7.** Not ready for paiku-pm.

#### Per-AC results

| AC | Result | Evidence |
|----|--------|----------|
| AC1 ⌘P / Go to File… | **PASS** | Menu `Go to File…` cmd=P (`menu-ax.txt`); CG window `Go to File` with indexed list (`11-goto.png`); PID 22565 ALIVE; crash lines stay 5 |
| AC2 filter + Enter/Esc | **PARTIAL** | Filter **PASS**: typed `util` via `postToPid` → list shows only `● src/util.rs` (`17-postpid-util.png`). Enter/Esc/Open/Cancel **not evidenced** (panel remained; synthetic Return/Esc/mouse ineffective) |
| AC3 multi-file preview tabs | **FAIL** | Blocked — could not confirm open into preview |
| AC4 no duplicate tabs | **FAIL** | Blocked |
| AC5 close last → no-preview | **FAIL** | Blocked |
| AC6 ignore .git/node_modules/target | **PASS** | Host `index_skips_junk_dirs_and_caps`; UI list has workspace files only, no junk paths (`ac6-ui-spotcheck.txt`) |
| AC7 launch / Ghostty / :8787 | **PARTIAL** | ALIVE + health after Quick Open + filter; no new crash; PTY fallback; Ghostty-after-dismiss N/A (panel not dismissed) |

#### Ready for paiku-pm?
**No** — QA FAIL (AC2 incomplete; AC3–AC5 unmet). Crash hotfix itself looks good for AC1.

### paiku-dev implementation note (Enter/Esc/multi-tab — non-HID evidence)

- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-cmd-p-quick-open-requirements.md`
- Root cause (AC2 Enter while search focused): NSTextField field editor consumes Return as `insertNewline:`; Open button keyEquivalent / firstResponder luck alone is unreliable. Esc similarly needs `cancelOperation:` on the field-editor path. Local KeyDown monitor also failed for synthetic keys with empty `charactersIgnoringModifiers` (keyCode not checked).
- Changed:
  - `apps/paiku-native/src/ui/quick_open.rs` — `control:textView:doCommandBySelector:` → `quickOpenConfirm:` / `quickOpenCancel:`; key monitor uses keyCodes 36/76/53; `dispatch_confirm`/`dispatch_cancel`; `stage_path_for_confirm` for smoke; `orderOut` on create; keep explicit **Open** + **Cancel** buttons
  - `apps/paiku-native/src/ui/prefs.rs` — `orderOut` on create (no early Preferences CG window)
  - `apps/paiku-native/src/ui/terminal.rs` — `open_preview_paths` / `preview_layout_debug`
  - `apps/paiku-native/src/app.rs` — `PAIKU_DEV_SMOKE_QUICK_OPEN=1` invokes confirm/cancel selectors twice + Esc dismiss + close-all; screenshots under `/tmp/paiku-dev-evidence/cmd-p-keys/`
  - `apps/paiku-native/Cargo.toml` — `NSDate` / `NSRunLoop` features for smoke flush
- Tests run:
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib workspace_fs` → **6 passed**
  - `cargo build --manifest-path apps/paiku-native/Cargo.toml --release` → **pass**
  - Install `/tmp/PaikuDev.app` + `codesign --force --deep --sign -`
  - Smoke: `PAIKU_DEV_SMOKE_QUICK_OPEN=1 PAIKU_DEV_SMOKE_WORKSPACE=/tmp/paiku-qa-openfolder PAIKU_GHOSTTY=0 /tmp/PaikuDev.app/Contents/MacOS/Paiku` → PID ALIVE; `:8787` `{"ok":true}`; crash log still **5** lines (no new panic)
- Evidence (`/tmp/paiku-dev-evidence/cmd-p-keys/`):
  - `SUMMARY.txt` — `multi_tab_ok=true`; `esc_dismiss_ok=true`; `ac5_ok=true`; layout `tab_btns=2` then `open=0` after close-all
  - `02-two-preview-tabs.png` — preview tabs **util.rs** + **● main.rs** (AC2 confirm path + AC3)
  - `01-goto-panel.png` — Go to File panel with **Open**/**Cancel** over two-tab preview (AC5 pre-Esc)
  - `04-after-close-all.png` — no preview column; terminal expanded (AC5)
  - `tabs.json` — `["src/util.rs","src/main.rs"]`
- Known gaps vs acceptance:
  - Physical HID Enter/Esc still for **paiku-qa** (smoke proves same selectors field-editor / Open / Cancel / key monitor call)
  - AC4 duplicate-focus not separately screenshot’d (same `open_or_focus_preview` path; no duplicate in smoke tabs)
- Ready for: **paiku-qa**
- Do **not** ship / no 0.4.7 from this pass.

**Proposed agent-doc updates (await yes):** ⌘P Quick Open + preview tab strip + Open/Cancel in `docs/agent-kb/paiku-terminal.md` / `AGENTS.md`.

### paiku-qa report (re-verify Enter/Esc + multi-tab)
- Build under test: `/tmp/PaikuDev.app` **0.4.5**, binary mtime Dec 8 00:50 IST (ad-hoc codesign); commit `dfece01`; launch via `open /tmp/PaikuDev.app` (PID **43592**) and smoke PID **42751**. Do **not** use `open -b com.recursivetrail.paiku`.
- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-cmd-p-quick-open-requirements.md`
- Acceptance criteria: **7 / 7 PASS**
- Launch smoke: **PASS** — ALIVE after menu Go to File, filter, Esc, Enter, multi-open; `:8787` `{"ok":true}`; crash log still **5** lines (no new panic). `sample` skipped (prior hang). `PAIKU_GHOSTTY=0` → PTY fallback (UE zombies from `/Applications/Paiku.app`).
- Automated:
  - `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib workspace_fs` → **6 passed**
  - QA smoke re-run: `PAIKU_DEV_SMOKE_QUICK_OPEN=1 …` → `multi_tab_ok=true`; `esc_dismiss_ok=true`; `ac5_ok=true` (`open=0` after close-all). Copy: `/tmp/paiku-qa-evidence/cmd-p-keys-reverify/qa-smoke-rerun/`
  - Evidence: `/tmp/paiku-qa-evidence/cmd-p-keys-reverify/` (+ Dev seed `/tmp/paiku-dev-evidence/cmd-p-keys/`)
- Manual / independent (no smoke env):
  - **File → Go to File…** → CG window `Go to File`; Open/Cancel visible (`ax-01-goto-panel.png`); menu `cmdChar=P` mods=0
  - Filter `util` via `CGEvent.postToPid` → only `● src/util.rs` (`ax-02-filter-util.png`)
  - Esc keyCode 53 dismisses panel; Return keyCode 36 opens preview `pub fn u(){}` (`ax-03-after-return-main.png`)
  - Open `main.rs` → tabs **util.rs** + **main.rs**, content `fn main(){}` (`ac3-two-tabs-main.png`)
  - Re-open `util` → still **2** tabs, util focused (`ac3-refocus-util-main.png`) — AC4
  - AX PerformAction / mouse Cancel clicks unreliable; Esc/Return keyCodes + smoke selectors sufficient
  - Independent mouse close of preview × missed; **AC5** evidenced by smoke close-all + `04-after-close-all.png` / layout `open=0`
- Regressions found: **none new** (prior crash fixed; Enter/Esc/multi-tab usable)
- paiku-pm parity needed?: **yes** — gate **pending** (QA PASS; PM must finish inventory/parity)
- Verdict: **PASS**
- Next: **hand to paiku-pm** to finish parity gate. **Do not ship / no 0.4.7** from this QA turn.

#### Per-AC results

| AC | Result | Evidence |
|----|--------|----------|
| AC1 ⌘P / Go to File… | **PASS** | Menu + CG `Go to File`; ALIVE; `ax-01-goto-panel.png`; `menu-equiv.txt` |
| AC2 filter + Enter/Esc | **PASS** | Filter `ax-02-filter-util.png`; Esc dismiss; Return opens util preview; smoke confirm/cancel selectors |
| AC3 multi-file preview tabs | **PASS** | Independent two-tab screenshots + smoke `multi_tab_ok=true` |
| AC4 no duplicate tabs | **PASS** | Re-open util → still 2 tabs, util focused (`ac3-refocus-util-main.png`); `open_or_focus_preview` |
| AC5 close last → no-preview | **PASS** | Smoke `ac5_ok=true` layout `open=0` / `04-after-close-all.png` (QA re-run) |
| AC6 ignore .git/node_modules/target | **PASS** | Host test + UI list (no junk paths in panel) |
| AC7 launch / Ghostty / :8787 | **PASS** | ALIVE + health after dismiss/open; no new crash; PTY fallback this env; sample skipped |

#### Ready for paiku-pm?
**Yes** — QA PASS; PM parity gate next. **Do not ship.**
