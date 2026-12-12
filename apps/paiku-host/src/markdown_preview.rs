//! GitHub Flavored Markdown → a small block tree for the native preview.
//! No network, no HTML execution. Callers paint the tree.

use crate::preview_highlight::{MAX_HIGHLIGHT_BYTES, MAX_HIGHLIGHT_LINES};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::path::{Path, PathBuf};

/// Glyphs the preview shows instead of raw Markdown markers.
pub const BULLET: &str = "• ";
pub const TASK_OPEN: &str = "☐ ";
pub const TASK_DONE: &str = "☑ ";
pub const QUOTE_BAR: &str = "│ ";
pub const RULE_LINE: &str = "────────";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageSource {
    /// Path relative to the Markdown file, or an absolute local path. Not fetched.
    Local(String),
    /// `http` / `https` (or any other non-file URL). Alt text only. Never fetched.
    Remote(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdInline {
    Text(String),
    Emphasis(Vec<MdInline>),
    Strong(Vec<MdInline>),
    Strike(Vec<MdInline>),
    Code(String),
    Link { url: String, children: Vec<MdInline> },
    Image { alt: String, source: ImageSource },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdItem {
    /// `Some` for a task list (`- [ ]` / `- [x]`). `None` for a normal item.
    pub checked: Option<bool>,
    pub blocks: Vec<MdBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdBlock {
    Heading { level: u8, inlines: Vec<MdInline> },
    Paragraph(Vec<MdInline>),
    Code(String),
    Quote(Vec<MdBlock>),
    List { ordered: bool, items: Vec<MdItem> },
    Table {
        header: Vec<Vec<MdInline>>,
        rows: Vec<Vec<Vec<MdInline>>>,
    },
    Rule,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdDoc {
    /// `shelf:` from YAML frontmatter, when present.
    pub shelf: Option<String>,
    /// Frontmatter title injected as an H1 when the body does not already use it.
    pub title: Option<String>,
    pub blocks: Vec<MdBlock>,
    pub truncated: bool,
}

/// Parse Markdown for preview. Frontmatter `title` / `shelf` are lifted out.
/// Input is capped at the same byte and line limits as other previews.
pub fn parse_markdown(content: &str) -> MdDoc {
    let (title, shelf, body) = split_frontmatter(content);
    let (body, truncated) = cap_body(body);
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    let parser = Parser::new_ext(body, options);
    let mut blocks = parse_events(parser);
    if let Some(title) = &title {
        blocks.insert(
            0,
            MdBlock::Heading {
                level: 1,
                inlines: vec![MdInline::Text(title.clone())],
            },
        );
    }
    MdDoc {
        shelf,
        title,
        blocks,
        truncated,
    }
}

/// Title to show above the body. `None` when the body already opens with the same H1.
pub fn frontmatter_title(content: &str) -> Option<String> {
    split_frontmatter(content).0
}

pub fn classify_image(dest: &str) -> ImageSource {
    let dest = dest.trim();
    let lower = dest.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.contains("://") {
        ImageSource::Remote(dest.to_string())
    } else {
        ImageSource::Local(dest.to_string())
    }
}

/// Local image file next to `markdown_file`. Missing files, non-images, and URLs are `None`.
/// This never opens a network connection.
pub fn resolve_local_image(markdown_file: &Path, source: &str) -> Option<PathBuf> {
    let source = source.trim();
    if source.is_empty() || source.contains("://") {
        return None;
    }
    let raw = Path::new(source);
    let candidate = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        markdown_file.parent()?.join(raw)
    };
    let ext = candidate.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp") {
        return None;
    }
    candidate.is_file().then_some(candidate)
}

/// `http` and `https` links are the only ones the preview opens.
pub fn openable_http_url(url: &str) -> Option<&str> {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        Some(trimmed)
    } else {
        None
    }
}

/// Plain text a reader sees: no `#`, no `- [ ]`, no table pipes.
pub fn visible_text(doc: &MdDoc) -> String {
    let mut out = String::new();
    if let Some(shelf) = &doc.shelf {
        out.push_str(shelf);
        out.push('\n');
    }
    for block in &doc.blocks {
        push_block_text(&mut out, block, 0);
    }
    out
}

fn push_block_text(out: &mut String, block: &MdBlock, depth: usize) {
    match block {
        MdBlock::Heading { inlines, .. } | MdBlock::Paragraph(inlines) => {
            push_inlines(out, inlines);
            out.push('\n');
        }
        MdBlock::Code(text) => {
            out.push_str(text);
            if !text.ends_with('\n') {
                out.push('\n');
            }
        }
        MdBlock::Quote(blocks) => {
            for block in blocks {
                out.push_str(QUOTE_BAR);
                push_block_text(out, block, depth);
            }
        }
        MdBlock::List { ordered, items } => {
            for (index, item) in items.iter().enumerate() {
                let pad = "  ".repeat(depth);
                out.push_str(&pad);
                if let Some(checked) = item.checked {
                    out.push_str(if checked { TASK_DONE } else { TASK_OPEN });
                } else if *ordered {
                    out.push_str(&format!("{}. ", index + 1));
                } else {
                    out.push_str(BULLET);
                }
                for (bi, block) in item.blocks.iter().enumerate() {
                    if bi > 0 {
                        out.push_str(&pad);
                    }
                    push_block_text(out, block, depth + 1);
                }
            }
        }
        MdBlock::Table { header, rows } => {
            for cell in header {
                push_inlines(out, cell);
                out.push(' ');
            }
            out.push('\n');
            for row in rows {
                for cell in row {
                    push_inlines(out, cell);
                    out.push(' ');
                }
                out.push('\n');
            }
        }
        MdBlock::Rule => {
            out.push_str(RULE_LINE);
            out.push('\n');
        }
    }
}

fn push_inlines(out: &mut String, inlines: &[MdInline]) {
    for inline in inlines {
        match inline {
            MdInline::Text(text) | MdInline::Code(text) => out.push_str(text),
            MdInline::Emphasis(inner)
            | MdInline::Strong(inner)
            | MdInline::Strike(inner)
            | MdInline::Link { children: inner, .. } => push_inlines(out, inner),
            MdInline::Image { alt, .. } => out.push_str(alt),
        }
    }
}

fn split_frontmatter(content: &str) -> (Option<String>, Option<String>, &str) {
    let bytes = content.as_bytes();
    if !(bytes.starts_with(b"---\n") || bytes.starts_with(b"---\r\n")) {
        return (None, None, content);
    }
    let mut offset = if bytes.starts_with(b"---\r\n") { 5 } else { 4 };
    let mut title: Option<String> = None;
    let mut shelf: Option<String> = None;
    let rest = &content[offset..];
    for line in rest.split_inclusive('\n') {
        let trimmed = line.trim().trim_end_matches('\r');
        offset += line.len();
        if trimmed == "---" {
            let body = &content[offset..];
            let title = title.filter(|t| !body_opens_with_same_h1(body, t));
            return (title, shelf, body);
        }
        if let Some(value) = yaml_value(trimmed, "title:") {
            title = Some(value);
        } else if let Some(value) = yaml_value(trimmed, "shelf:") {
            shelf = Some(value);
        }
    }
    (None, None, content)
}

fn yaml_value(line: &str, key: &str) -> Option<String> {
    let rest = line.strip_prefix(key)?.trim();
    let value = rest.trim_matches('"').trim_matches('\'');
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn body_opens_with_same_h1(body: &str, title: &str) -> bool {
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix("# ") {
            return heading.trim().eq_ignore_ascii_case(title.trim());
        }
        return false;
    }
    false
}

fn cap_body(body: &str) -> (&str, bool) {
    let mut lines = 0usize;
    for (index, ch) in body.char_indices() {
        if index >= MAX_HIGHLIGHT_BYTES {
            return (&body[..index], true);
        }
        if ch == '\n' {
            lines += 1;
            if lines >= MAX_HIGHLIGHT_LINES {
                let end = index + ch.len_utf8();
                return (&body[..end], true);
            }
        }
    }
    (body, false)
}

enum Frame {
    Blocks(Vec<MdBlock>),
    List { ordered: bool, items: Vec<MdItem> },
    Item { checked: Option<bool>, blocks: Vec<MdBlock> },
    Inlines(Vec<MdInline>),
    Table {
        header: Vec<Vec<MdInline>>,
        rows: Vec<Vec<Vec<MdInline>>>,
        row: Vec<Vec<MdInline>>,
        in_head: bool,
    },
    Cell(Vec<MdInline>),
}

enum InlineWrap {
    Heading(HeadingLevel),
    Emphasis,
    Strong,
    Strike,
    Link(String),
}

fn parse_events(parser: Parser<'_>) -> Vec<MdBlock> {
    let mut stack: Vec<Frame> = vec![Frame::Blocks(Vec::new())];
    let mut wraps: Vec<InlineWrap> = Vec::new();
    let mut code: Option<String> = None;
    let mut image: Option<(String, String)> = None;

    for event in parser {
        if let Some((dest, alt)) = image.as_mut() {
            match event {
                Event::Text(text) | Event::Code(text) => alt.push_str(&text),
                Event::End(TagEnd::Image) => {
                    let source = classify_image(dest);
                    let alt = alt.clone();
                    image = None;
                    push_inline(&mut stack, &mut wraps, MdInline::Image { alt, source });
                }
                Event::SoftBreak | Event::HardBreak => alt.push(' '),
                _ => {}
            }
            continue;
        }
        if let Some(buf) = code.as_mut() {
            match event {
                Event::Text(text) => buf.push_str(&text),
                Event::End(TagEnd::CodeBlock) => {
                    let text = code.take().unwrap_or_default();
                    push_block(&mut stack, MdBlock::Code(text));
                }
                _ => {}
            }
            continue;
        }
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                stack.push(Frame::Inlines(Vec::new()));
                wraps.push(InlineWrap::Heading(level));
            }
            Event::Start(Tag::Paragraph) => stack.push(Frame::Inlines(Vec::new())),
            Event::Start(Tag::BlockQuote(_)) => stack.push(Frame::Blocks(Vec::new())),
            Event::Start(Tag::CodeBlock(_)) => code = Some(String::new()),
            Event::Start(Tag::List(start)) => stack.push(Frame::List {
                ordered: start.is_some(),
                items: Vec::new(),
            }),
            Event::Start(Tag::Item) => stack.push(Frame::Item {
                checked: None,
                blocks: Vec::new(),
            }),
            Event::Start(Tag::Table(_)) => stack.push(Frame::Table {
                header: Vec::new(),
                rows: Vec::new(),
                row: Vec::new(),
                in_head: false,
            }),
            Event::Start(Tag::TableHead) => {
                if let Some(Frame::Table { in_head, .. }) = stack.last_mut() {
                    *in_head = true;
                }
            }
            Event::Start(Tag::TableRow) => {
                if let Some(Frame::Table { row, .. }) = stack.last_mut() {
                    row.clear();
                }
            }
            Event::Start(Tag::TableCell) => stack.push(Frame::Cell(Vec::new())),
            Event::Start(Tag::Emphasis) => {
                stack.push(Frame::Inlines(Vec::new()));
                wraps.push(InlineWrap::Emphasis);
            }
            Event::Start(Tag::Strong) => {
                stack.push(Frame::Inlines(Vec::new()));
                wraps.push(InlineWrap::Strong);
            }
            Event::Start(Tag::Strikethrough) => {
                stack.push(Frame::Inlines(Vec::new()));
                wraps.push(InlineWrap::Strike);
            }
            Event::Start(Tag::Link { dest_url, .. }) => {
                stack.push(Frame::Inlines(Vec::new()));
                wraps.push(InlineWrap::Link(dest_url.to_string()));
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                image = Some((dest_url.to_string(), String::new()));
            }
            Event::End(TagEnd::Heading(_)) => finish_heading(&mut stack, &mut wraps),
            Event::End(TagEnd::Paragraph) => finish_paragraph(&mut stack),
            Event::End(TagEnd::BlockQuote(_)) => {
                if let Some(Frame::Blocks(blocks)) = stack.pop() {
                    push_block(&mut stack, MdBlock::Quote(blocks));
                }
            }
            Event::End(TagEnd::List(_)) => {
                if let Some(Frame::List { ordered, items }) = stack.pop() {
                    push_block(&mut stack, MdBlock::List { ordered, items });
                }
            }
            Event::End(TagEnd::Item) => {
                if let Some(Frame::Item { checked, blocks }) = stack.pop() {
                    if let Some(Frame::List { items, .. }) = stack.last_mut() {
                        items.push(MdItem { checked, blocks });
                    }
                }
            }
            Event::End(TagEnd::TableCell) => {
                if let Some(Frame::Cell(inlines)) = stack.pop() {
                    if let Some(Frame::Table { row, .. }) = stack.last_mut() {
                        row.push(inlines);
                    }
                }
            }
            Event::End(TagEnd::TableRow) => {
                if let Some(Frame::Table {
                    header,
                    rows,
                    row,
                    in_head,
                }) = stack.last_mut()
                {
                    let cells = std::mem::take(row);
                    if *in_head {
                        *header = cells;
                    } else if !cells.is_empty() {
                        rows.push(cells);
                    }
                }
            }
            Event::End(TagEnd::TableHead) => {
                // Header cells are direct children of TableHead (no TableRow).
                if let Some(Frame::Table {
                    header,
                    row,
                    in_head,
                    ..
                }) = stack.last_mut()
                {
                    if header.is_empty() && !row.is_empty() {
                        *header = std::mem::take(row);
                    }
                    *in_head = false;
                }
            }
            Event::End(TagEnd::Table) => {
                if let Some(Frame::Table { header, rows, .. }) = stack.pop() {
                    push_block(&mut stack, MdBlock::Table { header, rows });
                }
            }
            Event::End(TagEnd::Emphasis)
            | Event::End(TagEnd::Strong)
            | Event::End(TagEnd::Strikethrough)
            | Event::End(TagEnd::Link) => finish_inline(&mut stack, &mut wraps),
            Event::End(_) => {}
            Event::Text(text) => {
                push_inline(&mut stack, &mut wraps, MdInline::Text(text.to_string()))
            }
            Event::Code(text) => {
                push_inline(&mut stack, &mut wraps, MdInline::Code(text.to_string()))
            }
            Event::Html(text) | Event::InlineHtml(text) => {
                push_inline(&mut stack, &mut wraps, MdInline::Text(text.to_string()))
            }
            Event::SoftBreak => push_inline(&mut stack, &mut wraps, MdInline::Text(" ".into())),
            Event::HardBreak => push_inline(&mut stack, &mut wraps, MdInline::Text("\n".into())),
            Event::Rule => push_block(&mut stack, MdBlock::Rule),
            Event::TaskListMarker(checked) => {
                if let Some(Frame::Item { checked: slot, .. }) = stack.last_mut() {
                    *slot = Some(checked);
                }
            }
            Event::Start(_) | Event::FootnoteReference(_) | Event::InlineMath(_) | Event::DisplayMath(_) => {}
        }
    }

    match stack.pop() {
        Some(Frame::Blocks(blocks)) => blocks,
        _ => Vec::new(),
    }
}

