//! Paint a parsed GitHub Flavored Markdown document into an `NSTextView`.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAttributedStringAttachmentConveniences, NSBackgroundColorAttributeName, NSColor, NSFont,
    NSFontAttributeName, NSFontManager, NSFontTraitMask, NSForegroundColorAttributeName, NSImage,
    NSLinkAttributeName, NSMutableParagraphStyle, NSParagraphStyleAttributeName,
    NSStrikethroughStyleAttributeName, NSTextAttachment, NSTextView,
    NSUnderlineStyleAttributeName,
};
use objc2_foundation::{
    NSAttributedString, NSMutableAttributedString, NSNumber, NSRange, NSString, NSURL,
};
use paiku_host::markdown_preview::{
    openable_http_url, parse_markdown, resolve_local_image, ImageSource, MdBlock, MdDoc, MdInline,
    BULLET, QUOTE_BAR, RULE_LINE, TASK_DONE, TASK_OPEN,
};
use paiku_host::preview_highlight::{PreviewPalette, Rgb8};
use paiku_host::terminal_prefs::EditorTypeScale;
use std::path::Path;

use super::preview_text::{current_editor_palette, ns_color};

pub fn paint_markdown(tv: &NSTextView, path: &str, content: &str) {
    let palette = current_editor_palette();
    let scale = paiku_host::terminal_prefs::editor_type_scale(
        paiku_host::terminal_prefs::load_prefs().editor_font_size,
    );
    let doc = parse_markdown(content);
    let max_w = unsafe { tv.frame().size.width }.max(180.0);
    let paint = MdPaint::new(tv.mtm(), path, &palette, &scale, max_w - 32.0);
    paint.paint_doc(&doc);
    apply_markdown_storage(tv, &paint.storage, max_w);
}

struct MdPaint {
    storage: Retained<NSMutableAttributedString>,
    mtm: MainThreadMarker,
    markdown_file: std::path::PathBuf,
    max_image_w: f64,
    body: Retained<NSFont>,
    h1: Retained<NSFont>,
    h2: Retained<NSFont>,
    h3: Retained<NSFont>,
    h4: Retained<NSFont>,
    h5: Retained<NSFont>,
    h6: Retained<NSFont>,
    mono: Retained<NSFont>,
    small: Retained<NSFont>,
    fg: Retained<NSColor>,
    muted: Retained<NSColor>,
    code_fg: Retained<NSColor>,
    link: Retained<NSColor>,
    code_bg: Retained<NSColor>,
}

struct Run<'a> {
    font: &'a NSFont,
    color: &'a NSColor,
    strike: bool,
    link: Option<&'a NSURL>,
    background: Option<&'a NSColor>,
    paragraph: &'a NSMutableParagraphStyle,
}

impl MdPaint {
    fn new(
        mtm: MainThreadMarker,
        path: &str,
        palette: &PreviewPalette,
        scale: &EditorTypeScale,
        max_image_w: f64,
    ) -> Self {
        let mono = NSFont::userFixedPitchFontOfSize(scale.code)
            .unwrap_or_else(|| NSFont::systemFontOfSize(scale.code));
        Self {
            storage: NSMutableAttributedString::initWithString(
                NSMutableAttributedString::alloc(),
                &NSString::from_str(""),
            ),
            mtm,
            markdown_file: Path::new(path).to_path_buf(),
            max_image_w,
            body: NSFont::systemFontOfSize(scale.body),
            h1: NSFont::boldSystemFontOfSize(scale.h1),
            h2: NSFont::boldSystemFontOfSize(scale.h2),
            h3: NSFont::boldSystemFontOfSize(scale.h3),
            h4: NSFont::boldSystemFontOfSize(scale.body),
            h5: NSFont::boldSystemFontOfSize((scale.body * 0.92).max(scale.small)),
            h6: NSFont::systemFontOfSize(scale.small),
            mono,
            small: NSFont::systemFontOfSize(scale.small),
            fg: ns_color(palette.foreground),
            muted: ns_color(palette.muted),
            code_fg: ns_color(palette.string),
            link: ns_color(if palette.is_dark {
                Rgb8::new(88, 166, 255)
            } else {
                Rgb8::new(9, 105, 218)
            }),
            code_bg: ns_color(code_tint(palette.background, palette.is_dark)),
        }
    }

    fn paint_doc(&self, doc: &MdDoc) {
        if let Some(shelf) = &doc.shelf {
            let para = paragraph(0.0, 8.0, 0.0);
            self.append(
                &format!("{shelf}\n"),
                Run {
                    font: &self.small,
                    color: &self.muted,
                    strike: false,
                    link: None,
                    background: None,
                    paragraph: &para,
                },
            );
        }
        for block in &doc.blocks {
            self.paint_block(block, 0.0, false);
        }
        if doc.truncated {
            let para = paragraph(8.0, 0.0, 0.0);
            self.append(
                "Preview truncated.\n",
                Run {
                    font: &self.small,
                    color: &self.muted,
                    strike: false,
                    link: None,
                    background: None,
                    paragraph: &para,
                },
            );
        }
    }

