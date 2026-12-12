# GitHub-style Markdown preview — Requirements

**Date:** 2026-12-12
**Owner:** paiku-owner
**Status:** Implemented — ready for paiku-qa
**Related:** shared preview `apps/paiku-native/src/ui/preview_text.rs` (`set_markdown_preview`); inventory preview rows (Terminal, Shelves, Skills); [`docs/agent-kb/paiku-terminal.md`](../../agent-kb/paiku-terminal.md) item 5b

## Problem

Opening a `.md` file in Paiku shows a simplified read-only preview: headings, bullets, quotes, bold, and inline code, painted as a single run of text. GitHub’s Markdown preview renders the document: paragraphs, fenced code, tables, task lists, links, and rules, with the spacing and heading scale people already know. Pack skills and shelf notes are Markdown. The preview does not look like the file people just saw on GitHub.

## Goals

- Markdown preview in Paiku reads like GitHub’s rendered Markdown file.
- The same renderer serves Terminal, Shelves, and Skills. All three already call `set_markdown_preview`.
- The preview stays native AppKit text. No web view.
- Preferences editor colors still tint the preview (background, body text, muted text).

## Non-goals

- A WKWebView, React page, or embedded browser to host GitHub’s CSS.
- Editing Markdown in the preview. It stays read-only. Edit in Terminal.
- Fetching remote images or other network assets.
- Raw HTML, embedded scripts, Mermaid, math, footnotes, or GitHub-only widgets (issue mentions, emoji shortcodes beyond what the parser already emits as text).
- Changing when a file opens as Markdown. `*.md` / `*.markdown` / `*.mdx` stay on this preview. Other text stays gutter + syntect.
- A new release tag in this slice.

## Users & flows

1. The user opens a Markdown file from the Terminal tree, ⌘P, Shelves, or Skills. The preview shows the rendered document, not the raw `#` marks.
2. The user switches Preferences editor theme and saves. The same document repaints in the new colors, still with GitHub-like structure.
3. A file with a table, a task list, and a fenced code block shows those as a table, checkboxes, and a code block.

## UX / parity

- Match prior Paiku chrome? **Y** for the window, nav, and preview chrome (tabs, padding, right-click). **N** for the Markdown body, user-approved: render it the way GitHub’s preview does.
- Heading scale follows GitHub’s article: H1 largest, then H2–H6 stepping down. Body copy is a proportional system font. Code is monospaced.
- Paragraphs have space between them. Lists indent. A blockquote has a left bar and muted text. A fenced code block sits in a distinct block (background separated from the page). A horizontal rule is a line.
- Tables show a header row and aligned columns, readable without horizontal overlap of the cells. A wide table may scroll horizontally inside the preview.
- Task list items show a checked or empty mark, not the raw `- [ ]`.
- Links are colored and underlined. Clicking one opens that `http` or `https` URL in the default browser. Other URL schemes do nothing.
- Images: a local path relative to the file, when the file exists and is a common image (`png`, `jpg`, `jpeg`, `gif`, `webp`), is shown inline, scaled to the preview width. A remote image is the alt text only. No network fetch.
- YAML frontmatter stays Paiku’s current treatment: the title becomes the top heading when the body has no matching H1, and `shelf:` shows as a muted line. The rest of the frontmatter is not dumped as raw `---`.
- Colors come from the current editor palette (background, foreground, muted, and a code-block tint derived from that palette). Do not hard-code GitHub’s light-only page color.

## Functional requirements

- FR1 **One renderer.** Replace the line-by-line Markdown painter in `set_markdown_preview` with a GitHub Flavored Markdown parse of the body. Terminal, Shelves, and Skills keep calling that function. Do not add a second preview path.
- FR2 **GFM blocks and spans.** Render: headings 1–6, paragraphs, line breaks, emphasis, strong, strikethrough, inline code, fenced and indented code blocks, links, autolinks, blockquotes, unordered lists, ordered lists, task lists, tables, and thematic breaks.
- FR3 **GitHub document layout.** Spacing, heading sizes, list indent, quote bar, code block, and table header must be visually distinct the way a GitHub rendered file is. A heading is not the same size and weight as the paragraph under it.
- FR4 **Links.** `http` and `https` links open in the default browser on click. The preview stays read-only otherwise (no typing, no caret editing).
- FR5 **Images.** Local relative images render inline. Missing files and remote URLs show alt text. No request leaves the machine.
- FR6 **Frontmatter.** Keep the existing title and `shelf:` header behavior for notes that start with `---`.
- FR7 **Caps.** Keep the existing preview cap (about 256 KiB / 4000 lines). Over the cap, show the same truncation behavior the preview already uses. Do not parse unbounded files on the UI thread beyond that cap.
- FR8 **Theme.** Preferences Save reapplies editor colors to an open Markdown preview without restarting the app.

