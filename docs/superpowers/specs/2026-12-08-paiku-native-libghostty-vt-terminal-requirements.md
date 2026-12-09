# libghostty-vt Terminal (B-only) — Requirements

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Ready for paiku-dev  
**User decision:** **B only** — jump to libghostty-vt + Paiku AppKit renderer; do **not** ship TermView-as-product-default as the strategy; do **not** keep Ghostty Metal `surface_*` embed on the critical path.  
**Related:** Terminal inventory T*; `term_view.rs` / `pty_term.rs`; Ghostty surface crashes 0.4.13–0.4.14; [libghostty-vt](https://lib.ghostty.org/vt/) 1.0.x stable ABI  
**Release:** HOLD until soak PASS + user approves (expect **0.4.15+**)

## Problem

Paiku’s native Terminal embedded Ghostty’s **full Metal surface** to avoid Chromium. That embed is abort-prone (clipboard/keys/FFI) and has never been trustworthy for daily AI-agent work. The user rejects returning to React/xterm.js (memory). They chose **B only**: build Terminal on **libghostty-vt** (Ghostty’s VT brain, stable C ABI) plus a **Paiku-owned AppKit renderer** and our existing **PTY** — no Chromium, no full Ghostty surface as the product terminal.

## Goals

1. **Product Terminal** = `PtyHub` + **libghostty-vt** + **AppKit cell painter** (new or evolved TermView host).
2. **Reliable:** click → type → paste → resize → scroll → open preview → type again → run a TUI/agent briefly → **no process abort**.
3. **Light:** no WKWebView / Chromium / React terminal runtime.
4. **Ghostty Metal surface (`ghostty_kit` surface path)** off the default product path (compile-out, or behind explicit experimental flag default **off**).
5. Cream chrome / multi-tab / preview / splitters / session restore continue to work with the new pane.

## Non-goals

- Reintroducing xterm.js / WKWebView terminal.
- Pixel-identical Ghostty.app Metal shaders / ligature perfection in v1 of this slice.
- Multiplexer (tmux UI) inside Paiku.
- Shipping TermView+`vt100` as the long-term default product strategy (may remain **migration bridge** only until vt renderer paints).
- Retagging past releases; no ship without soak + user OK.

## Users & flows

1. Cold launch → Terminal tab shows a live shell grid (libghostty-vt-backed).
2. Type printable keys + Enter; shell executes; output paints.
3. Cmd+V pastes (prefs allow/ask/deny) without abort.
4. Resize explorer/preview splitters + window resize → grid cols/rows update; no crash.
5. Open `.md` preview → type again in terminal → still works.
6. Run a simple TUI or agent CLI; screen updates; no abort for ≥5 minutes soak (QA).

## UX / parity

- Match prior Paiku Terminal chrome (tabs, cream, tree, preview). Dark grid only inside panes.
- Match prior Paiku? **Y** for chrome; terminal **engine** is an approved architecture change (user: B only).
- Fallback status string if vt lib fails to load: clear reason; never empty charcoal half-pane.

## Functional requirements

### FR1 — Link libghostty-vt (1.0.x)

- Integrate official **libghostty-vt** (static/XCFramework or pkg) into `apps/paiku-native` (or thin `paiku-host` helper if cleaner).
- Pin version (document in Cargo/build script); CI/local build must work on macOS arm64 with `DEVELOPER_DIR` hygiene already used for native.
- Smoke: create terminal, `vt_write` sample SGR text, read grid/cells or formatter — automated test preferred.

### FR2 — PTY owned by Paiku

- Keep **`PtyHub`** (or equivalent) as the sole shell I/O owner.
- PTY stdout/stderr bytes → `ghostty_terminal_vt_write` (or API equivalent).
- Encoded key/mouse bytes → PTY stdin (use libghostty-vt input helpers where available; else existing encode + extend).

### FR3 — AppKit renderer (product pane)

- NSView (evolve `TermView` **or** new `VtTermView`) paints from libghostty-vt screen state:
  - Monospace cells, fg/bg from cell attrs, cursor, basic SGR colors.
  - Damage/dirty-driven redraw preferred (or full repaint MVP if damage API needs a follow-up — document).
- Themes: Prefs terminal/editor colors apply to grid bg/fg/cursor (parity with current TermView theme apply).
- Selection + copy (⌘C) MVP: at least line/block or simple drag-select writing OS clipboard — if deferred, explicit Gaps with user-visible note; paste ⌘V required.

### FR4 — Input / focus (one path)

- Single key path while Terminal route active (KeyDown|KeyUp|FlagsChanged monitor pattern from 0.4.14 lessons).
- No Ghostty surface clipboard callbacks required for this path (OS clipboard via Paiku).
- Always-forward typing after preview (existing FR1 lesson).

### FR5 — Lifecycle / multi-tab

- Per Terminal session tab: one PTY + one libghostty-vt terminal + one view surface.
- Tab close frees vt + PTY cleanly (no UAF).
- Last-tab recreate still holds.
- Resize: cols/rows from view bounds / cell metrics; notify PTY winsize.

### FR6 — Retire Ghostty Metal surface from default

- Default launch **never** creates `ghostty_surface_*` / GhosttyKit Metal host.
- `PAIKU_GHOSTTY=1` may remain **experimental** for surface embed **or** remove entirely this slice — prefer **default off + dead code path unused**; do not invest in surface abort fixes here.
- Status / docs: product Terminal = “libghostty-vt + AppKit”.

### FR7 — Agent / Capture / chrome anti-regressions

- `:8787`, Shelves/Skills/MCP, session.json, agent restore hooks unchanged in behavior (may need inject_text API on new view).
- `inject_plain` / agent resume inject still works.

## Performance requirements

- PR1: No Chromium/WKWebView for the terminal grid.
- PR2: Launch to interactive typing without main-thread deadlock; paint on main; PTY read off main or non-blocking drain.
- PR3: Memory suitable for long AI-agent sessions (target: far below prior React desktop terminal); no unbounded grid growth beyond configured scrollback.
- PR4: Prefer dirty-region paint; cap scrollback (document limit, e.g. 5k–10k lines).

## Reliability / anti-regressions

- No WKWebView UI; no dual chrome; no half-pane empty terminal.
- **No process abort** from missing Ghostty surface callbacks (surface not used by default).
- No `.expect` on recoverable load/bind; if libghostty-vt missing, degrade with visible reason + optional emergency `vt100` bridge only for boot (must not be marketed as product default).
- Capture `:8787` preferred; graceful if busy.
- Panic in paint/key → catch + `~/.paiku/paiku-crash.log` line; do not take down process if avoidable.

## Technical constraints

- Touch: `apps/paiku-native` (primary), possibly `apps/paiku-host` for prefs/scrollback helpers; build scripts / `bundle-paiku-native.sh` if dylibs need bundling.
- Pack format / MCP: **none**.
- Platforms: **macOS native first** (arm64).
- libghostty-vt **1.0.x** stable ABI — do not depend on unstable Ghostty app embed APIs.
- Replace `vt100::Parser` as the **source of truth** for the product grid (bridge only during cutover).

## Acceptance criteria (for paiku-qa)

- [ ] AC1 Cold launch default Terminal is **libghostty-vt-backed** (not Ghostty Metal surface); evidence in log/status.
- [ ] AC2 Type 50+ chars + Enter → shell marker file; ALIVE ≥15s.
- [ ] AC3 Preview open → type in Terminal → ALIVE; no abort.
- [ ] AC4 Cmd+V paste (allow) → text enters PTY; ALIVE.
- [ ] AC5 Window or splitter resize updates grid; ALIVE.
- [ ] AC6 Colored SGR sample visible (e.g. `printf '\e[1;32mgreen\e[0m\n'`).
- [ ] AC7 Soak ≥5 min: idle + intermittent typing; no quit; `:8787` ok.
- [ ] AC8 `PAIKU_GHOSTTY` surface path not required for AC1–AC7; default does not use Metal surface.
- [ ] AC9 No Chromium/WKWebView in terminal path.
- [ ] AC10 Release HOLD until user approves (version bump TBD, likely 0.4.15).

## Test plan sketch (for paiku-qa)

- Manual: AC1–AC7 on `/tmp/PaikuVt.app` or `/tmp/PaikuUx.app` rebuild.
- Automated: libghostty-vt create/write/read unit smoke; `cargo test` host/native; launch ALIVE.
- Agent light: start `claude` or `htop`/`vim` once if available — non-fatal if missing, note Gaps.

## Out of scope follow-ups

- Perfect Kitty graphics / image protocol.
- GPU glyph atlas / ligatures.
- Linux/Windows ports of this renderer.
- Removing all GhosttyKit build deps in the same PR if costly (may leave unused behind cfg).

## Phasing (for paiku-dev)

1. **Spike:** link libghostty-vt + unit smoke (FR1).  
2. **MVP pane:** PTY → vt_write → AppKit paint + keys (FR2–FR5) as **default** show path.  
3. **Hard-off** Metal surface default (FR6).  
4. **Harden** paste/selection/themes/inject (FR3/FR7).  
5. Hand **paiku-qa** soak; then **paiku-pm** gate; owner ships only after user OK.

## Parallel tracks (owner — finish fast)

Owner may run **multiple paiku-dev + Antigravity** in parallel. **File ownership is hard** — do not edit another track’s files without merging via the track owner.

| Track | Owner | Owns files / work | Done when |
|-------|--------|-------------------|-----------|
| **A — Link + FFI** | Cursor paiku-dev (primary) | `apps/paiku-native/vendor/ghostty-vt*`, `build.rs`, new `src/ghostty_vt.rs` (or `vt_ffi.rs`), unit smoke test | FR1: create/write/read test green; static link |
| **B — Pane + PTY** | Cursor paiku-dev (parallel) | `term_view.rs`, `pty_term.rs` (feed only), paint from Track A API; keys→PTY | FR2–FR5 MVP paints + types |
| **C — Default path + FR6** | **Antigravity** | `ui/terminal.rs` show path: **never** Metal surface by default; wire TermView/Vt host; status string; `/tmp/PaikuVt.app` bundle | FR6 + default show uses vt/TermView path |
| **D — Themes / inject / paste** | Cursor or agy (after B paints) | paste ⌘V, `inject_plain`, theme apply on vt view | FR3/FR7 remnants |

**Merge rule:** Track A lands FFI first (or stubs `VtTerminal` trait). Track B calls that API. Track C only flips `terminal.rs` routing + FR6. Rebase/rebuild `/tmp/PaikuVt.app` once A+B+C green → QA.

**Do not** fight over `ghostty_pane.rs` except Track C commenting/disabling call sites in `terminal.rs`.

## Parallel QA (multiple paiku-qa)

Bundle under test: **`/tmp/PaikuVt.app`** (fallback `/tmp/PaikuUx.app` only if Vt not ready — note which). Evidence root: `/tmp/paiku-qa-evidence/libghostty-vt/`.

| QA lane | Owns ACs | Focus |
|---------|----------|--------|
| **QA-1** | AC1, AC2, AC3, AC4 | Default = vt-backed (not Metal); type; preview→type; Cmd+V paste |
| **QA-2** | AC5, AC6, AC7 | Resize; SGR color; ≥5 min soak + intermittent typing |
| **QA-3** | AC8, AC9, AC10 | No Metal default; no Chromium/WKWebView; **no release** this lane |

Each lane writes `…/qa-{1,2,3}/SUMMARY.txt` with PASS/FAIL per AC + evidence. **Do not** overwrite another lane’s dir. If bundle missing, prepare harness then block FAIL with “bundle not ready” (do not invent PASS).

## Parallel PM (multiple paiku-pm)

| PM lane | Owns | Focus |
|---------|------|--------|
| **PM-1 Terminal** | Inventory T* / engine | Product Terminal = libghostty-vt + AppKit; Metal surface not default; no half-pane |
| **PM-2 Chrome** | N*/H*/Shelves/Skills/MCP | Anti-regression: cream chrome, `:8787`, routes still usable |
| **PM-3 Ship lock** | U3 / release | **HOLD** until all QA lanes PASS + user OK; inventory wording; no idle stop |

Gate **PASS** only if **PM-1 ∧ PM-2 ∧ PM-3** agree usable (or named user-approved Gaps). Drive FAIL → remount correct Track; no waiting idle.

## Handoff

- Next: **parallel paiku-dev + Antigravity** (A/B/C) then **parallel QA-1/2/3** then **parallel PM-1/2/3**.  
- Owner: **HOLD release** until user approves

---

## Track A implementation note (2026-12-08 — Cursor paiku-dev)

- Requirements: this doc (FR1 Link + FFI)
- Changed: `apps/paiku-native/vendor/ghostty-vt*` (continued 1.0.2 XCFramework), `build.rs` (static `ghostty-vt` before GhosttyKit; `cfg(ghostty_vt)`; pin `PAIKU_GHOSTTY_VT_VERSION`), `src/ghostty_vt.rs` (`VtTerminal`: `new` / `vt_write` / `resize` / `plain_screen` / `library_version`), `src/main.rs` (`mod ghostty_vt`)
- Did not edit: `term_view.rs`, `ui/terminal.rs`, `ghostty_pane.rs`
- Tests run: `PAIKU_GHOSTTY=0 cargo test --manifest-path apps/paiku-native/Cargo.toml --bin paiku-native ghostty_vt` → `create_write_read_sgr_smoke` + `resize_smoke` ok; default (GhosttyKit on) `cargo check` + same tests ok; C hello smoke `Hello, world!` / `version=1.0.2`
- Evidence: `/tmp/paiku-dev-evidence/libghostty-vt/track-a/SUMMARY.txt`
- Known gaps vs acceptance: product pane / PTY / FR6 are Track B/C (not this track)
- Ready for: **Track B** (yes) — call `crate::ghostty_vt::VtTerminal`

### paiku-dev implementation note — Track B (2026-12-08)

- Requirements: this doc (FR2–FR5 Pane + PTY)
- Changed:
  - `apps/paiku-native/src/term_view.rs` — `VtTerminalApi` + paint from Track A `ghostty_vt::VtTerminal` (`vt_write` / `resize` / grid_ref or plain snapshot); PTY poll → vt; keys → `PtyHub`; per-tab `remove` frees vt; `backend_name()` for status
  - `apps/paiku-native/src/pty_term.rs` — docs only (PtyHub remains sole shell I/O)
- Did not edit: `ui/terminal.rs` (Track C), `ghostty_pane.rs`, `ghostty_vt.rs` / `build.rs` (Track A)
- Tests run: `cargo test --manifest-path apps/paiku-native/Cargo.toml term_view::` → 5 ok (`native_vt_write_snapshot_sgr`, `open_vt_returns_backend` = `libghostty-vt`); `cargo check` ok
- Evidence: `/tmp/paiku-dev-evidence/libghostty-vt/track-b/SUMMARY.txt`
- Known gaps vs acceptance: selection/⌘C (Track D); damage/dirty paint (full repaint MVP); product default show path owned by Track C
- Ready for: **Track C merge YES**; then paiku-qa (no release)

## Track C Implementation Note (2026-12-08 — Antigravity, `/tmp/PaikuVt.app` @ `0.4.12`)

- **Owned file modified:** `apps/paiku-native/src/ui/terminal.rs` only (`vendor/`, `build.rs`, `term_view.rs`, and `ghostty_pane.rs` untouched).
- **FR6 (Default off for Ghostty Metal surface):** Replaced `ghostty_runtime_disabled()` with `ghostty_metal_experimental_enabled()` (`PAIKU_GHOSTTY=1` opt-in only) + `use_ghostty_metal()`, initialized `pty_fallback: !Self::ghostty_metal_experimental_enabled()`, and gated `ghostty.show_in_parent`, `ghostty.layout_active`, `ghostty.apply_theme_colors`, `ghostty.focus_active`, `ghostty.forward_key_event`, and `ghostty.inject_text` behind `use_ghostty_metal()`.
- **Default Vt / TermView product path:** `activate_focused` now invokes `start_vt_product_pane` by default, wiring `PtyHub` + `TermViewHost` (`show_in_parent`, `layout`, `focus_active`, `forward_key_event`, `apply_theme`) and setting the status string `"libghostty-vt + AppKit"` (positioned neatly in the bottom-right of `panes`; fallback errors span bottom-left).
- **Unit tests & bundle:** `cargo test --manifest-path apps/paiku-native/Cargo.toml` (including new `ui::terminal::tests::fr6_ghostty_metal_surface_off_by_default`) passed; `/tmp/PaikuVt.app` bundled and ad-hoc signed (`codesign --verify --deep --strict` passed). Evidence saved to `/tmp/paiku-dev-evidence/libghostty-vt/track-c/`. Ready for Track A/B merge and light QA (no release, `/Applications/Paiku.app` untouched).
.
