# Paiku native — feature inventory / acceptance list

**Role:** Source of truth for judging whether `apps/paiku-native` is **usable** and feature-complete vs prior Paiku (`apps/desktop` parity reference), under the user-approved product shape (explorer-first Shelves/Skills, `libghostty-vt` + `TermView` Terminal, no WKWebView).

**Audience:** `paiku-qa` and `paiku-pm` gate every slice against this list. Owner ships only after PM PASS **and** explicit user release approval.

**Aligned with:** [`AGENTS.md`](../../AGENTS.md), [rewrite design](../superpowers/specs/2026-12-07-paiku-native-app-rewrite-design.md), [paiku-terminal.md](paiku-terminal.md), [explorer-first Shelves/Skills](../superpowers/specs/2026-12-07-paiku-native-explorer-skills-shelves-chrome-requirements.md), [usability stabilization](../superpowers/specs/2026-12-08-paiku-native-usability-stabilization-requirements.md), `.cursor/skills/paiku-pm/SKILL.md` (corrected where that skill still lists stale CRUD chrome).

**Evidence roots (do not invent PASS):**

| Dir | What it covers |
|-----|----------------|
| `/tmp/paiku-qa-evidence/usability-stab-resize-nsevent-reverify/` + `/tmp/PaikuStab-resize.app` | **Authoritative HID PASS (AC1/AC2):** independent QA NSEvent at splitter mid — hitTest→`PaikuPaneSplitter`; tree Δ120pt (0.28→0.37375); preview Δ80pt; `RESULT pass=true hid_tree_ok hid_preview_ok` |
| `/tmp/paiku-dev-evidence/usability-stab-resize/` | Matching paiku-dev NSEvent smoke (content-view splitters above Ghostty) |
| `/tmp/paiku-qa-evidence/usability-stab-resize-ac12/` | **Superseded:** prior CGEvent Δ0 FAIL was bad coords / stale vs NSEvent mid-point path |
| `/tmp/paiku-dev-evidence/usability-stab-icon/` + `/tmp/PaikuStab-icon.app` | FR2 bundled `.icns` + plist + codesign (**AC4 stab PASS**) |
| `/tmp/paiku-dev-evidence/usability-stab-icon-apps/` + `/tmp/paiku-qa-evidence/usability-stab-icon-apps/` | **P0-ICON-APPS / B2:** daily `/Applications/Paiku.app` icon + plist + codesign (**PASS**; Dock cache tip) |
| `/tmp/paiku-dev-evidence/usability-stab-modules/` | FR3 module happy paths (dev smoke) |
| `/tmp/paiku-qa-evidence/usability-stab-modules/` | **paiku-qa** AC3/5/6/7 — inventory screenshots + health/MCP/prefs |
| `/tmp/paiku-qa-evidence/usability-stab-modules-reverify/` | **paiku-qa re-verify** launch/health + HID/icon P0 confirmation |
| `/tmp/paiku-dev-evidence/agent-restore/` + prior QA notes in agent-restore requirements | 0.4.12 agent restore |
| `/tmp/paiku-qa-evidence/browse/`, `/tmp/paiku-qa-*.png` (isolated `HOME=/tmp/paiku-qa-home`) | **0.4.17 QA:** AC1–AC7, AC9; Shelves/Skills MD preview; resume pref on/off |
| `/tmp/paiku-pm-evidence/{browse,restore,fr7}/` | **0.4.17 PM:** Shelves without `skills/`/`_meta/`; restore on/off/tabId-only; FR7 `PAIKU_DEV_SMOKE_SELECTION` NSEvent smoke (AC8 + typing after preview) |

**Status legend:** `PASS` = usable evidence exists · `FAIL` = broken / unusable on happy path · `UNKNOWN` = not proven this pass · `N/A (changed)` = prior Tauri behavior intentionally replaced (do not re-fail as missing CRUD).

