# Paiku Native — Screen UX Comps & `paiku-dev` Punch List

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Brief:** [`2026-12-08-paiku-native-screen-ux-polish-requirements.md`](2026-12-08-paiku-native-screen-ux-polish-requirements.md)  
**Tokens:** [`docs/agent-kb/paiku-design-tokens.md`](../../agent-kb/paiku-design-tokens.md)  
**Judge against:** [`docs/agent-kb/paiku-native-feature-inventory.md`](../../agent-kb/paiku-native-feature-inventory.md)  
**Release:** **HOLD** — local polish only; no WKWebView; no new pack/product flows.

> **Tooling note:** Google Stitch is not connected in this environment (and `image-generator` returned HTTP 503 capacity unavailable). Visual comps are exported as pixel-exact SVG boards alongside this annotated spec, grounded directly in the current QA screenshots (`/tmp/paiku-qa-evidence/usability-stab-modules/01-terminal.png`–`04-mcp.png`) and `apps/paiku-native/src/ui/*`.

---

## Visual Comp Boards

- **Terminal board:** [`comps/paiku-terminal-ux-comp.svg`](comps/paiku-terminal-ux-comp.svg)
- **Shelves / Skills / MCP board:** [`comps/paiku-browse-mcp-ux-comps.svg`](comps/paiku-browse-mcp-ux-comps.svg)

---

## Audit of Current QA Screenshots (`01`–`04`)

Inspecting `/tmp/paiku-qa-evidence/usability-stab-modules/01-terminal.png`–`04-mcp.png` against the design tokens and brief reveals six concrete polish gaps:

1. **Stark white surface instead of Cream (`#F5F0E6`)**: `theme.rs` `paiku-soft` sets `surface = #FFFFFF`, so the top nav bar (`app.rs`), tab bar (`ui/terminal.rs`), and `NSOutlineView` (`ui/file_tree.rs`) render stark white instead of warm cream `#F5F0E6`.
2. **Muddy gray pill contrast (`ui/widgets.rs` `style_pill_tab`)**: Mixing `surface * 0.62 + ink * 0.38` yields a flat gray `#A7A6A4` active pill. Both header route pills and Terminal session pills share the exact same gray look, and `×` sits detached outside all tabs (`layout_tab_controls_at`).
3. **White Terminal pane (`01-terminal.png`)**: `paiku-host`'s `paiku-soft` terminal preset sets `background = #eff1f5` (light), violating *"cream chrome, pill tabs, Ghostty dark only in panes"* (`tokens::TERM` `#1F242E`).
4. **10pt solid gray splitter bars (`ui/splitter.rs`)**: `PaneSplitter::paint` fills the entire `SPLIT_HIT_W = 10.0` rect with `outline_or_line()`, creating thick gray stripes between panes instead of a 1pt centered hairline inside the 10pt hit area.
5. **Status text overlapping bottom of file tree (`01-terminal.png`)**: `TerminalController::refresh_workspace_label` sets `self.status` to `self.selected_rel` (`apps/paiku-native/Cargo.toml`), and `refresh_status_visibility()` draws it at `(8.0, 2.0)` directly on top of the bottom outline rows.
6. **Browse & MCP polish (`02`–`04`)**:
   - Shelves/Skills (`ui/browse.rs`): explorer header lacks a 1pt bottom hairline; `NSOutlineView` is pure white (`#FFFFFF`); empty state (`empty_hint`) is an unstyled top-left label.
   - MCP (`ui/connect.rs`): uses generic rectangular `NSBezelStyle::Rounded` push buttons; clicking Copy renames the button to `"Copied!"` next to `"Copied Cursor JSON"` (double feedback); prompt/JSON cards lack section headers and subtle 1pt borders; JSON `NSTextView` uses proportional `FONT_UI` instead of monospace.

---

## Screen Comps (Per-Surface Spec)

### 1. Unified Chrome Bar (`Terminal | Shelves | Skills | MCP`)
- **Background:** `CREAM` (`#F5F0E6`) with 1pt bottom hairline `LINE` (`#DDD5C7`). Height `40pt`.
- **Workspace label (left, `x = 12pt`):** Bold `FONT_UI` (`13pt`) in `INK` (`#262421`), hug width clamped `48–220pt`, vertically centered.
- **Route pills (`x = 12 + folder_w + 10`, gap `6pt`, height `26pt`, `cornerRadius = 13pt`):**
  - **Selected pill:** Filled `INK` (`#262421`) capsule with `CREAM` (`#F5F0E6`) bold `13pt` label.
  - **Inactive pill:** Subtle `CREAM_QUIET` (`#EAE3D5`) capsule with `INK_MUTED` (`#5C574F`) regular `13pt` label.
  - **Width:** Measure string width + `24pt` horizontal padding (minimum `56pt`), instead of hardcoded `56pt / 78pt`.

