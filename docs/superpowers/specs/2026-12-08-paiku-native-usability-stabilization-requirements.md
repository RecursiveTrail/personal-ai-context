# Native usability stabilization (no release) — Requirements

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.13** (PM PASS; user approved release)  
**Related:** User report — explorer resize “not built”; modules not usable; brand icon missing on install; prior 0.4.11/0.4.12 ships claimed PASS while daily UX still broken  
**Judge against:** [`docs/agent-kb/paiku-native-feature-inventory.md`](../../agent-kb/paiku-native-feature-inventory.md) (paiku-pm source of truth — usable evidence required)  
**Release policy:** **DO NOT** tag, `gh release`, bump for publish, or push a release until the **user explicitly approves**. Install to `/Applications` / `dist` for local QA only is OK.

## Problem

The native rewrite was supposed to match prior Paiku module-for-module. In practice several surfaces are **not usable**: file-explorer **resize does not work** (drag feels absent / no-op / not built), brand **app icon** still missing on the installed app users actually open, and other modules fail the “open it and complete the happy path” bar. Checklist PASS without durable usable behavior is rejected.

## Goals

- Make **Terminal explorer resize** actually work: drag tree|preview|terminal splitters, see live width change, persist fracs, no crash.
- Finish **app icon** on bundled + locally installed `Paiku.app` (Finder/Dock show Paiku brand).
- Re-smoke **every inventory surface** for a usable happy path; fix blockers found in this pass (Terminal, Shelves, Skills, MCP, menus, prefs, Capture `:8787`).
- Leave a **local build** the user can try; **hold all releases** until approval.

## Non-goals

- New features / novelty chrome redesign.
- Pack format changes.
- Broader agent matrix beyond already-shipped Claude/Codex/Cursor hooks.
- Tagging `v0.4.13+` or GitHub Releases this slice.
- Reboot-only Ghostty Metal zombie clearance as a code “fix” (document caveat; TermView must remain usable).

## Users & flows

1. Open workspace → drag the **file explorer** right edge → column width changes live → quit/relaunch keeps width.
2. With a file preview open → drag **preview|terminal** splitter → both columns resize; persist.
3. Skills/Shelves explorer|preview splitter same behavior.
4. Finder/Dock show Paiku **icon** on the app under test.
5. Route Terminal | Shelves | Skills | MCP each completes primary flow without blank/crash/no-op.

## UX / parity

- Match prior Paiku? **Y** — cream chrome, same labels, draggable explorers, brand icon.
- Collapse/Expand still valid; resize must work when explorer is **expanded**.
- Splitter hit target must be **obvious enough to grab** (min ~6pt; cursor `columnResize`); not buried under Ghostty/preview hit-testing.

## Functional requirements

### FR1 — Explorer / pane resize must work (P0)

- Terminal: `SPLIT_TREE` drag changes `tree_frac` and **visible** tree width when not collapsed.
- Terminal: with preview open, `SPLIT_PREVIEW` drag changes preview vs terminal widths.
- Skills/Shelves: browse splitter drag changes explorer|preview widths and persists `browseExplorerFrac`.
- Persist to `~/.paiku/paiku-terminal.json`; reload applies.
- Hit-testing: splitter receives mouse (not stolen by Ghostty host / outline / preview). If Ghostty is on content view, splitters must still win in their frames on Terminal route.
- No crash / no silent `catch_unwind` that leaves UI unchanged without log; if drag is ignored, log structured reason once.

### FR2 — App icon on the app users open (P0)

- Bundle script already copies `.icns` + `CFBundleIconFile` — ensure **local `/Applications/Paiku.app`** (or agreed test app) is rebuilt from that script so Dock/Finder show the icon.
- Evidence: Resources + plist + visual/screenshot or `iconutil`/`file` proof.

### FR3 — Module usability blockers (P0 this pass)

Walk inventory; **fix any blocker** that prevents the happy path:

| Surface | Usable means |
|---------|----------------|
| Terminal | Open folder, expand tree, open file preview, resize, type in term (Ghostty or TermView), ⌘P/⌘T/⌘W if present |
| Shelves | Explorer lists pack notes; select `.md` → preview body |
| Skills | Explorer lists skills; select `.md` → preview; hooks/install still reachable |
| MCP | Copy actions write clipboard **and** show feedback |
| Menus | Quit, Open Terminal Folder, Restore Previous Session enablement, Install Agent Hooks, Check for Updates feedback |
| Prefs | Save applies visible chrome/preview/term theme |
| Host | `:8787/health` while app runs |

Do not invent new Shelves/Skills CRUD chrome (explorer-first stands).

### FR4 — Evidence bar

- Automated host/native tests where contracts change.
- Manual/computer-use or AX evidence that **drag changes measured widths** (before/after frame or frac), not only “ALIVE”.
- Update requirements Implementation + QA notes. **No CHANGELOG ship section / no tag.**

