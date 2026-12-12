# Paiku design tokens (native)

In-repo mini design system for **`apps/paiku-native`**. Not a third-party DS — formalizes the shipping cream chrome. Source of truth: [`apps/paiku-native/src/ui/tokens.rs`](../../apps/paiku-native/src/ui/tokens.rs).

## Color

| Token | Value | Use |
|-------|--------|-----|
| `CREAM` / `#F5F0E6` | workbench chrome background | Nav, tree, shelves chrome |
| `CREAM_DARK` | selected row / pressed | Tree selection |
| `INK` | ≈ rgb(0.15, 0.14, 0.13) | Labels, soft chrome text |
| `ACCENT` | slate ≈ (0.25, 0.35, 0.45) | Focus / secondary emphasis (not purple) |
| `TERM` | charcoal ≈ (0.12, 0.14, 0.18) | Ghostty panes box only |

## Spacing (pt)

`SPACE_1` 4 · `SPACE_2` 8 · `SPACE_3` 12 · `SPACE_4` 16 · `SPACE_5` 24

## Type (pt)

Defaults: `FONT_UI` 13 · `FONT_TREE` 12 · `FONT_SMALL` 11. Preferences **Workbench** font size (11–18) replaces these at runtime: tree is base−1, small is base−2, and neither goes below 10. Row, tab, and nav heights grow from the 13pt metrics and stay at least 22 / 30 / 36.

**UI face (0.4.21):** **IBM Plex Sans** (Regular / SemiBold / Bold OTFs under `apps/paiku-native/resources/fonts/`, OFL). Registered at launch via Core Text; chrome labels use `ui::fonts::ui_font` / `ui_font_bold`. TermView / code preview mono stay on Menlo / fixed-pitch prefs.

## Metrics

`ROW_H` 22 · `CHROME_BTN_H` 28 · `TAB_H` 30 · `TREE_WIDTH` 260 · `PREVIEW_WIDTH` 280 · `TREE_INDENT` 14

## Chrome rules

- Header route tabs + Terminal session tabs: **rounded pill / capsule** (`paint_pill` / `paint_pill_quiet`; `cornerRadius = height/2`). Selected filled with clear contrast; inactive quieter. Soft chrome language — not stacked system `NSButton` pills.
- One cream chrome owner; dark only inside the terminal grid.
- File tree = **`NSOutlineView` Inset** (cell-based) — **not** `SourceList` (view-based-only; expands crash).

## Related

- [`paiku-terminal.md`](paiku-terminal.md)
- [`AGENTS.md`](../../AGENTS.md)