### 2. Terminal (`#/terminal`)
- **Session tab strip (`32pt` height, `CREAM` `#F5F0E6`, 1pt bottom hairline `#DDD5C7`):**
  - `+` circular pill (`24×24pt`, `#EAE3D5` fill) at `x = 12pt`.
  - Session pills (`24pt` height, capsule): active tab uses warm `CREAM_DARK` (`#E6DCC8`) fill + 1pt subtle border (`#CFC3AC`) + bold `INK` title (keeping route pill as the sole solid-`INK` anchor so route vs session hierarchy is unmistakable); inactive tabs use `#EFEAE0` + `INK_MUTED`.
  - Keep `×` close button (`24×24pt` quiet pill) neatly aligned after tabs (or inline on active tab if wired per-tab), with tooltip `"Close active terminal tab (⌘W)"`.
- **3-column body (`explorer | preview | Ghostty panes`):**
  - **Explorer rail (`220–260pt`):** `CREAM` (`#F5F0E6`) background. Top header (`30pt`) shows folder basename + `chevron.left` / `chevron.right` icon pill (`24×24pt`) + 1pt bottom hairline. Inset `NSOutlineView` uses `CREAM` background (`file_tree.apply_theme`) with `CREAM_DARK` (`#E6DCC8`) selection. **Never** overlap `self.status` over the tree: only show `self.status` in a slim footer inside the terminal column (or top of panes) when a fallback/error diagnostic is active.
  - **Splitters (`SPLIT_HIT_W = 10.0`):** Keep `10pt` hit rect on `NSView` for P0-AC1/AC2 mouse reliability, **but** paint a `1pt` centered vertical hairline (`#D6CEC0`) + optional `2×18pt` centered capsule grabber (`#C5BCAE`) inside `drawRect:` rather than filling all `10pt` solid gray.
  - **Preview column (visible when `open_previews` non-empty):** Warm paper `PAPER` (`#FAF7F0`) body; `CREAM` (`#F5F0E6`) `30pt` preview tab strip with capsule file pills + `×` close pill; `1pt` bottom hairline; muted `#8A8275` line-number gutter (`N │`) + `16pt` inset.
  - **Ghostty / TermView panes:** `TERM` charcoal (`#1F242E`) **only in the panes box**, light foreground (`#E6E9EF`), crisp cursor (`#A8C080` or `#F5F0E6`). No light-background terminal on default launch.

### 3. Shelves & Skills (`ui/browse.rs`, `ui/shelves.rs`, `ui/skills.rs`)
- **Explorer-first 2-column layout (no CRUD/Link chrome):**
  - **Explorer rail:** `CREAM` (`#F5F0E6`) background throughout (header + `NSOutlineView` — no stark `#FFFFFF` jump). Header (`34pt`): bold title (`"Pack"` / `"Skills folder"`) + subtle `chevron.left` pill button + `1pt` bottom hairline (`#DDD5C7`).
  - **Splitter:** `10pt` hit target (`SPLIT_BROWSE`), `1pt` centered hairline (`#D6CEC0`).
  - **Read-only MD preview:** `PAPER` (`#FAF7F0`) background, `16pt` inset, `N │` line-number gutter + syntect highlight.
  - **Empty state (when no file selected):** Centered calm block in the preview area (max-width `360pt`): title in `INK` (`14pt` bold, e.g., `"Shelves"` / `"Skills auto-link to agents"`) + secondary copy in `INK_MUTED` (`12pt`, centered), instead of top-left bare string.

### 4. MCP (`ui/connect.rs`)
- **Cream canvas (`CREAM` `#F5F0E6`, `24pt` outer padding):**
  - **Heading:** `"MCP"` at `18pt` bold `INK` (`#262421`), `4pt` below `"Connect Claude Code, Cursor CLI, or Antigravity to your local Personal OS pack."` in `13pt` `INK_MUTED`.
  - **CTAs (`CHROME_BTN_H = 28pt` capsule pills, `8pt` gap):**
    - Primary: `"Copy setup prompt"` (`INK` `#262421` fill, `CREAM` text, `cornerRadius = 14pt`).
    - Secondary: `"Copy Cursor JSON"` (`CREAM_DARK` `#E6DCC8` fill or `1pt` `#CFC3AC` border, `INK` text, `cornerRadius = 14pt`).
    - Inline feedback badge beside buttons (`"Copied setup prompt"` / `"Copied Cursor JSON"` in `ACCENT` slate `#405973` / muted green); **do not mutate button title to `"Copied!"`** (keeps button widths stable).
  - **Two framed cards (`PAPER` `#FAF7F0`, `1pt` `#DDD5C7` border, `8pt` corner radius):**
    - Uppercase `11pt` tracked section labels (`"AGENT SETUP PROMPT"` and `"CURSOR MCP CONFIG (mcpServers)"`) in `INK_MUTED` above each scroll card.
    - `json` `NSTextView` set to `NSFont::userFixedPitchFontOfSize(12.5)` (monospace), `prompt` in clean `13pt` UI font, `12pt` inner padding.