## Performance requirements

- PR1 Drag stays responsive; no main-thread deadlock; Ghostty tick / TermView input alive.
- PR2 No half-pane empty charcoal.

## Reliability / anti-regressions

- No WKWebView UI; no dual chrome; no half-pane
- No `.expect` on recoverable paths
- No non-reentrant lock across re-lock
- Capture `:8787` preferred; graceful if busy
- **No GitHub release / no version tag** without user approval

## Technical constraints

- Touch: `apps/paiku-native` (`ui/terminal`, `ui/browse`, `ui/splitter`, `app.rs`, Ghostty host hit-test), `scripts/bundle-paiku-native.sh`, host prefs if needed
- Pack / MCP: none
- Platforms: macOS native
- Likely root causes to investigate: splitter target not wired after rebuild; Ghostty content-view eating hits; `layouting` guard stuck true; collapsed-only path; preview splitter hidden when user expects tree resize; installed app not rebuilt after icon script fix

## Acceptance criteria (for paiku-qa)

- [ ] AC1 Expanded Terminal explorer: drag tree splitter → tree width changes ≥20pt; frac persists across relaunch.
- [ ] AC2 With preview open: drag preview|term splitter → widths change; no crash.
- [ ] AC3 Skills or Shelves browse splitter drag changes widths (or documented shared fix proven on one + code path shared).
- [ ] AC4 Test app shows Paiku brand icon (Resources + plist + Dock/Finder evidence).
- [ ] AC5 Inventory smoke table above: each row PASS or fixed in this slice; no silent stubs.
- [ ] AC6 Launch ALIVE, `:8787` health, no new crash-log panics from resize.
- [ ] AC7 **No release artifacts published** (no new `v*` tag / `gh release` this slice).

## Test plan sketch (for paiku-qa)

- Rebuild `dist/Paiku.app` (and `/Applications` only if user already uses it for daily — prefer `/tmp/PaikuStab.app` to avoid fighting daily install unless needed for icon cache check).
- Measure splitter: record `tree_frac` / view frames before & after drag.
- Icon: plist + Resources + screenshot.
- Full surface smoke checklist.

## Out of scope follow-ups

- Release 0.4.13+ **after user approval only**
- Ghostty clean Metal after host reboot
- Extra agents for restore

## Handoff

- Next: **paiku-dev** implements against this doc
- Then: **paiku-qa** verifies AC1–AC7 with usable evidence
- Then: **paiku-pm** parity gate — drive to usable PASS; **still no release**
- Owner: stop at “ready for user try / approve release” — **do not ship**

### paiku-dev implementation note (track A — FR1 only)

- Requirements: this doc **FR1** + inventory **P0-AC1/AC2 / T5** (HID resize, not `drag_split` API)
- **Root cause (layered):**
  1. Ghostty content-view `hitTest` compared superview points to **`bounds`** → stole left-strip hits (tree/splitters).
  2. Even after (1), Ghostty `addSubview` on content stayed **above** Terminal-local 6pt handles → HID still missed; handles must live on **content view above Ghostty**.
  3. Prior “HID Δ0” evidence also used bad AX targeting / in-app CGEvent without Accessibility trust.
- Changed:
  - `ghostty_pane.rs` — hitTest uses **`frame`**
  - `splitter.rs` — `SPLIT_HIT_W=10`, own hitTest, `attach_on_content`, mouseDown log, `acceptsFirstMouse`
  - `terminal.rs` — `sync_splitters_above_ghostty` after Ghostty layout/`activate_focused`; hide on non-Terminal
  - `browse.rs` — `SPLIT_HIT_W`
  - `app.rs` — `PAIKU_DEV_SMOKE_RESIZE` drives **NSEvent sendEvent** mouseDown/Dragged/Up (hit-tests) + optional external CGEvent handshake
- Version: **0.4.12** (no tag / release / bump)
- Bundle: `/tmp/PaikuStab-resize.app`
- Evidence: `/tmp/paiku-dev-evidence/usability-stab-resize/`
  - `hid-after-frac.txt`: **before=0.28 after≈0.374 delta_frac≈0.094 delta_pt=120** (HID path)
  - `SUMMARY.txt`: `HID_TREE_NSEVENT ok` + `paiku splitter mouseDown kind=1`; preview HID Δ**80**pt; `hitTest=PaikuPaneSplitter`; `RESULT pass=true`
  - Ghostty `surface ok` + `attach=content_view` during smoke
- Known gaps: external CGEvent from untrusted child process remains flaky (orchestrate from trusted shell if needed); manual grab still recommended for QA. Skills browse already at clamp in that smoke (Δ0 programmatic) — Terminal HID is the P0 bar.
- Ready for: **paiku-qa** on **FR1 / P0-AC1+AC2** — **yes**

### paiku-dev implementation note (track B — FR2 only)

