//! Lightweight read-only syntax highlight + line-number gutter for file previews.
//! Uses syntect for tokenization; colors come from a small theme-derived palette.

use std::path::Path;
use std::sync::OnceLock;
use syntect::easy::ScopeRegionIterator;
use syntect::parsing::{ParseState, ScopeStack, SyntaxSet};
use syntect::util::LinesWithEndings;

/// Cap highlight work so large files stay snappy (PR1 / FR2).
pub const MAX_HIGHLIGHT_BYTES: usize = 256 * 1024;
pub const MAX_HIGHLIGHT_LINES: usize = 4_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb8 {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// Small token palette derived from editor theme tokens (FR2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviewPalette {
    pub foreground: Rgb8,
    pub muted: Rgb8,
    pub background: Rgb8,
    pub comment: Rgb8,
    pub string: Rgb8,
    pub keyword: Rgb8,
    pub number: Rgb8,
    pub typ: Rgb8,
    pub is_dark: bool,
}

impl PreviewPalette {
    /// Build accents from editor bg/fg/muted; readable on light and dark presets.
    pub fn from_editor(
        foreground: Rgb8,
        muted: Rgb8,
        background: Rgb8,
        is_dark: bool,
    ) -> Self {
        if is_dark {
            Self {
                foreground,
                muted,
                background,
                comment: muted,
                string: Rgb8::new(206, 145, 120),
                keyword: Rgb8::new(86, 156, 214),
                number: Rgb8::new(181, 206, 168),
                typ: Rgb8::new(78, 201, 176),
                is_dark,
            }
        } else {
            Self {
                foreground,
                muted,
                background,
                comment: muted,
                string: Rgb8::new(163, 21, 21),
                keyword: Rgb8::new(0, 0, 255),
                number: Rgb8::new(9, 134, 88),
                typ: Rgb8::new(38, 127, 153),
                is_dark,
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextRun {
    pub text: String,
    pub color: Rgb8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightedPreview {
    pub runs: Vec<TextRun>,
    /// True when content is a status/error message (no fake gutter).
    pub plain_message: bool,
    pub truncated: bool,
}

fn syntax_set() -> &'static SyntaxSet {
    static SET: OnceLock<SyntaxSet> = OnceLock::new();
    SET.get_or_init(SyntaxSet::load_defaults_newlines)
}

/// Map file path / extension to a syntect syntax name (best-effort).
pub fn syntax_for_path(path: &str) -> &'static str {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "rs" => "Rust",
        "ts" | "tsx" => "TypeScript",
        "js" | "jsx" | "mjs" | "cjs" => "JavaScript",
        "json" => "JSON",
        "md" | "markdown" | "mdx" => "Markdown",
        "toml" => "TOML",
        "sh" | "bash" | "zsh" => "Bourne Again Shell (bash)",
        "py" => "Python",
        "css" => "CSS",
        "html" | "htm" => "HTML",
        "yaml" | "yml" => "YAML",
        "swift" => "Swift",
        "go" => "Go",
        "c" => "C",
        "h" | "hpp" | "hh" => "C++",
        "cpp" | "cc" | "cxx" => "C++",
        "rb" => "Ruby",
        "java" => "Java",
        _ => "Plain Text",
    }
}

fn color_for_scopes(scopes: &str, palette: &PreviewPalette) -> Rgb8 {
    let s = scopes.to_ascii_lowercase();
    if s.contains("comment") {
        palette.comment
    } else if s.contains("string") || s.contains("markup.raw") {
        palette.string
    } else if s.contains("constant.numeric")
        || s.contains("constant.character.numeric")
        || s.contains("constant.language")
    {
        palette.number
    } else if s.contains("keyword")
        || s.contains("storage")
        || s.contains("variable.language")
        || s.contains("markup.heading")
        || s.contains("punctuation.definition.heading")
    {
        palette.keyword
    } else if s.contains("entity.name.type")
        || s.contains("support.type")
        || s.contains("entity.name.class")
        || s.contains("entity.name.struct")
        || s.contains("entity.name.enum")
        || s.contains("entity.name.section")
        || s.contains("entity.name.tag")
        || s.contains("support.type.property-name")
    {
        palette.typ
    } else if s.contains("entity.name.function") || s.contains("support.function") {
        palette.typ
    } else {
        palette.foreground
    }
}

fn push_run(runs: &mut Vec<TextRun>, text: &str, color: Rgb8) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = runs.last_mut() {
        if last.color == color {
            last.text.push_str(text);
            return;
        }
    }
    runs.push(TextRun {
        text: text.to_string(),
        color,
    });
}

fn line_count(content: &str) -> usize {
    if content.is_empty() {
        return 0;
    }
    let mut n = content.bytes().filter(|&b| b == b'\n').count();
    if !content.ends_with('\n') {
        n += 1;
    }
    n
}

fn gutter_width(total_lines: usize) -> usize {
    let digits = total_lines.max(1).to_string().len();
    digits.max(2)
}

/// Highlight `content` for `path` with a line-number gutter (FR1/FR2).
/// Caps at [`MAX_HIGHLIGHT_BYTES`] / [`MAX_HIGHLIGHT_LINES`]; remainder noted as truncated.
pub fn highlight_text(path: &str, content: &str, palette: &PreviewPalette) -> HighlightedPreview {
    let total_lines = line_count(content);
    let byte_cap = content.len().min(MAX_HIGHLIGHT_BYTES);
    let mut end = byte_cap;
    // Avoid splitting a UTF-8 codepoint.
    while end > 0 && !content.is_char_boundary(end) {
        end -= 1;
    }
    let mut slice = &content[..end];
    let mut truncated = content.len() > end;

    let mut line_budget = MAX_HIGHLIGHT_LINES;
    let mut cut_at = slice.len();
    for (i, _) in slice.match_indices('\n') {
        line_budget = line_budget.saturating_sub(1);
        if line_budget == 0 {
            cut_at = i + 1;
            truncated = true;
            break;
        }
    }
    slice = &slice[..cut_at];
    let shown_lines = line_count(slice).max(if slice.is_empty() { 0 } else { 1 });
    let width = gutter_width(if truncated {
        shown_lines.max(total_lines.min(MAX_HIGHLIGHT_LINES))
    } else {
        total_lines
    });

    let ss = syntax_set();
    let wanted = syntax_for_path(path);
    let syntax = ss
        .find_syntax_by_name(wanted)
        .or_else(|| match wanted {
            "TypeScript" => ss.find_syntax_by_name("JavaScript"),
            "TOML" => ss.find_syntax_by_name("YAML"),
            "Swift" => ss.find_syntax_by_name("Rust"),
            _ => None,
        })
        .or_else(|| {
            Path::new(path)
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|ext| ss.find_syntax_by_extension(ext))
        })
        .unwrap_or_else(|| ss.find_syntax_plain_text());

