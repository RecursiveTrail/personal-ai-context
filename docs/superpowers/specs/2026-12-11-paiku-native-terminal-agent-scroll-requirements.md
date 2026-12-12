# Paiku native — Terminal scroll works for AI agent output (requirements)

Status: **Shipped 0.4.22** (p-qa PASS 2026-12-11) — HID spot-check with a physical mouse/trackpad still recommended · Owner: p-ceo · Date: 2026-12-11 · Priority: **P0** (core product path)

## Problem

The user cannot scroll up in a Paiku Terminal tab to read the full output of an AI agent (Claude Code, Codex). They report that terminal scrolling itself seems broken.

What the code shows now (`apps/paiku-native/src/term_view.rs`, `ghostty_vt.rs`):

- `scrollWheel:` → `on_scroll` → `apply_scroll_delta` only moves the **libghostty-vt viewport over scrollback**.
- No code forwards the wheel to the PTY. There is no mouse-tracking support (DECSET 1000/1002/1003/1006 SGR) and no **alternate-scroll** mode (DECSET 1007: wheel → ↑/↓ arrows on the alt screen). libghostty-vt ships `mouse.h` / `modes.h` and we do not use them.
- So when an agent TUI owns the **alternate screen** and/or turns on **mouse reporting**, which is what full-screen agent UIs do, the wheel does nothing: the alt screen has no scrollback, and the app never receives wheel events.
- Possible extra cause, to confirm: agents that redraw with `ESC[2J` / `ESC[3J` (erase scrollback) or that rewrite large inline regions. The viewport may also be snapped back to the bottom by output, or the scrollback budget may be too small for long transcripts.

## Goals

- In a Paiku tab running Claude Code (and Codex), the wheel or trackpad lets the user read the **entire** agent output, the same as Ghostty.app / iTerm2 / Terminal.app with default settings.
- Plain shell scrollback (e.g. `seq 1 5000`) keeps working, as shipped in 0.4.15.

## Non-goals

- No custom scrollback search, minimap or new scrollbar redesign.
- No mouse click/drag forwarding beyond what's needed for wheel reporting (click selection keeps current FR7 behavior). Full mouse-click reporting to TUIs can come later.
- No behaviour changes in `apps/desktop` (Tauri).

## Step 0 — Diagnose (required before fixing)

p-dev must capture **raw PTY bytes** from real sessions (dev env var, e.g. `PAIKU_DEV_PTY_TRACE=/tmp/paiku-dev-evidence/pty-trace/`). Cases:

1. `claude` with a prompt that produces long output (e.g. "print the numbers 1..400 one per line, then explain").
2. `codex` with the same prompt, if installed.
3. `seq 1 5000` in a plain shell as the control.

Report which DEC private modes are set (`?1049`, `?47`, `?1047`, `?1000`, `?1002`, `?1003`, `?1006`, `?1007`, `?2004`), whether `ESC[3J` / `ESC[2J` appear, and the scrollback row count before and after. Write findings in the requirements' **Diagnosis** appendix (append to this file) before coding the fix. If the diagnosis shows a different root cause than below, fix that root cause and record it.

## Functional requirements

- **FR1 Mouse reporting:** when the app has turned on mouse tracking (any of 1000/1002/1003, encoded by 1006 SGR or legacy X10), wheel events are **encoded and written to the PTY** as wheel buttons 64/65 at the cell under the pointer, through libghostty-vt's mouse encoder if exposed, otherwise a small tested encoder. They do **not** move the local viewport.
- **FR2 Alternate scroll:** on the alt screen **without** mouse tracking, the wheel sends ↑/↓ cursor keys (respecting DECCKM application-cursor mode: `ESC O A` vs `ESC [ A`), ~3 per line-wheel notch and proportional for precise trackpad deltas, matching Ghostty's default `mouse-scroll-multiplier`.
- **FR3 Primary screen:** with no mouse tracking on the primary screen, keep the current viewport scrollback behaviour (0.4.15 FR set). Output must **not** yank the viewport to the bottom while the user is scrolled up. It stays put until the user types, pastes or scrolls back down.
- **FR4 Escape hatch:** **Shift+wheel** always scrolls Paiku's local scrollback even while mouse reporting is on (Ghostty/iTerm convention).
- **FR5 Scrollback budget:** check that `DEFAULT_SCROLLBACK_MAX_LINES/BYTES` hold a long agent session (≥ 10,000 lines). Raise them if the diagnosis shows truncation.
- **FR6 `ESC[3J`:** if the diagnosis shows agents erasing scrollback on redraw and that is why history disappears, match Ghostty.app's default behaviour and document the choice.
- **FR7 Do not regress:** typing/paste snap-to-bottom, blank-tab clamp, selection rules, the always-forward key path, the context menu, the 0.4.16 poll invariants.