    fn paint_block(&self, block: &MdBlock, indent: f64, quoted: bool) {
        match block {
            MdBlock::Heading { level, inlines } => {
                let (font, color) = self.heading(*level, quoted);
                let para = paragraph(10.0, 4.0, indent);
                if quoted {
                    self.marker(QUOTE_BAR, &para);
                }
                self.inlines(inlines, font, color, false, None, &para);
                self.newline(font, color, &para);
            }
            MdBlock::Paragraph(inlines) => {
                let para = paragraph(0.0, 10.0, indent);
                let color = if quoted { &self.muted } else { &self.fg };
                if quoted {
                    self.marker(QUOTE_BAR, &para);
                }
                self.inlines(inlines, &self.body, color, false, None, &para);
                self.newline(&self.body, color, &para);
            }
            MdBlock::Code(text) => {
                let para = paragraph(6.0, 10.0, indent + 12.0);
                let shown = text.trim_end_matches(['\n', '\r']);
                let shown = if shown.is_empty() { " " } else { shown };
                if quoted {
                    self.marker(QUOTE_BAR, &para);
                }
                self.append(
                    shown,
                    Run {
                        font: &self.mono,
                        color: &self.code_fg,
                        strike: false,
                        link: None,
                        background: Some(&self.code_bg),
                        paragraph: &para,
                    },
                );
                self.append(
                    "\n",
                    Run {
                        font: &self.mono,
                        color: &self.code_fg,
                        strike: false,
                        link: None,
                        background: Some(&self.code_bg),
                        paragraph: &para,
                    },
                );
            }
            MdBlock::Quote(blocks) => {
                for block in blocks {
                    self.paint_block(block, indent + 8.0, true);
                }
            }
            MdBlock::List { ordered, items } => {
                for (index, item) in items.iter().enumerate() {
                    let marker = if let Some(checked) = item.checked {
                        if checked {
                            TASK_DONE.to_string()
                        } else {
                            TASK_OPEN.to_string()
                        }
                    } else if *ordered {
                        format!("{}. ", index + 1)
                    } else {
                        BULLET.to_string()
                    };
                    let item_indent = indent + 18.0;
                    let para = paragraph(0.0, 4.0, item_indent);
                    if quoted {
                        self.marker(QUOTE_BAR, &para);
                    }
                    self.marker(&marker, &para);
                    if let Some((first, rest)) = item.blocks.split_first() {
                        if let MdBlock::Paragraph(inlines) = first {
                            let color = if quoted { &self.muted } else { &self.fg };
                            self.inlines(inlines, &self.body, color, false, None, &para);
                            self.newline(&self.body, color, &para);
                        } else {
                            self.newline(&self.body, &self.fg, &para);
                            self.paint_block(first, item_indent, quoted);
                        }
                        for block in rest {
                            self.paint_block(block, item_indent, quoted);
                        }
                    } else {
                        self.newline(&self.body, &self.fg, &para);
                    }
                }
            }
            MdBlock::Table { header, rows } => self.paint_table(header, rows, indent),
            MdBlock::Rule => {
                let para = paragraph(6.0, 10.0, indent);
                self.append(
                    &format!("{RULE_LINE}\n"),
                    Run {
                        font: &self.body,
                        color: &self.muted,
                        strike: false,
                        link: None,
                        background: None,
                        paragraph: &para,
                    },
                );
            }
        }
    }

    fn paint_table(
        &self,
        header: &[Vec<MdInline>],
        rows: &[Vec<Vec<MdInline>>],
        indent: f64,
    ) {
        let cols = header
            .len()
            .max(rows.iter().map(|r| r.len()).max().unwrap_or(0));
        if cols == 0 {
            return;
        }
        let mut widths = vec![3usize; cols];
        let header_cells: Vec<String> = (0..cols)
            .map(|i| inline_plain(header.get(i).map(Vec::as_slice).unwrap_or(&[])))
            .collect();
        let row_cells: Vec<Vec<String>> = rows
            .iter()
            .map(|row| {
                (0..cols)
                    .map(|i| inline_plain(row.get(i).map(Vec::as_slice).unwrap_or(&[])))
                    .collect()
            })
            .collect();
        for (i, cell) in header_cells.iter().enumerate() {
            widths[i] = widths[i].max(cell.chars().count().clamp(3, 40));
        }
        for row in &row_cells {
            for (i, cell) in row.iter().enumerate() {
                widths[i] = widths[i].max(cell.chars().count().clamp(3, 40));
            }
        }
        let para = paragraph(2.0, 2.0, indent);
        let end = paragraph(2.0, 10.0, indent);
        self.append(
            &format!("{}\n", join_cells(&header_cells, &widths)),
            Run {
                font: &self.mono,
                color: &self.fg,
                strike: false,
                link: None,
                background: Some(&self.code_bg),
                paragraph: &para,
            },
        );
        let rule: Vec<String> = widths.iter().map(|w| "─".repeat(*w)).collect();
        self.append(
            &format!("{}\n", rule.join("  ")),
            Run {
                font: &self.mono,
                color: &self.muted,
                strike: false,
                link: None,
                background: None,
                paragraph: &para,
            },
        );
        for (i, row) in row_cells.iter().enumerate() {
            let style = if i + 1 == row_cells.len() { &end } else { &para };
            self.append(
                &format!("{}\n", join_cells(row, &widths)),
                Run {
                    font: &self.mono,
                    color: &self.fg,
                    strike: false,
                    link: None,
                    background: None,
                    paragraph: style,
                },
            );
        }
    }