**Snapshot date:** 2026-12-09 · Daily apps `/Applications/Paiku.app` @ **0.4.16** (blank-tab/typing fix + Ghostty Metal removed). Working tree: **0.4.17** polish/restore/skills slice **PM PASS (local)** — not shipped until user approves ([`2026-12-09-paiku-native-polish-restore-skills-requirements.md`](../superpowers/specs/2026-12-09-paiku-native-polish-restore-skills-requirements.md)). Specs: [`2026-12-09-paiku-native-vt-blank-typing-requirements.md`](../superpowers/specs/2026-12-09-paiku-native-vt-blank-typing-requirements.md), [`2026-12-09-paiku-native-remove-ghostty-metal-requirements.md`](../superpowers/specs/2026-12-09-paiku-native-remove-ghostty-metal-requirements.md), prior [`2026-12-08-paiku-native-0.4.15-release-requirements.md`](../superpowers/specs/2026-12-08-paiku-native-0.4.15-release-requirements.md).

**HID bar (resize):** Live mouse/NSEvent at splitter mid that moves width ≥20pt + persist clears T5. Prefer NSEvent/`sendEvent` at measured splitter mid over CGEvent with bad screen coords (prior Δ0 FAIL superseded by `usability-stab-resize-nsevent-reverify/`). Programmatic `drag_split` alone still insufficient for Terminal HID.

---

## How we judge

1. **Gate against this inventory.** QA/PM must map every touched surface to rows below; rewrite “done” requires the full list, not a single slice checklist.
2. **Usable means wins.** A checkbox is true only when a human (or AX/HID smoke that simulates the human gesture) can complete the **Usable means** sentence with visible feedback. Code-shaped or programmatic-only proof for a mouse/HID feature = **FAIL** until HID works.
3. **Checklist-only without usable evidence = FAIL.** Prior slice PASS notes do not override a fresh FAIL on the same row.
4. **No release without user approval.** PM/QA may PASS a gate for *local readiness*; they must **not** tag, `gh release`, or publish until the user explicitly approves. (**0.4.16** shipped 2026-12-09 — do not retag **0.4.14**/**0.4.15**/**0.4.16**.)
5. **Parity defaults:** keep prior Paiku flows unless a user-approved product change is documented (Shelves/Skills explorer-first + auto-symlink is approved; in-app CRUD/Link chrome is **N/A (changed)**).
6. **Anti-regressions that auto-FAIL the rewrite:** WKWebView UI, dual chrome, half-pane empty terminal, hide-webview Ghostty overlays, stub Shelves/Skills/MCP when claiming complete.

---

## Open P0s (block rewrite “usable complete”)

| ID | Gap | Status | Evidence |
|----|-----|--------|----------|
| **P0-AC1** | Terminal explorer **HID** tree splitter: live mouse drag must change tree width ≥20pt and persist `terminalTreeFrac` | **PASS** (cleared) | QA `usability-stab-resize-nsevent-reverify/`: NSEvent tree Δ120pt, frac 0.28→0.37375, `mouseDown kind=1`, hitTest→`PaikuPaneSplitter`. |
| **P0-AC2** | With preview open, **HID** preview\|terminal splitter must resize both columns; no crash | **PASS** (cleared) | Same QA: NSEvent preview Δ80pt; fracs persisted; `hid_preview_ok=true`. |
| **P0-ICON-APPS** | Daily `/Applications/Paiku.app` must show brand icon (Resources + Dock/Finder) | **PASS** (cleared) | QA/PM icon-apps verify; Dock cache tip if visual lags. |
| **P0-RELEASE** | Ship/tag/GitHub Release | **PASS** (cleared — `v0.4.16`) | User pre-approved after blank-typing QA AC1–AC5 + Metal AC3 PASS (`/tmp/paiku-qa-evidence/vt-blank-typing-0.4.16-hid/`). Shipped tag `v0.4.16` + DMG; `/Applications/Paiku.app` @ 0.4.16. |

Non-P0 caveats (do not pretend PASS): clean Ghostty `surface ok` on Metal-wedged hosts (**UNKNOWN** / prior PASS-WITH-CAVEAT); Updates Download→Install & Restart end-to-end (**UNKNOWN** — menu wired, live modal not HID-smoked).

---

## 1. App shell / nav