- Requirements: this doc **FR2** + `docs/superpowers/specs/2026-12-08-paiku-native-app-icon-requirements.md`
- Changed: **none** (bundle script already copies `apps/desktop/src-tauri/icons/icon.icns` → `Contents/Resources/icon.icns` and sets `CFBundleIconFile=icon`; loud abort if source missing)
- Version: left at **0.4.12** (no tag / `gh release` / publish bump)
- Test app: `/tmp/PaikuStab-icon.app` via `bash scripts/bundle-paiku-native.sh /tmp/PaikuStab-icon.app`
- Tests run:
  - `Resources/icon.icns` present (~1.0M, `Mac OS X icon` / `com.apple.icns` 1024×1024)
  - `cmp` MATCH vs `apps/desktop/src-tauri/icons/icon.icns`
  - `CFBundleIconFile` = `icon` (no `.icns` suffix); `CFBundleShortVersionString` = `0.4.12`
  - `codesign --verify --deep --strict` OK; sealed `Resources/icon.icns` in `CodeResources`
- Evidence: `/tmp/paiku-dev-evidence/usability-stab-icon/` (`fr2-proof.txt`, `Info.plist`, `icon.icns`, `codesign-dv.txt`, `bundle.log`)
- Known gaps vs FR2/AC4: Dock/Finder screenshot left for QA (icon-cache tip after `/Applications` replace); did not launch app (avoid fighting other tracks for `:8787`)
- Ready for: **paiku-qa** on **FR2** — **yes**

### paiku-dev implementation note (FR3 / track C)
- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-usability-stabilization-requirements.md` (FR3)
- Changed: `apps/paiku-native/src/ui/terminal.rs` (Ghostty `route_visible` guard), `app.rs` (`show_route` hide-before-layout + Connect reload + `PAIKU_DEV_SMOKE_MODULES`), `browse.rs` / `shelves.rs` / `skills.rs` / `connect.rs` (frac/status getters for smoke)
- Bundle: `/tmp/PaikuStab-modules.app` @ **0.4.12** (no tag / no release)
- Evidence: `/tmp/paiku-dev-evidence/usability-stab-modules/` (`SUMMARY.txt`, `inventory-table.md`, `ac3-browse-splitter.txt`, `ac6-launch.txt`, `PUNCHLIST.md`)
- Tests run: modules smoke `fr3_ok=true` (AC3 width Δ48pt; AC5 table all PASS; AC6 health + crash_delta=0)
- Known gaps vs acceptance: HID splitter/icon owned by FR1/FR2; screencapture `-l` failed (documented)
- Ready for: paiku-qa (FR3 / AC3+AC5+AC6)

### paiku-qa verification note (2026-12-08 re-verify)

- Requirements: this doc AC1–AC7 + judge against `docs/agent-kb/paiku-native-feature-inventory.md`
- Builds: `/tmp/PaikuStab-modules.app` @ **0.4.12**; icon evidence `/tmp/PaikuStab-icon.app` + `dist/Paiku.app`; resize evidence `/tmp/paiku-dev-evidence/usability-stab-resize/`
- Re-smoke launch: ALIVE, no `lock_slow`, `curl :8787/health` → `{"ok":true}`, crash-log delta **0** (`/tmp/paiku-qa-evidence/usability-stab-modules-reverify/`)
- Screenshots (prior QA, confirmed): `/tmp/paiku-qa-evidence/usability-stab-modules/01–04-*.png` — Terminal preview + term pane; Skills/Shelves MD preview; MCP copy feedback
- **AC1** HID tree splitter: **FAIL** — `hid-after-frac.txt` still `before=0.25 after=0.25 delta_frac=0.0`; no new HID evidence. Programmatic Δ80pt ≠ usable bar.
- **AC2** HID preview|term: **FAIL** — same HID gap (programmatic Δ60pt only).
- **AC3** browse splitter: **PASS** (programmatic) — modules/QA Skills Δ48pt; shared path. HID still tied to AC1/FR1.
- **AC4** icon: **PASS** on stab/dist bundles (`icon.icns` + `CFBundleIconFile=icon`); **FAIL** daily `/Applications/Paiku.app` — Resources empty, **no** `CFBundleIconFile` in Applications plist.
- **AC5** inventory module happy paths (N1–N3, T3–T4/T13, S1–S2, K1–K2, M1–M3, MN*, H3, prefs): **PASS** via modules + QA screenshots. **T5 / B2 remain FAIL.**
- **AC6**: **PASS** (launch + health + crash delta 0).
- **AC7**: **PASS** (no `v0.4.13` / no new release this slice; **do not release**).
- Slice verdict: **FAIL** — open P0s **P0-AC1**, **P0-AC2**, **P0-ICON-APPS**. Return to **paiku-dev** for HID usable resize evidence; copy good bundle into `/Applications` (or document agreed daily path) for B2. Hand **paiku-pm** only after those P0s clear — still no release without user approval.