fn finish_heading(stack: &mut Vec<Frame>, wraps: &mut Vec<InlineWrap>) {
    let inlines = match stack.pop() {
        Some(Frame::Inlines(inlines)) => inlines,
        other => {
            if let Some(frame) = other {
                stack.push(frame);
            }
            return;
        }
    };
    let level = match wraps.pop() {
        Some(InlineWrap::Heading(level)) => heading_u8(level),
        _ => 1,
    };
    push_block(stack, MdBlock::Heading { level, inlines });
}

fn finish_paragraph(stack: &mut Vec<Frame>) {
    let inlines = match stack.pop() {
        Some(Frame::Inlines(inlines)) => inlines,
        other => {
            if let Some(frame) = other {
                stack.push(frame);
            }
            return;
        }
    };
    if !inlines.is_empty() {
        push_block(stack, MdBlock::Paragraph(inlines));
    }
}

fn finish_inline(stack: &mut Vec<Frame>, wraps: &mut Vec<InlineWrap>) {
    let children = match stack.pop() {
        Some(Frame::Inlines(inlines)) => inlines,
        other => {
            if let Some(frame) = other {
                stack.push(frame);
            }
            return;
        }
    };
    let inline = match wraps.pop() {
        Some(InlineWrap::Emphasis) => MdInline::Emphasis(children),
        Some(InlineWrap::Strong) => MdInline::Strong(children),
        Some(InlineWrap::Strike) => MdInline::Strike(children),
        Some(InlineWrap::Link(url)) => MdInline::Link { url, children },
        _ => MdInline::Text(String::new()),
    };
    push_inline(stack, wraps, inline);
}