    let mut parse_state = ParseState::new(syntax);
    let mut stack = ScopeStack::new();
    let mut runs = Vec::new();
    let mut line_no = 0usize;

    for line in LinesWithEndings::from(slice) {
        line_no += 1;
        let gutter = format!("{line_no:>width$} │ ");
        push_run(&mut runs, &gutter, palette.muted);

        let ops = parse_state.parse_line(line, ss).unwrap_or_default();
        // Apply op first, then color the region under the updated stack (syntect docs).
        for (region, op) in ScopeRegionIterator::new(&ops, line) {
            let _ = stack.apply(op);
            if region.is_empty() {
                continue;
            }
            let scopes = format!("{stack}");
            let color = color_for_scopes(&scopes, palette);
            push_run(&mut runs, region, color);
        }
    }

    if truncated {
        let note = format!(
            "\n… truncated preview (first {shown_lines} lines / {MAX_HIGHLIGHT_BYTES} bytes)\n"
        );
        push_run(&mut runs, &note, palette.muted);
    }

    HighlightedPreview {
        runs,
        plain_message: false,
        truncated,
    }
}

/// Plain status / binary message — no gutter (FR1).
pub fn plain_message(text: &str, color: Rgb8) -> HighlightedPreview {
    HighlightedPreview {
        runs: vec![TextRun {
            text: text.to_string(),
            color,
        }],
        plain_message: true,
        truncated: false,
    }
}

/// Concatenate runs to a single string (tests / debug).
pub fn runs_to_string(runs: &[TextRun]) -> String {
    runs.iter().map(|r| r.text.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light_palette() -> PreviewPalette {
        PreviewPalette::from_editor(
            Rgb8::new(30, 30, 30),
            Rgb8::new(108, 108, 108),
            Rgb8::new(255, 255, 255),
            false,
        )
    }

    #[test]
    fn syntax_mapping_covers_required_extensions() {
        assert_eq!(syntax_for_path("a.rs"), "Rust");
        assert_eq!(syntax_for_path("a.ts"), "TypeScript");
        assert_eq!(syntax_for_path("a.tsx"), "TypeScript");
        assert_eq!(syntax_for_path("a.js"), "JavaScript");
        assert_eq!(syntax_for_path("a.json"), "JSON");
        assert_eq!(syntax_for_path("a.md"), "Markdown");
        assert_eq!(syntax_for_path("a.toml"), "TOML");
        assert_eq!(syntax_for_path("a.sh"), "Bourne Again Shell (bash)");
        assert_eq!(syntax_for_path("a.py"), "Python");
        assert_eq!(syntax_for_path("a.css"), "CSS");
        assert_eq!(syntax_for_path("a.html"), "HTML");
    }

    #[test]
    fn gutter_and_rust_keywords() {
        let src = "fn main() {\n    let x = 1;\n}\n";
        let out = highlight_text("src/main.rs", src, &light_palette());
        assert!(!out.plain_message);
        let text = runs_to_string(&out.runs);
        assert!(text.contains("1 │ "), "{text}");
        assert!(text.contains("2 │ "), "{text}");
        assert!(text.contains("fn main"), "{text}");
        // Keyword should not be solely foreground for the whole file.
        let colors: std::collections::HashSet<_> =
            out.runs.iter().map(|r| r.color).collect();
        assert!(colors.len() > 1, "expected syntax colors, got {colors:?}");
    }

    #[test]
    fn plain_message_has_no_gutter() {
        let out = plain_message("(binary)", light_palette().foreground);
        assert!(out.plain_message);
        assert!(!runs_to_string(&out.runs).contains("│"));
    }

    #[test]
    fn caps_large_input() {
        let mut big = String::new();
        for i in 0..(MAX_HIGHLIGHT_LINES + 50) {
            big.push_str(&format!("line {i}\n"));
        }
        let out = highlight_text("notes.txt", &big, &light_palette());
        assert!(out.truncated);
        let text = runs_to_string(&out.runs);
        assert!(text.contains("truncated"), "{text}");
        assert!(!text.contains(&format!("{} │", MAX_HIGHLIGHT_LINES + 1)));
    }

    #[test]
    fn byte_cap_truncates() {
        let chunk = "abcdefghij"; // 10 bytes
        let mut big = String::new();
        while big.len() < MAX_HIGHLIGHT_BYTES + 100 {
            big.push_str(chunk);
            big.push('\n');
        }
        let out = highlight_text("blob.txt", &big, &light_palette());
        assert!(out.truncated);
    }
}