## Performance requirements

- PR1 Opening a capped Markdown file paints without a beachball. Parsing stays inside the existing preview cap.
- PR2 The terminal grid, launch, and `:8787` are untouched.

## Reliability / anti-regressions

- No WKWebView UI; no dual chrome; no half-pane.
- No `.expect` on recoverable launch/bind failures.
- Capture `:8787` unchanged.
- Non-Markdown previews keep line gutters and syntect.
- Preview tabs, per-tab close, right-click (Add to Terminal / Copy location), and reveal-in-tree stay as they are.
- HTML in the source is shown as text, not interpreted.

## Technical constraints

- Touch: `apps/paiku-native` preview text (`ui/preview_text.rs` and the call sites that already use it). A small pure parse/layout helper may live next to that file or in `paiku-host` if it must be tested without AppKit.
- Pack format / MCP contract impact: **none**.
- Platforms: macOS native first.
- Do not add a web engine. An in-process GFM parser is the expected tool.

## Acceptance criteria (for paiku-qa)

- [ ] AC1 A fixture with H1–H3, a paragraph, **bold**, *italic*, ~~strike~~, `` `code` ``, a fenced block, a quote, a bullet list, a numbered list, a task list, a table, a link, and a `---` rule renders each of those. Raw marker characters (`##`, `- [ ]`, `|`) are not the visible text.
- [ ] AC2 The same file opened from Terminal, Shelves, and Skills uses that rendering.
- [ ] AC3 Clicking an `https` link opens it in the default browser. The preview does not become editable.
- [ ] AC4 A local `png` next to the Markdown file appears in the preview. A `https://` image does not trigger a network fetch; its alt text is visible.
- [ ] AC5 A note with YAML frontmatter still shows its title and shelf line, then the rendered body.
- [ ] AC6 Preferences Save changes the preview’s background and text color. A `.rs` file opened beside it still has the gutter and syntect highlight.
- [ ] AC7 `cargo test` for the Markdown fixture parser passes. A capped oversized input does not hang the test.

## Test plan sketch (for paiku-qa)

- Automated: a pure function turns a fixture string into a block list (heading level, paragraph, code, table, task state, link URL, image source). Assert the cases in AC1. Assert remote image sources are not fetched.
- Manual: open the fixture from Terminal and from Shelves or Skills. Click the link. Toggle editor theme and Save. Open a non-Markdown file and confirm the gutter preview.

## Out of scope follow-ups

- Syntax highlighting inside fenced code blocks (GitHub colors the code; this slice only needs a monospaced block).
- Clickable anchor links to headings inside the file.
- Mermaid and math.

## Handoff

- Next: **paiku-qa** verifies the acceptance criteria above.
- Parity: **paiku-pm** gate required before done — Terminal, Shelves, and Skills previews are inventory surfaces. PM drives until usable PASS (GitHub-like Markdown in all three, non-Markdown preview unchanged). No waiting idle.

### paiku-dev implementation note
- Requirements: `docs/superpowers/specs/2026-12-12-paiku-github-markdown-preview-requirements.md`
- Changed: `apps/paiku-host/src/markdown_preview.rs` (`resolve_local_image`, `openable_http_url`), `apps/paiku-native/src/ui/markdown_paint.rs` (AppKit painter), `ui/preview_text.rs` (`set_markdown_preview` now paints the parsed document), Terminal and Shelves/Skills pass the file path so a local image resolves next to the note.
- Tests run: `cargo test --manifest-path apps/paiku-host/Cargo.toml --lib -- markdown_preview` (7 passed). `cargo test --manifest-path apps/paiku-native/Cargo.toml -- preview_text` (3 passed). `cargo check --manifest-path apps/paiku-native/Cargo.toml` passed.
- Known gaps vs acceptance: fenced code is monospaced with a tint, and tables are aligned monospace columns with a header band. No in-app click of an https link yet. Remote images are alt text only.
- Ready for: paiku-qa
