# Paiku native — design tokens + NSOutlineView file tree

**Status:** Implemented — ready for `paiku-qa`  
**Date:** 2026-12-07  
**Owner:** paiku-owner (user-approved PM recommendation)

## Goals

1. Formalize the existing Paiku chrome as an in-repo **token mini-system** (cream `#F5F0E6`, ink, accent, term charcoal, soft inline chrome) plus spacing/type steps — used by widgets and documented in agent-kb.
2. Replace the stopgap row-button file tree with Apple HIG **`NSOutlineView`** source-list pattern (expand/collapse, selection highlight, lazy children).

## Non-goals

- Adopting React/SwiftUI/GPUI design-system dependencies.
- Full Finder feature parity (tags, drag-drop, Quick Look).
- Redesigning nav labels or cream brand color.

## Functional requirements

### FR1 — Tokens

- Centralize color + spacing + type constants (Rust module under `apps/paiku-native/src/ui/`).
- `widgets` / tree / chrome consume tokens (no magic RGB scattered for cream/ink/term).
- Agent-kb page documents the token set for agents.

### FR2 — Outline tree

- File tree is an `NSOutlineView` in the existing tree scroll column.
- Source-list selection style where available.
- Click/expand dir; select file → preview (same as today).
- Cap / truncate safely (~400 listed nodes or lazy-load children without freezing UI).
- Preview Add/Copy remain context-menu (prior slice).

## Acceptance

- [ ] Tokens module + agent-kb page exist; cream matches `#F5F0E6`.
- [ ] Tree uses `NSOutlineView` (not stacked `NSButton` rows).
- [ ] Open folder → tree shows at top; expand/collapse works; file select opens preview.
- [ ] `AGENTS.md` + `paiku-terminal.md` updated same turn.

## Hand-off

→ `paiku-qa` → `paiku-pm` parity gate.

### paiku-dev implementation note
- Requirements: this file
- Changed: `ui/tokens.rs`, `ui/colors.rs`, `ui/widgets.rs`, `ui/file_tree.rs`, `ui/terminal.rs`, `app.rs`, `Cargo.toml`, `docs/agent-kb/paiku-design-tokens.md`, `paiku-terminal.md`, `AGENTS.md`
- Tests run: `cargo build --manifest-path apps/paiku-native/Cargo.toml` (ok)
- Known gaps: view-based outline cells / SF Symbols icons not yet; cell-based titles only
- Ready for: paiku-qa
