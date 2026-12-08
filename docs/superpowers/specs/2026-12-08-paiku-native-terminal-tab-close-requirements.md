# Terminal session tab — per-tab close — Requirements

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.13** (QA PASS)  
**Related:** Screen UX comps; Terminal session pills; inventory multi-tab  
**Release:** Shipped as **0.4.13** (user approved 2026-12-08)

## Problem

Terminal session tabs show a **single close control after the whole tab strip**. Users expect each **tab pill itself** to include its own **×** (close that tab), like modern browser / IDE tabs. The shared trailing close is confusing and easy to mis-hit.

## Goals

- Each Terminal session tab pill has an inline **×** that closes **that** tab.
- Active tab remains visually clear; cream / session-pill language from comps preserved.
- Closing last tab still keeps ≥1 tab / recreate default (never Quit). ⌘W behavior unchanged (preview first, then focused terminal tab).

## Non-goals

- Redesigning route pills (Terminal | Shelves | Skills | MCP)
- Preview tab strip changes (unless shared helper)
- Release / version bump

## Users & flows

1. Open 2+ Terminal tabs → each pill shows title + ×.
2. Click × on an inactive tab → that tab closes; focus stays sensible (prefer previous or neighbor).
3. Click × on active tab → same as today’s close-focused-tab rules.
4. No orphan “global” × after the last tab (remove strip-trailing close once per-tab × ships).

## UX / parity

- Match modern IDE: close on the tab, not a shared button after all tabs.
- Session pills stay subordinate to route pills (comps: warm cream active, not solid INK).

## Functional requirements

- FR1 Per-tab × on each session pill; target ≥16×16pt hit, does not steal whole-pill select when clicking ×.
- FR2 Remove the single post-strip close button once FR1 works.
- FR3 Multi-tab close preserves ≥1 terminal session; ⌘W / File → Close Tab unchanged semantically.
- FR4 Rebuild `/tmp/PaikuUx.app` (or refresh) at **0.4.12**; no tag/release.

## Acceptance criteria

- [ ] AC1 Two+ tabs: each pill has ×; no trailing global × after the strip.
- [ ] AC2 Clicking × on tab B closes B only.
- [ ] AC3 Launch ALIVE; cream chrome / dark panes not regressed.

## Handoff

- **Antigravity** implements (small cost-save punch)
- Then light **paiku-qa**
- **paiku-pm** if Terminal inventory wording needs a line
- Owner: no release until user approves

---

## Implementation Note (2026-12-08 — `/tmp/PaikuUx.app` @ `0.4.12`)

- `ui/terminal.rs` & `app.rs`: Removed the trailing `btn_close_tab` after the session tab strip; each session tab pill now includes an inline `18×18pt` `×` button (`termCloseTabAt:`) layered above the pill button (`termSelectTab:`). Added `close_tab_at` / `close_tab_by_id` (closes targeted tab, keeps neighbor focus when closing active, preserves ≥1 tab / never quits, ⌘W unchanged).
- `ui/connect.rs` & `app.rs`: Removed `setTitle("Copied!")` on MCP Copy buttons; titles stay static (`"Copy setup prompt"` / `"Copy Cursor JSON"`) and feedback is shown via the `status` badge only.
- **Verification:** `cargo test --manifest-path apps/paiku-native/Cargo.toml` passed; `/tmp/PaikuUx.app` (`0.4.12`) rebuilt and ad-hoc signed. Ready for light QA.

