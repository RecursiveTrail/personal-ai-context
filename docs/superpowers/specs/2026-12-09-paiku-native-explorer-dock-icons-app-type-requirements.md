# Explorer dock icons + app UI type — Requirements

**Date:** 2026-12-09  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.21**
**Related:** Collapse/Expand on Terminal `btn_tree` + browse `btn_collapse` ([`widgets.rs`](../../../apps/paiku-native/src/ui/widgets.rs) `apply_explorer_collapse_icon`); design tokens [`docs/agent-kb/paiku-design-tokens.md`](../../agent-kb/paiku-design-tokens.md); chrome pills  
**Target:** **0.4.21** (can ship with terminal context-menu paste / preview-pill polish, or same patch train)

## Problem

Explorer Collapse/Expand uses **SF Symbol chevrons** (`chevron.left` / `chevron.right`), which read as “previous/next” rather than “show/hide side panel.” Users want clearer **dock-to-left / dock-to-right** affordances ([Material Symbols Outlined `dock_to_left` / `dock_to_right`](https://fonts.google.com/icons?selected=Material+Symbols+Outlined:dock_to_left:FILL@0;wght@400;GRAD@0;opsz@24)). Separately, chrome UI still uses generic **system UI fonts** only — opportunity for a more intentional Paiku typeface without fighting cream-chrome rules.

## Goals

- Replace explorer collapse icons with **dock_to_left / dock_to_right** (Material Symbols Outlined, opsz 24, weight 400, FILL 0) — not chevrons/`<>` glyphs.
- Same icons on **Terminal** explorer and **Shelves/Skills** browse collapse controls.
- Icons remain **template / monochrome**, tinted with chrome ink (readable on cream); tooltip / accessibility strings stay “Collapse explorer” / “Expand explorer”.
- Optionally introduce a **bundled UI font** for chrome labels (nav, explorer header, banners, Connect headings) — Terminal grid / syntect / prefs terminal font stay on the existing mono path.

## Non-goals

- Redesigning the whole icon system or replacing every SF Symbol in the app.
- Changing collapse behavior, splitter math, or where the button lives (still on explorer / Terminal root, not hidden toolbar).
- Web fonts at runtime / Google CDN loads (offline, local-first).
- Changing TermView / PTY font (Preferences terminal font remains).
- Purple/glow/Inter-default “AI UI” look; no cream+terracotta serif cliché for display.

## Users & flows

1. Explorer open → control shows **dock_to_left** → click → explorer collapses (narrow) → control becomes **dock_to_right**.
2. Explorer collapsed → **dock_to_right** → click → expands → back to dock_to_left.
3. Tooltip/VoiceOver still say Collapse / Expand (not “dock”).
4. (If font ships) Chrome labels use the chosen Paiku UI face; Terminal pane unchanged.

## UX / parity

- Cream chrome unchanged; icon size ~ fits `CHROME_BTN_H` (~28pt hit; glyph ~16–20pt).
- Match prior collapse **behavior** — only the glyph changes (user-approved visual).
- Material icons: outlined, not filled; color follows theme ink (not fixed `#e3e3e3` from the Google Fonts preview — that gray is for dark gallery pages).

### Icon mapping (locked)

| State | Glyph | Meaning on click |
|-------|--------|------------------|
| Explorer **expanded** | `dock_to_left` | Collapse / hide side panel |
| Explorer **collapsed** | `dock_to_right` | Expand / show side panel |

If Material asset load fails at runtime: fall back to current SF Symbols (`chevron.*`) or closest SF Symbol (`sidebar.left` / `sidebar.right`) — must not show empty button.

## Functional requirements

### FR1 — Bundled dock icons

- Ship **local** assets for `dock_to_left` and `dock_to_right` (preferred: PDF/SVG template images under `apps/paiku-native/resources/icons/` or similar), derived from Material Symbols Outlined (Apache-2.0 — keep LICENSE note in folder or third-party notices).
- Do **not** fetch Google Fonts at runtime.

### FR2 — `apply_explorer_collapse_icon`

- Update `apply_explorer_collapse_icon` to set the dock images per mapping above (template rendering + ink tint).
- Keep `icon_button` / accessibility / tooltip contract.
- Terminal + browse both pick up the change via the shared helper.

### FR3 — App UI font (IBM Plex Sans — locked)

- Bundle **IBM Plex Sans** (OFL) as an app resource (at least Regular + SemiBold/Bold for chrome); register with Core Text / `NSFont` at launch.
- Apply to chrome: nav route labels, folder basename, explorer headers, banner summary, Connect headings, pack chooser body — **not** TermView grid; code preview mono stays on existing fixed-pitch path unless already system mono.
- Document the face + sizes in `docs/agent-kb/paiku-design-tokens.md`.
- Prefs “terminal font” remains independent.
- Keep attribution / LICENSE with the font files under `resources/`.

## Performance / reliability

- Icons load from bundle (no network). Missing asset → SF Symbol fallback, never blank control.
- Font registration once at launch; failure → system font (no crash).

## Reliability / anti-regressions

- Collapse still on Terminal **root** (visible when toolbar hidden).
- Splitters / tree / preview / typing unchanged.
- No WKWebView for icons/fonts.

## Technical constraints

- Touch: `apps/paiku-native/src/ui/widgets.rs`, resources, optionally `tokens.rs` / label call sites for font; Terminal + browse already share the helper.
- Pack / MCP: none.
- License: Material Symbols — Apache License 2.0; keep attribution.

## Acceptance criteria (for paiku-qa)

- [ ] AC1 Expanded explorer shows dock_to_left-style icon (not chevron).
- [ ] AC2 Collapsed explorer shows dock_to_right-style icon.
- [ ] AC3 Click still toggles collapse on Terminal and Shelves/Skills.
- [ ] AC4 Tooltips remain Collapse / Expand explorer; VoiceOver not empty.
- [ ] AC5 Offline / no network required for icons.
- [ ] AC6 Chrome labels use **IBM Plex Sans**; TermView font unchanged; tokens doc updated.
- [ ] AC7 Theme Save still tints chrome ink; icons remain visible on cream.

## Test plan sketch

- Manual: toggle Terminal + Skills collapse; screenshot both states; kill network and relaunch; confirm chrome labels are IBM Plex Sans (not SF) and TermView unchanged.
- Automated: optional unit test that mapping picks the expected asset name for collapsed true/false.

## Out of scope follow-ups

- Full Material icon set for tabs / MCP.
- Variable-axis icon animation.

## Decisions log

- **2026-12-09:** User: use Material Symbols **dock_to_left / dock_to_right** instead of `<>` / chevrons; open to a nicer app font.
- **2026-12-09:** User locked UI face to **IBM Plex Sans** (options Source Sans 3 / system deferred).

## Handoff

- Next: **paiku-qa** AC1–AC7.
- Parity: **paiku-pm** (chrome / explorer) — drive to usable PASS.

### paiku-dev implementation note
- Requirements: this doc
- Changed: `widgets.rs` dock_to_left/right template images; `ui/fonts.rs` + `resources/fonts/*.otf` IBM Plex Sans; bundle script copies fonts; chrome buttons/pills use `ui_font`; tokens doc updated
- Tests run: native 35 passed; host 106 passed
- Known gaps: icons are drawn Material-*style* templates (not official glyph SVGs); still match dock left/right affordance
- Ready for: paiku-qa
