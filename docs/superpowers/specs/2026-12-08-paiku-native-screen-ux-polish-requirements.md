# Native Paiku — Screen / UX polish brief (for Antigravity + Stitch)

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Ready for **Antigravity** implement (cost-save path) → light paiku-qa → paiku-pm  
**Judge against:** [`docs/agent-kb/paiku-native-feature-inventory.md`](../../agent-kb/paiku-native-feature-inventory.md), [`paiku-design-tokens.md`](../../agent-kb/paiku-design-tokens.md), comps [`2026-12-08-paiku-native-screen-ux-comps.md`](2026-12-08-paiku-native-screen-ux-comps.md)  
**Release:** **HOLD** until user approves — local polish only.  
**Routing:** Small/medium UI punches → Antigravity (`agy`). Heavy gates / multi-track stabilize → Cursor `paiku-dev` / `paiku-qa` / `paiku-pm` only.

## Problem

Native Paiku is becoming usable (resize/hitTest, icon, modules), but on-screen chrome still needs a coherent modern pass: header route pills, session tabs, splitter affordance, explorer hierarchy, empty states, and cream-vs-term contrast — without redesigning the product.

## Goals

- Produce **screen comps / Stitch boards** (or annotated mocks) for Terminal, Shelves, Skills, MCP.
- Prioritized UX punch list mapped to AppKit/`tokens.rs` changes for **paiku-dev**.
- Parity with cream Paiku; pill tabs; Ghostty dark only in panes.

## Non-goals

- WKWebView / React window
- New features / pack format
- Shipping a release
- Purple/glow AI-slop aesthetics

## Screen checklist (screenshot acceptance)

1. **Terminal** — folder name + pill routes; explorer | preview | Ghostty; visible splitter; session pills
2. **Shelves / Skills** — explorer + read-only MD preview; empty state clear
3. **MCP** — copy CTAs with visible feedback chrome
4. **Brand** — Dock/Finder icon present on `/Applications/Paiku.app`

## Tokens

Follow `docs/agent-kb/paiku-design-tokens.md` (CREAM `#F5F0E6`, INK, TERM charcoal panes only).

## Antigravity instructions

1. **Use Google Stitch** (or whatever “Stitch” tool you have access to) if you can — generate screen comps for the four surfaces above.
2. Export or describe comps under `docs/superpowers/specs/` or `docs/agent-kb/` (paths + notes).
3. Output a short punch list for `paiku-dev` (file hints: `ui/widgets.rs`, `ui/tokens.rs`, `ui/terminal.rs`, `app.rs` nav pills).
4. Do not invent product flows; match inventory explorer-first Shelves/Skills.