## Acceptance criteria (p-qa)

- [x] Diagnosis appendix exists with raw-trace evidence for claude, codex (or a "not installed" note) and seq. — see **Diagnosis** below; traces `/tmp/paiku-dev-evidence/pty-trace/` (`claude.raw`, `claude-in-paiku.raw`, `seq.raw`, `replay.txt`).
- [x] In Paiku, `claude` asked for ~400 lines of output → the wheel/trackpad can scroll back to the **first** line of the answer (screenshot or plain-screen evidence at top and bottom). — `/tmp/paiku-dev-evidence/agent-scroll/claude/claude-bottom.txt` (… 400 + closing sentence), `claude-top.txt` (`⏺ 1`, after 3×10 notches reported as SGR wheel), `claude-bottom-again.txt`, `SUMMARY.txt` (`claude_wheel_reaches_first_line ok=true`).
- [x] ~~The same holds for `codex`~~ N/A — `codex` not installed on the QA Mac (`which codex` → not found). Routing is mode-driven, so any mouse-tracking/alt-screen TUI takes the verified path., if installed.
- [x] `vim` / `less` on a long file: the wheel scrolls the document (alternate scroll / mouse reporting), and Paiku's viewport does not move. — `/tmp/paiku-dev-evidence/agent-scroll/claude/SUMMARY.txt`: `less_wheel_scrolls_document ok=true first_row="L0016" viewport_active=true`, `vim_wheel_scrolls_document ok=true first_row="L0020"` (+ `less-*/vim-*.txt`).
- [x] `seq 1 5000` in a shell: the wheel reaches line 1. Typing snaps back to the live bottom. — `seq_wheel_reaches_line_1 ok=true`, `typing_snaps_to_bottom ok=true` (`seq-top.txt` starts at `1`).
- [x] While scrolled up, new output arriving does not yank the viewport to the bottom. — `no_yank_while_scrolled_up ok=true` (`seq-after-new-output.txt`) + unit test `ghostty_vt::output_while_scrolled_up_does_not_yank_viewport`.
- [x] Shift+wheel scrolls local scrollback while a mouse-reporting TUI is running. — `shift_wheel_local ok=true` while mouse TUI ran; `mouse_tui_received_sgr_wheel up_reports=6 down_reports=3` (Shift sent none).
- [x] New unit tests: SGR wheel encoding (up/down, col/row, 1006 vs legacy), alt-scroll arrow sequences (DECCKM on/off), mode detection from vt. `cargo test` for paiku-native and paiku-host passes. — `wheel::tests::*` (SGR/X10 encoding, DECCKM arrows, routing, caps, deltas), `ghostty_vt::tests::{mode_queries_track_dec_private_modes, claude_trace_enters_alt_screen_with_sgr_mouse_tracking (recorded fixture tests/fixtures/claude-2.1.345-fullscreen.raw), seq_5000_primary_screen_keeps_full_history, scrollback_budget_holds_long_agent_sessions}`. paiku-native 57 pass / paiku-host 136 pass.
- [x] Locked-screen QA path, if HID isn't possible: a dev smoke env (e.g. `PAIKU_DEV_SMOKE_SCROLL=1`) that drives `scrollWheel:` through `NSApp.sendEvent` and writes `SUMMARY.txt`. — `PAIKU_DEV_SMOKE_SCROLL=1` (CGEvent line wheel → `NSWindow.sendEvent`, `delivery=window_sendEvent`); `/tmp/paiku-dev-evidence/agent-scroll/claude/SUMMARY.txt` `RESULT pass=true`.