---

## Prioritized Punch List for `paiku-dev`

| Priority | File(s) | Change | Parity / Acceptance Impact |
|---|---|---|---|
| **P1** | `apps/paiku-native/src/ui/tokens.rs`, `ui/theme.rs` | Add `CREAM_QUIET` (`#EAE3D5`), `PAPER` (`#FAF7F0`), `HAIRLINE` (`#DDD5C7`) constants to `tokens.rs`. Update `paiku-soft` in `theme.rs` so `workbench.canvas = #F5F0E6`, `workbench.surface = #F5F0E6`, `editor.background = #FAF7F0`, `editor.border = #DDD5C7` (preserving dark presets unchanged). | Eliminates stark `#FFFFFF` surfaces across nav, tree, and browse rails; restores warm cream Paiku look. |
| **P1** | `apps/paiku-native/src/ui/widgets.rs`, `src/app.rs` | Update `style_pill_tab`: active route pill uses `ink` fill + `surface/cream` bold text; inactive uses `CREAM_QUIET` + `ink_muted`. Measure nav pill widths via `sizeToFit` + `24pt` pad (min `56pt`) in `build_nav`. Add a `1pt` bottom hairline view to `nav`. Add `style_session_pill` (warm `CREAM_DARK` `#E6DCC8` active + `1pt` border) so session pills visually subordinate to route pills. | Fixes muddy gray `#A7A6A4` pills and tight `"MCP"`/`"Terminal"` pill padding. |
| **P1** | `apps/paiku-native/src/ui/splitter.rs` | Keep `SPLIT_HIT_W = 10.0` (and `hitTest:` / `resetCursorRects` unchanged for P0-AC1/AC2), but override `drawRect:` to paint `NSColor::clearColor` over the `10pt` hit box and draw only a centered `1pt` hairline (`#D6CEC0`) + subtle centered `2×18pt` grabber pill (`#C5BCAE`). | Removes the ugly `10pt` wide gray stripes in `01`–`03` without shrinking the mouse drag target. |
| **P1** | `apps/paiku-native/src/ui/terminal.rs`, `apps/paiku-host/src/terminal_prefs.rs` | 1) Fix `refresh_workspace_label`: stop copying `selected_rel` into `self.status` (which paints over the bottom of `file_tree.scroll` in `01-terminal.png`); only show `self.status` for actual fallback/error diagnostics inside the `panes` footer. 2) Ensure default terminal pane colors (`tokens::TERM` `#1F242E` bg / `#E6E9EF` fg) are used for Ghostty & TermView unless the user picks a different terminal theme (`paiku-soft` terminal default or `default_term_dark` mapping). 3) Apply `style_pill_tab` / `style_session_pill` to `preview_tab_bar` pills (`PAPER` active, quiet `CREAM` inactive) + `1pt` hairline under `tab_bar` and `preview_tab_bar`. | Fixes white terminal pane, removes bottom-left filename collision over file tree, aligns preview tabs with pill chrome. |
| **P2** | `apps/paiku-native/src/ui/browse.rs` | Add `1pt` bottom hairline under explorer header; center `empty_hint` vertically & horizontally inside preview area with title + secondary subtitle (`NSTextAlignment::Center`, max-width `360pt`); set `file_tree.apply_theme(CREAM, INK)` so tree matches rail. | Polishes Shelves & Skills explorer rails and empty states (`02-skills.png`, `03-shelves.png`). |
| **P2** | `apps/paiku-native/src/ui/connect.rs` | Upgrade `heading` to `18pt` bold; add capsule pill buttons (primary `INK` + secondary `CREAM_DARK` border) via `widgets::pill_button`; keep button titles static on copy and update `status` badge only; add uppercase `11pt` section headers (`AGENT SETUP PROMPT`, `CURSOR MCP CONFIG (mcpServers)`); wrap `prompt_scroll` and `json_scroll` in `1pt` bordered `PAPER` (`#FAF7F0`) layer cards with `8pt` radius; set `json` font to `NSFont::userFixedPitchFontOfSize(12.5)`. | Fixes rectangular push buttons, double `"Copied!"` text, missing labels, and proportional-font JSON in `04-mcp.png`. |
| **P3** | `apps/paiku-native/src/ui/preview_text.rs` | Format line-number gutter (`N │`) in `INK_MUTED` (`#8A8275`) consistently across themes and ensure `PAPER` (`#FAF7F0`) background + clean scrollbars on `paiku-soft`. | Crisp read-only Markdown/code legibility across Terminal, Shelves, and Skills. |