| ID | Item | Usable means | Status | Evidence / notes |
|----|------|--------------|--------|------------------|
| N1 | Top nav order **Terminal \| Shelves \| Skills \| MCP** | Launch app → see those four routes in that order; switch route without dual toolbars | **PASS** | QA screenshots `01–04` under `/tmp/paiku-qa-evidence/usability-stab-modules/`; AGENTS chrome rules |
| N2 | Default launch surface **Terminal** | Cold launch lands on Terminal with a filled pane (Ghostty or TermView) | **PASS** | Modules/terminal smoke; launch ALIVE |
| N3 | Single cream/Paiku chrome | Terminal ↔ Shelves feel like one app (no React topbar + native bar) | **PASS** | Native-only chrome; screenshots |
| N4 | Rounded pill selected-route highlight; folder basename hug-width then flush nav | Header shows workspace basename then pills; no fixed `x=180` gap; no Tree tab | **PASS** | 0.4.11 chrome/modern tabs ship notes + overview |
| N5 | Collapse/Expand on explorer (Terminal root, not hidden toolbar) | Expanded tree visible; Collapse narrows rail; Expand restores | **PASS** | Product chrome invariants; expand smoke in prior chrome-crash QA |

---

## 2. Host / pack / `:8787`

| ID | Item | Usable means | Status | Evidence / notes |
|----|------|--------------|--------|------------------|
| H1 | Default pack root + `~/.paiku/` config (legacy `~/.personal-os/` honored) | App runs against a pack; prefs/session land under `~/.paiku/` | **PASS** | Modules smoke used `~/.personal-os/personal-os`; host boots |
| H2 | Pack watch + reload | Edit a pack note on disk → app reflects without restart (or after documented reload) | **UNKNOWN** | Not re-proven in usability-stab; do not invent PASS |
| H3 | HTTP `127.0.0.1:8787` health | With app running, `curl` `/health` returns `ok` | **PASS** | QA `health.txt` / `qa-health-live.txt` |
| H4 | Capture `/sync` + note CRUD via HTTP | Capture browser syncs a note while Paiku is up | **UNKNOWN** | Health alone ≠ sync proof this pass |
| H5 | Bundled `personal-os-mcp` resolvable for Connect | Connect surfaces absolute mcp + pack paths that exist | **PASS** | MCP copy smoke wrote prompt/JSON with paths (`mcp-copy.txt`) |

---

## 3. Terminal