fn heading_u8(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn push_block(stack: &mut Vec<Frame>, block: MdBlock) {
    match stack.last_mut() {
        Some(Frame::Blocks(blocks) | Frame::Item { blocks, .. }) => blocks.push(block),
        _ => {}
    }
}

fn push_inline(stack: &mut Vec<Frame>, _wraps: &mut [InlineWrap], inline: MdInline) {
    let accepts = matches!(
        stack.last(),
        Some(Frame::Inlines(_) | Frame::Cell(_))
    );
    if accepts {
        if let Some(Frame::Inlines(inlines) | Frame::Cell(inlines)) = stack.last_mut() {
            inlines.push(inline);
        }
    } else {
        push_block(stack, MdBlock::Paragraph(vec![inline]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = "\
# Title

A paragraph with **bold**, *italic*, ~~strike~~, and `code`.

```
let answer = 42;
```

> a quote

- bullet

1. first

- [ ] open task
- [x] done task

| Name | Value |
| --- | --- |
| a | b |

See [Paiku](https://example.com/paiku) and <https://example.com/auto>.

---

## Second

### Third
";

    #[test]
    fn fixture_renders_gfm_structure_without_raw_markers() {
        let doc = parse_markdown(FIXTURE);
        assert!(doc.blocks.iter().any(|b| matches!(b, MdBlock::Heading { level: 1, .. })));
        assert!(doc.blocks.iter().any(|b| matches!(b, MdBlock::Heading { level: 2, .. })));
        assert!(doc.blocks.iter().any(|b| matches!(b, MdBlock::Heading { level: 3, .. })));
        assert!(doc.blocks.iter().any(|b| matches!(
            b,
            MdBlock::Paragraph(inlines)
                if has_strong(inlines) && has_em(inlines) && has_strike(inlines) && has_code(inlines)
        )));
        assert!(doc.blocks.iter().any(|b| matches!(b, MdBlock::Code(text) if text.contains("answer"))));
        assert!(doc.blocks.iter().any(|b| matches!(b, MdBlock::Quote(_))));
        assert!(doc.blocks.iter().any(|b| matches!(b, MdBlock::List { ordered: false, items } if items.iter().any(|i| i.checked.is_none()))));
        assert!(doc.blocks.iter().any(|b| matches!(b, MdBlock::List { ordered: true, .. })));
        assert!(doc.blocks.iter().any(|b| matches!(
            b,
            MdBlock::List { items, .. } if items.iter().any(|i| i.checked == Some(false))
                && items.iter().any(|i| i.checked == Some(true))
        )));
        assert!(doc.blocks.iter().any(|b| matches!(
            b,
            MdBlock::Table { header, rows } if header.len() == 2 && rows.len() == 1
        )));
        assert!(doc.blocks.iter().any(|b| matches!(b, MdBlock::Rule)));
        assert!(link_urls(&doc).iter().any(|u| u == "https://example.com/paiku"));
        assert!(link_urls(&doc).iter().any(|u| u == "https://example.com/auto"));

        let visible = visible_text(&doc);
        assert!(visible.contains("Title"));
        assert!(visible.contains("bold"));
        assert!(visible.contains("let answer = 42;"));
        assert!(visible.contains(BULLET));
        assert!(visible.contains(TASK_OPEN));
        assert!(visible.contains(TASK_DONE));
        assert!(visible.contains(RULE_LINE));
        assert!(!visible.contains("##"));
        assert!(!visible.contains("- [ ]"));
        assert!(!visible.contains("- [x]"));
        assert!(!visible.contains("| Name |"));
    }

    #[test]
    fn resolve_local_image_only_existing_image_files() {
        let dir = std::env::temp_dir().join(format!("paiku-md-img-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let md = dir.join("note.md");
        std::fs::write(&md, "x").unwrap();
        let png = dir.join("shot.png");
        std::fs::write(&png, b"png").unwrap();
        assert_eq!(
            resolve_local_image(&md, "shot.png").as_deref(),
            Some(png.as_path())
        );
        assert!(resolve_local_image(&md, "missing.png").is_none());
        assert!(resolve_local_image(&md, "https://example.com/a.png").is_none());
        assert!(resolve_local_image(&md, "note.md").is_none());
        assert_eq!(openable_http_url("https://example.com/paiku"), Some("https://example.com/paiku"));
        assert!(openable_http_url("javascript:alert(1)").is_none());
        assert!(openable_http_url("file:///etc/passwd").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn images_stay_local_and_remote_is_not_a_fetch() {
        let doc = parse_markdown("![shot](photos/shot.png)\n\n![web](https://example.com/a.png)\n");
        let sources = image_sources(&doc);
        assert!(sources.iter().any(|s| matches!(s, ImageSource::Local(p) if p == "photos/shot.png")));
        assert!(sources.iter().any(|s| matches!(s, ImageSource::Remote(p) if p.starts_with("https://"))));
        assert_eq!(visible_text(&doc).contains("web"), true);
        assert_eq!(visible_text(&doc).contains("shot"), true);
    }

    #[test]
    fn frontmatter_title_and_shelf_without_dumping_dashes() {
        let raw = "---\ntitle: \"My note\"\nshelf: goals\n---\n\nBody text.\n";
        let doc = parse_markdown(raw);
        assert_eq!(doc.title.as_deref(), Some("My note"));
        assert_eq!(doc.shelf.as_deref(), Some("goals"));
        assert!(matches!(doc.blocks.first(), Some(MdBlock::Heading { level: 1, .. })));
        let visible = visible_text(&doc);
        assert!(visible.contains("My note"));
        assert!(visible.contains("goals"));
        assert!(visible.contains("Body text."));
        assert!(!visible.contains("---"));
    }

    #[test]
    fn frontmatter_title_skipped_when_body_h1_matches() {
        let raw = "---\ntitle: \"p-helper\"\n---\n\n# p-helper\n\nBody.\n";
        assert_eq!(frontmatter_title(raw), None);
        let doc = parse_markdown(raw);
        let headings = doc
            .blocks
            .iter()
            .filter(|b| matches!(b, MdBlock::Heading { level: 1, .. }))
            .count();
        assert_eq!(headings, 1);
    }

    #[test]
    fn oversized_input_is_capped() {
        let mut huge = String::new();
        for i in 0..(MAX_HIGHLIGHT_LINES + 500) {
            huge.push_str(&format!("line {i}\n"));
        }
        let doc = parse_markdown(&huge);
        assert!(doc.truncated);
        let visible = visible_text(&doc);
        assert!(visible.contains("line 0"));
        assert!(!visible.contains(&format!("line {}", MAX_HIGHLIGHT_LINES + 10)));
    }

    #[test]
    fn html_is_text() {
        let doc = parse_markdown("<script>alert(1)</script>\n\nHello\n");
        let visible = visible_text(&doc);
        assert!(visible.contains("<script>"));
        assert!(visible.contains("Hello"));
    }

    fn has_strong(inlines: &[MdInline]) -> bool {
        inlines.iter().any(|i| matches!(i, MdInline::Strong(_)))
    }
    fn has_em(inlines: &[MdInline]) -> bool {
        inlines.iter().any(|i| matches!(i, MdInline::Emphasis(_)))
    }
    fn has_strike(inlines: &[MdInline]) -> bool {
        inlines.iter().any(|i| matches!(i, MdInline::Strike(_)))
    }
    fn has_code(inlines: &[MdInline]) -> bool {
        inlines.iter().any(|i| matches!(i, MdInline::Code(_)))
    }

    fn link_urls(doc: &MdDoc) -> Vec<String> {
        let mut urls = Vec::new();
        for block in &doc.blocks {
            collect_links(block, &mut urls);
        }
        urls
    }

    fn collect_links(block: &MdBlock, urls: &mut Vec<String>) {
        match block {
            MdBlock::Heading { inlines, .. } | MdBlock::Paragraph(inlines) => {
                collect_inline_links(inlines, urls)
            }
            MdBlock::Quote(blocks) => {
                for block in blocks {
                    collect_links(block, urls);
                }
            }
            MdBlock::List { items, .. } => {
                for item in items {
                    for block in &item.blocks {
                        collect_links(block, urls);
                    }
                }
            }
            MdBlock::Table { header, rows } => {
                for cell in header {
                    collect_inline_links(cell, urls);
                }
                for row in rows {
                    for cell in row {
                        collect_inline_links(cell, urls);
                    }
                }
            }
            _ => {}
        }
    }

    fn collect_inline_links(inlines: &[MdInline], urls: &mut Vec<String>) {
        for inline in inlines {
            match inline {
                MdInline::Link { url, children } => {
                    urls.push(url.clone());
                    collect_inline_links(children, urls);
                }
                MdInline::Emphasis(inner)
                | MdInline::Strong(inner)
                | MdInline::Strike(inner) => collect_inline_links(inner, urls),
                _ => {}
            }
        }
    }

    fn image_sources(doc: &MdDoc) -> Vec<ImageSource> {
        let mut out = Vec::new();
        for block in &doc.blocks {
            if let MdBlock::Paragraph(inlines) = block {
                for inline in inlines {
                    if let MdInline::Image { source, .. } = inline {
                        out.push(source.clone());
                    }
                }
            }
        }
        out
    }
}