    fn heading(&self, level: u8, quoted: bool) -> (&NSFont, &NSColor) {
        let color = if quoted || level >= 6 {
            &self.muted
        } else {
            &self.fg
        };
        let font = match level {
            1 => &self.h1,
            2 => &self.h2,
            3 => &self.h3,
            4 => &self.h4,
            5 => &self.h5,
            _ => &self.h6,
        };
        (font, color)
    }

    fn marker(&self, text: &str, para: &NSMutableParagraphStyle) {
        self.append(
            text,
            Run {
                font: &self.body,
                color: &self.muted,
                strike: false,
                link: None,
                background: None,
                paragraph: para,
            },
        );
    }

    fn newline(&self, font: &NSFont, color: &NSColor, para: &NSMutableParagraphStyle) {
        self.append(
            "\n",
            Run {
                font,
                color,
                strike: false,
                link: None,
                background: None,
                paragraph: para,
            },
        );
    }

    fn italic(&self, font: &NSFont) -> Retained<NSFont> {
        NSFontManager::sharedFontManager(self.mtm)
            .convertFont_toHaveTrait(font, NSFontTraitMask::ItalicFontMask)
    }

    fn inlines(
        &self,
        inlines: &[MdInline],
        font: &NSFont,
        color: &NSColor,
        strike: bool,
        link: Option<&NSURL>,
        para: &NSMutableParagraphStyle,
    ) {
        for inline in inlines {
            match inline {
                MdInline::Text(text) => self.append(
                    text,
                    Run {
                        font,
                        color,
                        strike,
                        link,
                        background: None,
                        paragraph: para,
                    },
                ),
                MdInline::Code(text) => self.append(
                    text,
                    Run {
                        font: &self.mono,
                        color: &self.code_fg,
                        strike,
                        link,
                        background: Some(&self.code_bg),
                        paragraph: para,
                    },
                ),
                MdInline::Emphasis(inner) => {
                    let italic = self.italic(font);
                    self.inlines(inner, &italic, color, strike, link, para);
                }
                MdInline::Strong(inner) => {
                    let bold = NSFont::boldSystemFontOfSize(font.pointSize());
                    self.inlines(inner, &bold, color, strike, link, para);
                }
                MdInline::Strike(inner) => {
                    self.inlines(inner, font, color, true, link, para)
                }
                MdInline::Link { url, children } => {
                    if let Some(http) = openable_http_url(url) {
                        if let Some(nsurl) = NSURL::URLWithString(&NSString::from_str(http)) {
                            self.inlines(
                                children,
                                font,
                                &self.link,
                                strike,
                                Some(&nsurl),
                                para,
                            );
                        } else {
                            self.inlines(children, font, color, strike, link, para);
                        }
                    } else {
                        self.inlines(children, font, color, strike, link, para);
                    }
                }
                MdInline::Image { alt, source } => self.image(alt, source, para),
            }
        }
    }

    fn image(&self, alt: &str, source: &ImageSource, para: &NSMutableParagraphStyle) {
        let fallback = if alt.is_empty() { "Image" } else { alt };
        let ImageSource::Local(path) = source else {
            self.append(
                fallback,
                Run {
                    font: &self.body,
                    color: &self.muted,
                    strike: false,
                    link: None,
                    background: None,
                    paragraph: para,
                },
            );
            return;
        };
        let Some(file) = resolve_local_image(&self.markdown_file, path) else {
            self.append(
                fallback,
                Run {
                    font: &self.body,
                    color: &self.muted,
                    strike: false,
                    link: None,
                    background: None,
                    paragraph: para,
                },
            );
            return;
        };
        let Some(image) = NSImage::initWithContentsOfFile(
            NSImage::alloc(),
            &NSString::from_str(&file.to_string_lossy()),
        ) else {
            self.append(
                fallback,
                Run {
                    font: &self.body,
                    color: &self.muted,
                    strike: false,
                    link: None,
                    background: None,
                    paragraph: para,
                },
            );
            return;
        };
        let size = image.size();
        if size.width > self.max_image_w && size.width > 0.0 {
            let scale = self.max_image_w / size.width;
            image.setSize(objc2_foundation::NSSize::new(
                size.width * scale,
                size.height * scale,
            ));
        }
        let attachment = NSTextAttachment::new();
        attachment.setImage(Some(&image));
        let piece = NSAttributedString::attributedStringWithAttachment(&attachment);
        let start = self.storage.length();
        self.storage.appendAttributedString(&piece);
        let end = self.storage.length();
        if end > start {
            unsafe {
                self.storage.addAttribute_value_range(
                    NSParagraphStyleAttributeName,
                    para,
                    NSRange::new(start, end - start),
                );
            }
        }
    }

