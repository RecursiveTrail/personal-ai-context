//! Apply host highlight runs (gutter + syntax) to an AppKit `NSTextView`.

use crate::ui::theme::{is_dark_preset, EditorTokens, Rgb};
use crate::ui::widgets::apply_editor_colors;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, AnyThread};
use objc2_app_kit::{
    NSColor, NSFont, NSFontAttributeName, NSForegroundColorAttributeName, NSTextView,
};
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

fn ns_color(c: Rgb8) -> Retained<NSColor> {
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
    let size = prefs.theme.font_size.max(10) as f64;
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
        set_markdown_preview(tv, content);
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

/// If Markdown has YAML `title:` and the body already opens with the same `#` heading,
/// skip injecting the frontmatter title (skills often have both → duplicate name in preview).
pub(crate) fn frontmatter_title_for_preview(content: &str) -> Option<String> {
    let mut lines = content.lines().peekable();
    if !lines.peek().map(|l| l.trim() == "---").unwrap_or(false) {
        return None;
    }
    lines.next();
    let mut title: Option<String> = None;
    for l in lines.by_ref() {
        let trimmed = l.trim();
        if trimmed == "---" {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("title:") {
            let t = rest.trim().trim_matches('"').trim_matches('\'');
            if !t.is_empty() {
                title = Some(t.to_string());
            }
        }
    }
    let Some(t) = title else {
        return None;
    };
    for l in lines {
        let trimmed = l.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(h) = trimmed.strip_prefix("# ") {
            if h.trim().eq_ignore_ascii_case(t.trim()) {
                return None;
            }
        }
        break;
    }
    Some(t)
}

/// Render Markdown in clean read-only preview mode (FR3: wrapping prose, headings, code).
pub fn set_markdown_preview(tv: &NSTextView, content: &str) {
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

    let base_size = 13.5_f64;
    let body_font = NSFont::systemFontOfSize(base_size);
    let bold_font = NSFont::boldSystemFontOfSize(base_size);
    let h1_font = NSFont::boldSystemFontOfSize(18.0);
    let h2_font = NSFont::boldSystemFontOfSize(15.5);
    let h3_font = NSFont::boldSystemFontOfSize(14.0);
    let mono_font = NSFont::userFixedPitchFontOfSize(12.5)
        .unwrap_or_else(|| NSFont::systemFontOfSize(12.5));
    let small_font = NSFont::systemFontOfSize(11.5);

    struct MdSpan {
        text: String,
        color: Rgb8,
        font: Retained<NSFont>,
    }
    let mut spans: Vec<MdSpan> = Vec::new();
    let mut lines_iter = content.lines().peekable();
    let inject_title = frontmatter_title_for_preview(content);

    // Strip YAML frontmatter cleanly into a subtle metadata line if present.
    if lines_iter.peek().map(|l| l.trim() == "---").unwrap_or(false) {
        lines_iter.next();
        let mut meta_parts: Vec<String> = Vec::new();
        for l in lines_iter.by_ref() {
            let trimmed = l.trim();
            if trimmed == "---" {
                break;
            }
            if let Some(rest) = trimmed.strip_prefix("shelf:") {
                let s = rest.trim().trim_matches('"');
                if !s.is_empty() {
                    meta_parts.push(s.to_string());
                }
            }
        }
        if let Some(t) = inject_title {
            spans.push(MdSpan {
                text: format!("{t}\n"),
                color: palette.foreground,
                font: h1_font.clone(),
            });
        }
        if !meta_parts.is_empty() {
            spans.push(MdSpan {
                text: format!("{}\n\n", meta_parts.join(" · ")),
                color: palette.muted,
                font: small_font.clone(),
            });
        }
    }

    let mut in_code = false;
    for raw_line in lines_iter.take(paiku_host::preview_highlight::MAX_HIGHLIGHT_LINES) {
        let trimmed = raw_line.trim_start();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            if !in_code {
                spans.push(MdSpan {
                    text: "\n".into(),
                    color: palette.muted,
                    font: body_font.clone(),
                });
            }
            continue;
        }
        if in_code {
            spans.push(MdSpan {
                text: format!("  {raw_line}\n"),
                color: palette.string,
                font: mono_font.clone(),
            });
            continue;
        }
        if let Some(h) = trimmed.strip_prefix("### ") {
            spans.push(MdSpan {
                text: format!("{h}\n"),
                color: palette.typ,
                font: h3_font.clone(),
            });
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            spans.push(MdSpan {
                text: format!("\n{h}\n"),
                color: palette.typ,
                font: h2_font.clone(),
            });
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            spans.push(MdSpan {
                text: format!("{h}\n"),
                color: palette.foreground,
                font: h1_font.clone(),
            });
        } else if let Some(q) = trimmed.strip_prefix("> ") {
            spans.push(MdSpan {
                text: format!("  │ {q}\n"),
                color: palette.muted,
                font: body_font.clone(),
            });
        } else if let Some(b) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            spans.push(MdSpan {
                text: format!("  • {b}\n"),
                color: palette.foreground,
                font: body_font.clone(),
            });
        } else {
            // Highlight inline `code` and **bold** spans simply.
            let mut rest = raw_line;
            while !rest.is_empty() {
                if let Some(tick) = rest.find('`') {
                    if tick > 0 {
                        spans.push(MdSpan {
                            text: rest[..tick].to_string(),
                            color: palette.foreground,
                            font: body_font.clone(),
                        });
                    }
                    let after = &rest[tick + 1..];
                    if let Some(end) = after.find('`') {
                        spans.push(MdSpan {
                            text: after[..end].to_string(),
                            color: palette.string,
                            font: mono_font.clone(),
                        });
                        rest = &after[end + 1..];
                    } else {
                        spans.push(MdSpan {
                            text: rest[tick..].to_string(),
                            color: palette.foreground,
                            font: body_font.clone(),
                        });
                        rest = "";
                    }
                } else if let Some(bstart) = rest.find("**") {
                    if bstart > 0 {
                        spans.push(MdSpan {
                            text: rest[..bstart].to_string(),
                            color: palette.foreground,
                            font: body_font.clone(),
                        });
                    }
                    let after = &rest[bstart + 2..];
                    if let Some(bend) = after.find("**") {
                        spans.push(MdSpan {
                            text: after[..bend].to_string(),
                            color: palette.foreground,
                            font: bold_font.clone(),
                        });
                        rest = &after[bend + 2..];
                    } else {
                        spans.push(MdSpan {
                            text: rest[bstart..].to_string(),
                            color: palette.foreground,
                            font: body_font.clone(),
                        });
                        rest = "";
                    }
                } else {
                    spans.push(MdSpan {
                        text: rest.to_string(),
                        color: palette.foreground,
                        font: body_font.clone(),
                    });
                    rest = "";
                }
            }
            spans.push(MdSpan {
                text: "\n".into(),
                color: palette.foreground,
                font: body_font.clone(),
            });
        }
    }

    let full: String = spans.iter().map(|s| s.text.as_str()).collect();
    let ns = NSString::from_str(&full);
    let attr = NSMutableAttributedString::initWithString(NSMutableAttributedString::alloc(), &ns);
    unsafe {
        let len = attr.length();
        if len > 0 {
            attr.addAttribute_value_range(NSFontAttributeName, &body_font, NSRange::new(0, len));
            attr.addAttribute_value_range(
                NSForegroundColorAttributeName,
                &*ns_color(palette.foreground),
                NSRange::new(0, len),
            );
        }
        let mut loc = 0usize;
        for s in &spans {
            let n = s.text.encode_utf16().count();
            if n == 0 {
                continue;
            }
            let c = ns_color(s.color);
            attr.addAttribute_value_range(NSFontAttributeName, &s.font, NSRange::new(loc, n));
            attr.addAttribute_value_range(NSForegroundColorAttributeName, &*c, NSRange::new(loc, n));
            loc += n;
        }
        let _: () = msg_send![tv, setRichText: true];
        let _: () = msg_send![tv, setUsesFontPanel: false];
        let _: () = msg_send![tv, setHorizontallyResizable: false];
        let _: () = msg_send![tv, setVerticallyResizable: true];
        // A prior code preview may have grown the view wide (no-wrap); fit the viewport.
        let scroll: Option<Retained<objc2_app_kit::NSScrollView>> =
            msg_send![tv, enclosingScrollView];
        if let Some(scroll) = scroll {
            let viewport: objc2_foundation::NSSize = msg_send![&*scroll, contentSize];
            if viewport.width > 0.0 {
                let h = tv.frame().size.height;
                let _: () = msg_send![
                    tv,
                    setFrameSize: objc2_foundation::NSSize::new(viewport.width, h)
                ];
            }
        }
        let container: Option<&AnyObject> = msg_send![tv, textContainer];
        if let Some(container) = container {
            let _: () = msg_send![container, setWidthTracksTextView: true];
            let w = tv.frame().size.width.max(180.0);
            let _: () = msg_send![container, setContainerSize: objc2_foundation::NSSize::new(w, f64::MAX)];
        }
        if let Some(storage) = tv.textStorage() {
            storage.setAttributedString(&attr);
        } else {
            tv.setString(&ns);
        }
    }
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
    use super::{frontmatter_title_for_preview, is_markdown_path};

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
        assert_eq!(frontmatter_title_for_preview(raw), None);
    }

    #[test]
    fn keeps_frontmatter_title_when_body_h1_differs() {
        let raw = "---\ntitle: \"My note\"\n---\n\n# Different\n\nBody.\n";
        assert_eq!(
            frontmatter_title_for_preview(raw).as_deref(),
            Some("My note")
        );
    }
}