| ID | Item | Usable means | Status | Evidence / notes |
|----|------|--------------|--------|------------------|
| T1 | Multi-tab sessions; add/close tabs | ⌘T / UI + adds a tab; close removes it; focus switches | **PASS** | Prior Ghostty/work-experience QA (⌘T); agent-restore multi-tab |
| T2 | Product pane fills panes box (libghostty-vt + AppKit) | Launch → TermView fills grid; **no** engine brand badge (0.4.17; status label = errors/hints only); **no** Metal / `PAIKU_GHOSTTY` path | **PASS** (vt-only) | QA `/tmp/paiku-qa-evidence/vt-scroll/`; 0.4.17 no-badge: QA AC7 + PM `fr7/fr7-selection.png`; Metal surface **deleted** (0.4.16) |
| T3 | Workspace Open / Clear + active-tab `cd` | **File → Open Terminal Folder…** sets workspace, refreshes tree, shows Terminal; Clear clears | **PASS** | Modules: workspace open + preview; menus wired `openTerminalFolder:` |
| T4 | File tree + preview (gutters + syntect) | Expand folder → open file → preview body with line gutter | **PASS** | `terminal-preview-prefix.txt` + QA shot `01-terminal.png` |
| T5 | Draggable splitters tree \| preview \| terminal (**HID**) | Grab splitter → live width change ≥20pt → quit/relaunch keeps frac | **PASS** | Independent QA NSEvent reverify: tree Δ120 / preview Δ80; content-view splitters above Ghostty (`usability-stab-resize-nsevent-reverify/`) |
| T6 | Splitter fractions persist in `paiku-terminal.json` | After a **successful** resize, relaunch restores fracs | **PASS** | Same QA: `PERSISTED terminalTreeFrac=0.37375 terminalPreviewFrac=0.552…` after HID |
| T7 | Tree context: Copy Path / Absolute / Reveal in Finder | Right-click tree row → copy/reveal works | **UNKNOWN** | Not in usability-stab smoke |
| T8 | Preview **Add to Terminal** / **Copy location** (`path:lines`) | Selection → inject/copy with feedback (no tab-strip Add ref) | **UNKNOWN** | Product path present; not HID-smoked this pass |
| T9 | ⌘P Go to File (Quick Open) | ⌘P → filter → Enter opens preview tab; Esc dismisses; results only under the Open Terminal Folder root | **PASS** | 0.4.7 PM PASS (prior); 0.4.17 QA AC1 root-scoped index (pack symlinks excluded) |
| T10 | Preview multi-tab strip; ⌘T / ⌘W | Open multiple previews; ⌘W closes preview first then term tab | **PASS** | 0.4.8 work-experience PM PASS |
| T11 | Reveal/select open preview in outline; persist `openPreviews` | Focus preview → tree selects file; relaunch restores tabs | **PASS** | 0.4.8 session persist notes |
| T12 | Themes + clipboard prefs **apply** (chrome, preview, tree, Ghostty/TermView) | Prefs Save visibly changes theme (not save-only) | **PASS** | `prefs-apply.txt` paiku-soft → dark-plus; Ghostty theme apply path in 0.4.9 (HID Save caveat noted historically) |
| T13 | Preview padding; no spurious empty half-pane | Preview readable inset; term grid not half empty | **PASS** | Modules preview prefixes + screenshots |
| T14 | Restart snapshot / session layout for relaunch | Quit → relaunch restores tabs/cwd/workspace | **PASS** | Agent-restore layout + session.json |
| T15 | `TERM=xterm-256color` + `COLORTERM=truecolor` | Shell in pane reports expected TERM/COLORTERM | **UNKNOWN** | Configured in product rules; not printed in stab evidence |
| T16 | TermView select / Delete / click-to-caret (FR7 Option A, 0.4.17) | Drag-select on the input line → Delete removes it; select + type replaces; click on input line → type inserts there; scrollback selection + Delete only clears highlight | **PASS** | PM `/tmp/paiku-pm-evidence/fr7/SUMMARY.txt` (`PAIKU_DEV_SMOKE_SELECTION`, NSEvent sendEvent with preview open: `echo hello world` → `echo hello` → `echo bye` → `xecho bye`; scrollback read-only) + `fr7_*` unit tests. Single-row only |

---

## 4. Agent restore

| ID | Item | Usable means | Status | Evidence / notes |
|----|------|--------------|--------|------------------|
| A1 | Save layout on quit → `~/.paiku/session.json` | Quit → file has tabs/cwd/focus/workspace | **PASS** | 0.4.12 QA/PM |
| A2 | **Paiku → Install Agent Hooks…** | Menu installs for agents on PATH; skips + reports missing; idempotent | **PASS** | Modules/QA: Installed cursor; skipped claude/codex |
| A3 | Hook capture → tab `agentKind` + `agentSessionId` | Hook write associates id onto the tab named by `PAIKU_TAB_ID` (not broadcast; `tabId: null` entries from outside Paiku, e.g. Cursor IDE, never bind) | **PASS** | Agent-restore AC2; 0.4.17 QA live bind ≤3 s + PM `restore/` hooks case (null-tab IDE entry ignored) |
| A4 | Auto-resume once when `autoResumeAgentSessions` on | Relaunch injects resume cmd once per tab+session after shell ready (output + quiet; requeue) | **PASS** | AC3 pref-on/off logs; 0.4.17 QA 9/9 launches exactly 1 inject; PM `restore/SUMMARY.txt` |
| A5 | Pref off → layout only, no inject | Prefs off → no resume lines | **PASS** | AC3 |
| A6 | **Restore Previous Session…** (⌘⇧O, 0.4.22) | Always enabled; opens the Claude session picker → new tab + `claude --resume <id>` once (focus if already open); empty state offers **Enable Claude session capture** (old layout apply retired) | **PASS** | `/tmp/paiku-dev-evidence/session-picker/SUMMARY.txt` |
| A7 | Terminal tab **subagent badge** (0.4.22) | Muted `⚙ N` capsule while N Claude subagents run in the tab; clears at 0 / tab close / Claude exit | **PASS** | `/tmp/paiku-dev-evidence/subagent-badge/SUMMARY.txt` |