## Test plan sketch

Pure functions for encoding and mode decisions (`plan_wheel(mode_state, delta, cell) -> WheelAction { LocalScroll(n) | PtyBytes(..) }`) with unit tests. Feed recorded PTY traces into `VtTerminal` in tests to assert mode detection. Then a manual pass in the built app with a real `claude`.

## Handoff

p-pm → p-dev (Step 0 first) → p-qa. Update the scroll invariant line in `AGENTS.md` and `docs/agent-kb/paiku-terminal.md` (#2 "Scroll") in the same turn.

## Diagnosis (2026-12-11, p-dev Step 0)

Traces captured with `PAIKU_DEV_PTY_TRACE` and a pty harness; analyzed by regex scan + replay into `VtTerminal` (`ghostty_vt::tests::trace_replay`, output in `/tmp/paiku-dev-evidence/pty-trace/replay.txt`).

| Case | DEC private modes seen | `ESC[2J` | `ESC[3J` | vt after replay |
|------|------------------------|----------|----------|-----------------|
| `claude` 2.1.345 (`pty-trace/claude.raw`, 21 KiB; `claude-in-paiku.raw`, 29 KiB from inside Paiku) | `?1049h`, `?1000h ?1002h ?1003h ?1006h` (re-sent on each redraw), `?2004h`, `?2031h`, `?1004h`, `?25` toggles; on exit `?1006l ?1000l ?1049l` | 1 (clears the alt screen right after `?1049h`) | **0** | alt screen, mouse_tracking=true, SGR=true, 1007=true, DECCKM off, **scrollback_rows 0 → 0** |
| `codex` | not installed (`which codex` → not found) | – | – | – |
| `seq 1 5000` (`pty-trace/seq.raw`) | `?2004h/l` only (zsh) | 0 | 0 | primary screen, scrollback_rows 0 → 4963 |

Not seen in either: `?47`, `?1047`, `?1007` (apps leave alternate scroll at the Ghostty default, on), DECCKM from claude (less/vim set it via `smkx`). `ESC[3J`/`ESC[2J` in the Paiku smoke trace come only from the `clear` command.

**Root cause:** Claude Code 2.1.x runs **fullscreen**: it owns the alternate screen and turns on mouse tracking with SGR encoding, then scrolls its own transcript when it receives wheel reports. The alternate screen has no scrollback, and the 0.4.15 `scrollWheel:` only moved Paiku's local viewport, so the wheel did nothing (looks like "scrolling is broken"). Not a cause: `ESC[3J` (claude never sends it) or viewport yanking (libghostty-vt keeps the scrolled-up pin; the in-app smoke confirms).

**Second finding (FR5):** the 8 MiB scrollback budget held only ~4,573 rows of 200-col styled output (`scrollback_budget_holds_long_agent_sessions` failed at 4573). Raised to **40 MiB / 20,000 lines** (pages are allocated as history grows).

**Fix:** `wheel::plan_wheel` (FR1/FR2/FR3/FR4 order: Shift → local; mouse tracking → SGR/X10 reports 64/65 at the pointer cell to the PTY; alt screen + 1007 → DECCKM-aware arrows; else local), 3 rows per line notch, precise deltas accumulated per cell height, ≤30 reports per event. **FR6:** keep Ghostty.app default (`ESC[3J` clears scrollback); no agent depends on it.

**Smoke run notes:** one run (`agent-scroll/run1`) failed `no_yank`/`seq_bottom` because real trackpad events (`precise=true phase=4`) from someone touching the trackpad reached the window mid-run (visible in the `paiku wheel` stderr journal); clean reruns `run2` and `claude` PASS.