    fn append(&self, text: &str, run: Run<'_>) {
        if text.is_empty() {
            return;
        }
        let piece = NSMutableAttributedString::initWithString(
            NSMutableAttributedString::alloc(),
            &NSString::from_str(text),
        );
        let len = piece.length();
        if len == 0 {
            return;
        }
        let range = NSRange::new(0, len);
        unsafe {
            piece.addAttribute_value_range(NSFontAttributeName, run.font, range);
            piece.addAttribute_value_range(NSForegroundColorAttributeName, run.color, range);
            piece.addAttribute_value_range(NSParagraphStyleAttributeName, run.paragraph, range);
            if run.strike {
                piece.addAttribute_value_range(
                    NSStrikethroughStyleAttributeName,
                    &NSNumber::numberWithInteger(1),
                    range,
                );
            }
            if let Some(url) = run.link {
                piece.addAttribute_value_range(NSLinkAttributeName, url, range);
                piece.addAttribute_value_range(
                    NSUnderlineStyleAttributeName,
                    &NSNumber::numberWithInteger(1),
                    range,
                );
            }
            if let Some(bg) = run.background {
                piece.addAttribute_value_range(NSBackgroundColorAttributeName, bg, range);
            }
        }
        self.storage.appendAttributedString(&piece);
    }
}

fn paragraph(before: f64, after: f64, indent: f64) -> Retained<NSMutableParagraphStyle> {
    let style = NSMutableParagraphStyle::new();
    style.setParagraphSpacingBefore(before);
    style.setParagraphSpacing(after);
    style.setHeadIndent(indent);
    style.setFirstLineHeadIndent(indent);
    style
}

fn inline_plain(inlines: &[MdInline]) -> String {
    let mut out = String::new();
    push_plain(&mut out, inlines);
    out.replace('\n', " ")
}

fn push_plain(out: &mut String, inlines: &[MdInline]) {
    for inline in inlines {
        match inline {
            MdInline::Text(text) | MdInline::Code(text) => out.push_str(text),
            MdInline::Emphasis(inner)
            | MdInline::Strong(inner)
            | MdInline::Strike(inner)
            | MdInline::Link { children: inner, .. } => push_plain(out, inner),
            MdInline::Image { alt, .. } => out.push_str(alt),
        }
    }
}

fn join_cells(cells: &[String], widths: &[usize]) -> String {
    cells
        .iter()
        .enumerate()
        .map(|(i, cell)| {
            let width = widths.get(i).copied().unwrap_or(3);
            let chars: Vec<char> = cell.chars().collect();
            if chars.len() >= width {
                chars.into_iter().take(width).collect()
            } else {
                format!("{cell}{}", " ".repeat(width - chars.len()))
            }
        })
        .collect::<Vec<_>>()
        .join("  ")
}

fn code_tint(bg: Rgb8, dark: bool) -> Rgb8 {
    let shift: i16 = if dark { 18 } else { -14 };
    let ch = |v: u8| (v as i16 + shift).clamp(0, 255) as u8;
    Rgb8::new(ch(bg.r), ch(bg.g), ch(bg.b))
}

fn apply_markdown_storage(tv: &NSTextView, attr: &NSMutableAttributedString, width: f64) {
    unsafe {
        let _: () = msg_send![tv, setRichText: true];
        let _: () = msg_send![tv, setUsesFontPanel: false];
        let _: () = msg_send![tv, setEditable: false];
        let _: () = msg_send![tv, setSelectable: true];
        let _: () = msg_send![tv, setHorizontallyResizable: false];
        let _: () = msg_send![tv, setVerticallyResizable: true];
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
            let w = tv.frame().size.width.max(width);
            let _: () =
                msg_send![container, setContainerSize: objc2_foundation::NSSize::new(w, f64::MAX)];
        }
        if let Some(storage) = tv.textStorage() {
            storage.setAttributedString(attr);
        } else {
            tv.setString(&attr.string());
        }
    }
}