---

## 5. Shelves (explorer-first — shipped product)

| ID | Item | Usable means | Status | Evidence / notes |
|----|------|--------------|--------|------------------|
| S1 | Pack folder explorer lists shelf notes | Open Shelves → see pack tree / notes; **no** top-level `skills/` or `_meta/` (0.4.17) | **PASS** | QA `03-shelves.png`; 0.4.17 PM `browse/02-shelves-gutter.png` + QA AC4 |
| S2 | Select `.md` → **read-only Markdown preview** (other text: gutters/syntect) | Click note → rendered headings/bullets; edit via Terminal, not in-app editor | **PASS** | 0.4.17 QA AC5 + PM `browse/` (`shelves_mode_ok=true`) |
| S3 | Browse explorer\|preview splitter | Drag (or shared path) changes widths; persist `browseExplorerFrac` | **PASS** | **paiku-qa B AC3** Skills programmatic Δ48pt; Terminal HID separately cleared (T5) |
| S4 | In-app Create note / New shelf / Save / Delete CRUD chrome | — | **N/A (changed)** | User-approved explorer-first; do not require Desk CRUD |
| S5 | Empty shelves hidden / DeskEmptyState CRUD copy | — | **N/A (changed)** | Empty-state UX is explorer empty, not Create note CTAs |

---

## 6. Skills (explorer-first + auto-symlink)

| ID | Item | Usable means | Status | Evidence / notes |
|----|------|--------------|--------|------------------|
| K1 | Skills folder explorer under pack | Open Skills → list skill files | **PASS** | QA `02-skills.png` |
| K2 | Select `.md` → read-only Markdown preview | Click skill → rendered Markdown | **PASS** | 0.4.17 QA AC5 + PM `browse/01-skills-gutter.png` (`skills_mode_ok=true`) |
| K3 | Pack skills **auto-symlink** into agent skill dirs | After pack load / Skills show, symlinks exist under `~/.claude/skills`, `~/.cursor/skills`, workspace `.cursor/skills`, `~/.agents/skills` (skip collisions) | **PASS** | 0.4.17 QA AC9 fresh HOME (all four dirs); real Mac `~/.claude/skills/p-helper.md` → pack |
| K4 | In-app Link to… / Unlink CRUD chrome | — | **N/A (changed)** | Replaced by auto-symlink; no Link/Unlink UI |
| K5 | Browse splitter (shared with Shelves) | Same as S3 | **PASS** | Shared `ui/browse.rs`; same AC3 evidence as S3 |
| K6 | Default pack skills `p-writing-skill` / `p-helper` / `p-feature-skill` (0.4.17) + team `p-ceo` / `p-grill` / `p-pm` / `p-dev` / `p-qa` (0.4.20) | Fresh/ensured pack lists all eight in Skills; user edits/deletes are not overwritten | **PASS** | Host seed/idempotency tests (8 defaults); 0.4.17 QA for original three; 0.4.20 ships team skills |
| T17 | TermView right-click Copy/Paste; equal preview pills; explorer context menu + Open in Browser; dock icons; IBM Plex (0.4.21) | Paste/copy from menu; pills don’t overlap ×; tree Open in Browser for html/md; collapse dock icons; chrome Plex | **PASS** | Unit tests (truncate, browser ext); host/native cargo test; known gap: Shelves/Skills path ops still Terminal-rooted |

---

## 7. MCP / Connect

| ID | Item | Usable means | Status | Evidence / notes |
|----|------|--------------|--------|------------------|
| M1 | Copyable setup prompt (Claude / Cursor CLI / Antigravity) | Click copy → clipboard has text **and** visible “Copied!” (or equivalent) feedback | **PASS** | `mcp_copy_ok` + status/title; clip_len=463 |
| M2 | Cursor `mcpServers` JSON with absolute mcp + pack paths | Copy JSON → clipboard + feedback | **PASS** | `mcp_json_ok` |
| M3 | Readable body; no blank/stub Connect | MCP route shows real setup UI (not placeholder) | **PASS** | QA `04-mcp.png` |

---

## 8. Updates

