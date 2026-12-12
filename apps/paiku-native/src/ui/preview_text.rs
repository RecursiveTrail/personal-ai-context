//! Apply host highlight runs (gutter + syntax) to an AppKit `NSTextView`.

use crate::ui::theme::{is_dark_preset, EditorTokens, Rgb};
use crate::ui::widgets::apply_editor_colors;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, AnyThread};
use objc2_app_kit::{NSColor, NSFont, NSFontAttributeName, NSForegroundColorAttributeName, NSTextView};
use objc2_foundation::{NSMutableAttributedString, NSRange, NSString};
use paiku_host::preview_highlight::{
    highlight_text, plain_message, HighlightedPreview, PreviewPalette, Rgb8, TextRun,
};

fn rgb8_from(rgb: Rgb) -> Rgb8 {
    Rgb8::new(
        (rgb.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb.b.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

pub fn palette_for_editor(editor: &EditorTokens, theme_id: &str) -> PreviewPalette {
    PreviewPalette::from_editor(
        rgb8_from(editor.foreground),
        rgb8_from(editor.muted),
        rgb8_from(editor.background),
        is_dark_preset(theme_id),
    )
}

pub fn current_editor_palette() -> PreviewPalette {
    let prefs = paiku_host::terminal_prefs::load_prefs();
    let preset = crate::ui::theme::get_preset(&prefs.editor_theme_id);
    palette_for_editor(&preset.editor, preset.id)
}

pub(crate) fn ns_color(c: Rgb8) -> Retained<NSColor> {
    NSColor::colorWithCalibratedRed_green_blue_alpha(
        c.r as f64 / 255.0,
        c.g as f64 / 255.0,
        c.b as f64 / 255.0,
        1.0,
    )
}

fn build_attributed(
    runs: &[TextRun],
    font_size: f64,
    default_fg: Rgb8,
) -> Retained<NSMutableAttributedString> {
    let font = NSFont::userFixedPitchFontOfSize(font_size)
        .unwrap_or_else(|| NSFont::systemFontOfSize(font_size));
    let mut full = String::new();
    for r in runs {
        full.push_str(&r.text);
    }
    let ns = NSString::from_str(&full);
    let attr = NSMutableAttributedString::initWithString(NSMutableAttributedString::alloc(), &ns);
    unsafe {
        let len = attr.length();
        if len > 0 {
            attr.addAttribute_value_range(NSFontAttributeName, &font, NSRange::new(0, len));
            attr.addAttribute_value_range(
                NSForegroundColorAttributeName,
                &*ns_color(default_fg),
                NSRange::new(0, len),
            );
        }
        let mut loc = 0usize;
        for run in runs {
            let n = run.text.encode_utf16().count();
            if n == 0 {
                continue;
            }
            let color = ns_color(run.color);
            attr.addAttribute_value_range(
                NSForegroundColorAttributeName,
                &*color,
                NSRange::new(loc, n),
            );
            loc += n;
        }
    }
    attr
}

fn apply_highlighted(tv: &NSTextView, doc: &HighlightedPreview, bg: Rgb, fg: Rgb) {
    apply_editor_colors(tv, bg, fg);
    let prefs = paiku_host::terminal_prefs::load_prefs();
    let size = paiku_host::terminal_prefs::editor_type_scale(prefs.editor_font_size).body;
    let attr = build_attributed(&doc.runs, size, rgb8_from(fg));
    unsafe {
        // Monospace, no soft-wrap so gutter stays aligned while scrolling.
        let _: () = msg_send![tv, setRichText: true];
        let _: () = msg_send![tv, setUsesFontPanel: false];
        let _: () = msg_send![tv, setHorizontallyResizable: true];
        let _: () = msg_send![tv, setVerticallyResizable: true];
        let container: Option<&AnyObject> = msg_send![tv, textContainer];
        if let Some(container) = container {
            let _: () = msg_send![container, setWidthTracksTextView: false];
            let _: () = msg_send![container, setContainerSize: objc2_foundation::NSSize::new(10_000.0, f64::MAX)];
        }
        if let Some(storage) = tv.textStorage() {
            storage.setAttributedString(&attr);
        } else {
            tv.setString(&NSString::from_str(
                &doc.runs.iter().map(|r| r.text.as_str()).collect::<String>(),
            ));
        }
    }
}

/// `*.md` / `*.markdown` / `*.mdx` open in Markdown preview mode (Terminal, Shelves, Skills).
pub fn is_markdown_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown") || lower.ends_with(".mdx")
}

/// Markdown files → [`set_markdown_preview`]; other text → [`set_code_preview`].
pub fn set_text_file_preview(tv: &NSTextView, path: &str, content: &str) {
    if is_markdown_path(path) {
        set_markdown_preview(tv, path, content);
    } else {
        set_code_preview(tv, path, content);
    }
}

/// Render text file content with line gutter + syntax (FR1/FR2).
pub fn set_code_preview(tv: &NSTextView, path: &str, content: &str) {
    let palette = current_editor_palette();
    let doc = highlight_text(path, content, &palette);
    let bg = Rgb {
        r: palette.background.r as f64 / 255.0,
        g: palette.background.g as f64 / 255.0,
        b: palette.background.b as f64 / 255.0,
    };
    let fg = Rgb {
        r: palette.foreground.r as f64 / 255.0,
        g: palette.foreground.g as f64 / 255.0,
        b: palette.foreground.b as f64 / 255.0,
    };
    apply_highlighted(tv, &doc, bg, fg);
}

/// Binary / error message — no fake gutter.
pub fn set_plain_preview(tv: &NSTextView, message: &str) {
    let palette = current_editor_palette();
    let doc = plain_message(message, palette.foreground);
    let bg = Rgb {
        r: palette.background.r as f64 / 255.0,
        g: palette.background.g as f64 / 255.0,
        b: palette.background.b as f64 / 255.0,
    };
    let fg = Rgb {
        r: palette.foreground.r as f64 / 255.0,
        g: palette.foreground.g as f64 / 255.0,
        b: palette.foreground.b as f64 / 255.0,
    };
    apply_highlighted(tv, &doc, bg, fg);
}

/// Render Markdown as a GitHub-style document (headings, lists, tables, code, links).
pub fn set_markdown_preview(tv: &NSTextView, path: &str, content: &str) {
    let palette = current_editor_palette();
    let bg = Rgb {
        r: palette.background.r as f64 / 255.0,
        g: palette.background.g as f64 / 255.0,
        b: palette.background.b as f64 / 255.0,
    };
    let fg = Rgb {
        r: palette.foreground.r as f64 / 255.0,
        g: palette.foreground.g as f64 / 255.0,
        b: palette.foreground.b as f64 / 255.0,
    };
    apply_editor_colors(tv, bg, fg);
    super::markdown_paint::paint_markdown(tv, path, content);
}

/// Enable horizontal scroller on the preview scroll view (code lines).
pub fn enable_preview_hscroll(scroll: &objc2_app_kit::NSScrollView) {
    unsafe {
        scroll.setHasHorizontalScroller(true);
        scroll.setAutohidesScrollers(true);
    }
}

#[cfg(test)]
mod tests {
    use super::is_markdown_path;
    use paiku_host::markdown_preview::frontmatter_title;

    #[test]
    fn markdown_extensions_open_markdown_preview() {
        for p in ["SKILL.md", "shelves/notes/Plan.MD", "a.markdown", "docs/page.mdx"] {
            assert!(is_markdown_path(p), "{p}");
        }
        for p in ["main.rs", "notes.txt", "md", "readme.md.bak", "skill.json"] {
            assert!(!is_markdown_path(p), "{p}");
        }
    }

    #[test]
    fn skips_frontmatter_title_when_body_h1_matches() {
        let raw = "---\ntitle: \"p-helper\"\n---\n\n# p-helper\n\nBody.\n";
        assert_eq!(frontmatter_title(raw), None);
    }

    #[test]
    fn keeps_frontmatter_title_when_body_h1_differs() {
        let raw = "---\ntitle: \"My note\"\n---\n\n# Different\n\nBody.\n";
        assert_eq!(
            frontmatter_title(raw).as_deref(),
            Some("My note")
        );
    }
}