---

## Verification Gate (for `paiku-qa` / `paiku-pm` after `paiku-dev`)
- Re-capture `01-terminal.png`–`04-mcp.png` and verify against [`2026-12-08-paiku-native-screen-ux-polish-requirements.md`](2026-12-08-paiku-native-screen-ux-polish-requirements.md) checklist (Terminal, Shelves/Skills, MCP, Dock/Finder brand icon).
- Confirm **no regressions** on [`paiku-native-feature-inventory.md`](../../agent-kb/paiku-native-feature-inventory.md) rows (especially `N1–N5`, `T1–T14`, `S1–S3`, `K1–K5`, `M1–M3`, `B1–B2`).
- Keep **no release** lock intact until user explicitly approves.

---

## Implementation Note (2026-12-08, local UX polish slice — `0.4.12`)

Implemented locally in `apps/paiku-native` (no git tag, no `gh release`, version remains `0.4.12`):
- `ui/tokens.rs` & `ui/theme.rs`: Added `CREAM_QUIET_HEX`, `PAPER_HEX`, `HAIRLINE_HEX`, `TERM_HEX`/`TERM_FG_HEX`/`TERM_CURSOR_HEX`, updated `paiku-soft` to warm cream `#F5F0E6` / paper `#FAF7F0`, and added `effective_terminal_colors()` so `paiku-soft` defaults terminal panes to dark charcoal `#1F242E`.
- `ui/widgets.rs` & `app.rs`: Updated `style_pill_tab` to solid `INK` selected route pills + `CREAM_QUIET` inactive pills, `sizeToFit`-measured pill widths, `1pt` bottom hairline on `nav`, and added `style_session_pill` / `paint_card` / `hairline`.
- `ui/splitter.rs`: Kept `SPLIT_HIT_W = 10.0` (`hitTest:` / `resetCursorRects` / content-view attachment above Ghostty preserved) while painting a transparent hit area with a centered `1pt` hairline and `2×18pt` grabber pill.
- `ui/terminal.rs`: Applied `effective_terminal_colors` for dark `TERM` panes on `paiku-soft`, switched session & preview tabs to `style_session_pill` (dropping `● `), and stopped `refresh_workspace_label` from writing `selected_rel` into `self.status` over the file tree.
- `ui/browse.rs` & `ui/connect.rs`: Added explorer header hairline + centered `empty_hint` in `browse.rs`; upgraded `connect.rs` to `18pt` heading, capsule pill CTAs, `1pt`-bordered `PAPER` cards with section labels, and monospace JSON (`userFixedPitchFontOfSize(12.5)`).
- **Verification:** `cargo test --manifest-path apps/paiku-native/Cargo.toml` (9/9 passed); bundled and ad-hoc signed `/tmp/PaikuUx.app` (`codesign --verify --deep --strict` passed; version `0.4.12`; `CFBundleIconFile=icon`). Ready for light QA.

---

## Light QA Note (2026-12-08 — `/tmp/PaikuUx.app` @ `0.4.12`, NO release)

- **Build & Unit Tests:** **PASS** — `/tmp/PaikuUx.app` (`0.4.12`, `CFBundleIconFile=icon`) passes `codesign --verify --deep --strict`; `cargo test --manifest-path apps/paiku-native/Cargo.toml` passes 9/9.
- **Live Launch / `:8787` / Screenshots / HID Splitter Smoke:** **UNKNOWN (blocked in sandbox)** — launching `/tmp/PaikuUx.app` in the sandbox failed on `~/Paiku` / WindowServer access, and unsandboxed execution was not permitted.
- **Status:** **Ready for user try** — run `open /tmp/PaikuUx.app` locally to visually verify cream `#F5F0E6` chrome, `INK` route pills, dark `#1F242E` terminal panes, `1pt` splitter hairlines, and MCP/browse polish. (`/Applications/Paiku.app` untouched; no release.)