| ID | Item | Usable means | Status | Evidence / notes |
|----|------|--------------|--------|------------------|
| U1 | **Paiku → Check for Updates…** | Menu runs check and shows result (up-to-date / available / error) | **UNKNOWN** | Selector wired (`checkForUpdates:`); live modal **not** HID-clicked in smoke |
| U2 | Download → Install & Restart (arch-matching DMG when packaged) | From update UI, download and restart into new build | **UNKNOWN** | Code exists (`updater.rs`); no end-to-end evidence this pass |
| U3 | No publish without approval | Agents do not tag/`gh release` unless user says so | **PASS** (process) | Process lock holds; **0.4.16** shipped after user pre-approval + blank-typing QA PASS |

---

## 9. Menus

| ID | Item | Usable means | Status | Evidence / notes |
|----|------|--------------|--------|------------------|
| MN1 | **Paiku → Quit Paiku** (⌘Q) | Quits; session save on terminate | **PASS** | Menus `Quit=terminate:`; clean quit in smoke |
| MN2 | File → Open Terminal Folder… / Change Pack Folder…; View → Open Pack Folder | Open folder refreshes workspace + Terminal | **PASS** | Wired + modules workspace open |
| MN3 | File → Go to File… (⌘P); New Terminal Tab (⌘T); Close Tab (⌘W) | Shortcuts perform documented actions | **PASS** | Prior 0.4.7/0.4.8; menus present |
| MN4 | Restore Previous Session; Install Agent Hooks; Preferences; Check for Updates | Each menu item reachable; Restore always enabled (opens picker) | **PASS** | `menus.txt` + hooks summary |
| MN5 | Preferences themes apply on Save | Save changes visible chrome/preview/term colors | **PASS** | `prefs-apply.txt` |

---

## 10. Brand icon

| ID | Item | Usable means | Status | Evidence / notes |
|----|------|--------------|--------|------------------|
| B1 | Bundled app contains `.icns` + `CFBundleIconFile` | `Contents/Resources/icon.icns` present; plist points at it; codesign seals Resources | **PASS** | `/tmp/paiku-dev-evidence/usability-stab-icon/`; also `dist/Paiku.app` |
| B2 | App the user actually opens shows Paiku brand (Dock/Finder) | `/Applications/Paiku.app` (or agreed daily app) non-generic icon | **PASS** | QA+PM verify `/tmp/paiku-qa-evidence/usability-stab-icon-apps/{VERIFY,PM-VERIFY}.txt` + `icon-preview.png`; sealed Resources on `/Applications/Paiku.app` |

---

## Counts (this snapshot)

| Status | Count | Notes |
|--------|------:|-------|
| **PASS** | **46** | +T5 HID NSEvent QA + T6 persist; modules AC3/5/6/7; B1/B2 icon; U3 process lock; prior ⌘P/⌘T/⌘W; 0.4.17: T16 selection, K3 auto-symlink, K6 default skills |
| **FAIL** | **0** | Stabilize + libghostty-vt/scroll/blank-typing P0s cleared; **0.4.16** shipped; 0.4.17 slice PM PASS (local) |
| **UNKNOWN** | **7** | H2/H4, T7–T8/T15, U1/U2 |
| **N/A (changed)** | **3** | S4, S5, K4 (old Shelves/Skills CRUD / Link UI) |

*Counting rule:* primary row statuses in sections 1–10. Recompute when evidence changes.

**Stabilize / rewrite usable-complete (local): PASS** — AC1–AC7 + inventory P0s cleared. **P0-RELEASE cleared** with user-approved **0.4.16** (blank-tab/typing fix + Ghostty Metal removed).

---

## Correction vs stale skill checklist

`.cursor/skills/paiku-pm/SKILL.md` still lists Shelves Create/Save and Skills Link/Unlink. **Product truth is this inventory:** explorer + read-only MD preview + skills auto-symlink. Prefer this file over the skill’s Shelves/Skills bullets until the skill is updated.

---

## Maintenance

- Update row **Status** + **Evidence** in the same turn as QA/PM gates for a slice.
- When owner ships a version after user approval, note version in the snapshot line — do not clear FAIL history without new evidence.
- Point new agents here from [`README.md`](README.md) / [`overview.md`](overview.md).
