//! Shared top-of-surface action banner with copyable command + Add to Terminal.
//! Used by Skills (link issues) and Shelves (optional legacy top-level shelf migration).

use crate::ui::actions::wire_button;
use crate::ui::browse::PackBrowseController;
use crate::ui::theme::ThemePreset;
use crate::ui::tokens;
use crate::ui::widgets::{
    apply_editor_colors, apply_label_ink, configure_scroll_no_hscroll,
    configure_wrapping_text_view, label, paint_card, paint_pill_styled, pill_button,
    tint_chrome_button,
};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{msg_send, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSButton, NSFont, NSScrollView, NSTextField, NSTextView, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use paiku_host::clipboard;

pub struct ActionBanner {
    pub root: Retained<NSView>,
    summary: Retained<NSTextField>,
    details: Retained<NSTextField>,
    cmd_scroll: Retained<NSScrollView>,
    cmd_view: Retained<NSTextView>,
    btn_copy: Retained<NSButton>,
    btn_terminal: Retained<NSButton>,
    copy_status: Retained<NSTextField>,
    command: String,
    visible: bool,
}

impl ActionBanner {
    pub fn new(mtm: MainThreadMarker, frame_w: f64) -> Self {
        let root = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![
                v,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(frame_w, 124.0))
            ];
            v
        };
        let summary = label(
            mtm,
            "",
            NSRect::new(NSPoint::new(12.0, 96.0), NSSize::new(400.0, 18.0)),
        );
        unsafe {
            summary.setFont(Some(&NSFont::boldSystemFontOfSize(tokens::FONT_UI)));
        }
        let copy_status = label(
            mtm,
            "",
            NSRect::new(NSPoint::new(420.0, 96.0), NSSize::new(180.0, 18.0)),
        );
        unsafe {
            // NSTextAlignment::Right = 2
            let _: () = msg_send![&*copy_status, setAlignment: 2isize];
        }
        let details = label(
            mtm,
            "",
            NSRect::new(NSPoint::new(12.0, 62.0), NSSize::new(600.0, 32.0)),
        );
        unsafe {
            details.setFont(Some(&NSFont::systemFontOfSize(tokens::FONT_TREE)));
            let _: () = msg_send![&*details, setMaximumNumberOfLines: 2isize];
        }
        let cmd_scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> = msg_send![
                s,
                initWithFrame: NSRect::new(NSPoint::new(12.0, 10.0), NSSize::new(400.0, 46.0))
            ];
            configure_scroll_no_hscroll(&s);
            s
        };
        let cmd_view = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![t, initWithFrame: cmd_scroll.bounds()];
            t.setEditable(false);
            t.setSelectable(true);
            let mono = NSFont::userFixedPitchFontOfSize(tokens::FONT_TREE)
                .unwrap_or_else(|| NSFont::systemFontOfSize(tokens::FONT_TREE));
            t.setFont(Some(&mono));
            t
        };
        let btn_copy = pill_button(
            mtm,
            "Copy command",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(126.0, tokens::CHROME_BTN_H)),
        );
        let btn_terminal = pill_button(
            mtm,
            "Add to Terminal",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(132.0, tokens::CHROME_BTN_H)),
        );

        unsafe {
            cmd_scroll.setDocumentView(Some(&cmd_view));
            root.addSubview(&summary);
            root.addSubview(&copy_status);
            root.addSubview(&details);
            root.addSubview(&cmd_scroll);
            root.addSubview(&btn_copy);
            root.addSubview(&btn_terminal);
            root.setHidden(true);
        }

        Self {
            root,
            summary,
            details,
            cmd_scroll,
            cmd_view,
            btn_copy,
            btn_terminal,
            copy_status,
            command: String::new(),
            visible: false,
        }
    }

    pub fn view(&self) -> &NSView {
        &self.root
    }

    pub fn wire_actions(&self, target: &AnyObject, copy_sel: Sel, add_terminal_sel: Sel) {
        wire_button(&self.btn_copy, target, copy_sel);
        wire_button(&self.btn_terminal, target, add_terminal_sel);
    }

    pub fn set_content(&mut self, summary: &str, details: &str, command: &str) {
        self.visible = true;
        self.command = command.to_string();
        self.summary.setStringValue(&NSString::from_str(summary));
        self.details.setStringValue(&NSString::from_str(details));
        self.cmd_view.setString(&NSString::from_str(command));
        self.copy_status.setStringValue(&NSString::from_str(""));
    }

    pub fn clear(&mut self) {
        self.visible = false;
        self.command.clear();
        self.summary.setStringValue(&NSString::from_str(""));
        self.details.setStringValue(&NSString::from_str(""));
        self.cmd_view.setString(&NSString::from_str(""));
        self.copy_status.setStringValue(&NSString::from_str(""));
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn command_text(&self) -> String {
        self.command.clone()
    }

    pub fn copy_status_text(&self) -> String {
        self.copy_status.stringValue().to_string()
    }

    pub fn copy_command(&self) -> bool {
        if self.command.is_empty() {
            return false;
        }
        match clipboard::write_text(self.command.clone()) {
            Ok(()) => {
                self.copy_status
                    .setStringValue(&NSString::from_str("✓ Copied command"));
                true
            }
            Err(err) => {
                self.copy_status
                    .setStringValue(&NSString::from_str(&format!("Copy failed: {err}")));
                false
            }
        }
    }

    pub fn apply_theme(&self, workbench: &ThemePreset, editor: &ThemePreset) {
        paint_card(
            self.root.as_ref(),
            workbench.workbench.surface,
            workbench.workbench.outline_or_line(),
            8.0,
        );
        apply_label_ink(&self.summary, workbench.workbench.ink);
        apply_label_ink(&self.details, workbench.workbench.ink_muted);
        apply_label_ink(&self.copy_status, workbench.workbench.primary);
        paint_card(
            self.cmd_scroll.as_ref(),
            editor.editor.background,
            editor.editor.border,
            6.0,
        );
        apply_editor_colors(
            &self.cmd_view,
            editor.editor.background,
            editor.editor.foreground,
        );
        unsafe {
            self.summary
                .setFont(Some(&NSFont::boldSystemFontOfSize(tokens::font_ui())));
            self.details
                .setFont(Some(&NSFont::systemFontOfSize(tokens::font_tree())));
            let mono = NSFont::userFixedPitchFontOfSize(tokens::font_tree())
                .unwrap_or_else(|| NSFont::systemFontOfSize(tokens::font_tree()));
            self.cmd_view.setFont(Some(&mono));
            self.btn_copy
                .setFont(Some(&NSFont::boldSystemFontOfSize(tokens::font_ui())));
            self.btn_terminal
                .setFont(Some(&NSFont::systemFontOfSize(tokens::font_ui())));
        }
        tint_chrome_button(&self.btn_copy, workbench.workbench.surface);
        paint_pill_styled(
            self.btn_copy.as_ref(),
            workbench.workbench.ink,
            None,
            tokens::CHROME_BTN_H,
        );
        let secondary_fill = crate::ui::theme::Rgb {
            r: (workbench.workbench.surface.r * 0.91 + workbench.workbench.ink.r * 0.09)
                .clamp(0.0, 1.0),
            g: (workbench.workbench.surface.g * 0.91 + workbench.workbench.ink.g * 0.09)
                .clamp(0.0, 1.0),
            b: (workbench.workbench.surface.b * 0.91 + workbench.workbench.ink.b * 0.09)
                .clamp(0.0, 1.0),
        };
        tint_chrome_button(&self.btn_terminal, workbench.workbench.ink);
        paint_pill_styled(
            self.btn_terminal.as_ref(),
            secondary_fill,
            Some(workbench.workbench.outline_or_line()),
            tokens::CHROME_BTN_H,
        );
    }

    pub fn layout_above_browse(&self, w: f64, h: f64, browse: &mut PackBrowseController) {
        if !self.visible {
            unsafe {
                self.root.setHidden(true);
            }
            browse.set_frame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w, h)));
            return;
        }
        let pad = tokens::SPACE_3;
        let banner_h = 152.0_f64.min((h * 0.42).max(128.0));
        let browse_h = (h - banner_h - 4.0).max(100.0);
        browse.set_frame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(w, browse_h),
        ));

        let bw = (w - pad * 2.0).max(280.0);
        let bh = (banner_h - 8.0).max(96.0);
        unsafe {
            self.root.setFrame(NSRect::new(
                NSPoint::new(pad, browse_h + 4.0),
                NSSize::new(bw, bh),
            ));
            self.root.setHidden(false);

            let status_w = 180.0;
            self.summary.setFrame(NSRect::new(
                NSPoint::new(12.0, bh - 24.0),
                NSSize::new((bw - status_w - 30.0).max(120.0), 18.0),
            ));
            self.copy_status.setFrame(NSRect::new(
                NSPoint::new(bw - status_w - 12.0, bh - 24.0),
                NSSize::new(status_w, 18.0),
            ));
            self.details.setFrame(NSRect::new(
                NSPoint::new(12.0, bh - 60.0),
                NSSize::new((bw - 24.0).max(160.0), 34.0),
            ));

            let btns_w = 270.0;
            let cmd_w = (bw - btns_w - 32.0).max(120.0);
            let cmd_h = (bh - 70.0).max(32.0);
            self.cmd_scroll.setFrame(NSRect::new(
                NSPoint::new(12.0, 8.0),
                NSSize::new(cmd_w, cmd_h),
            ));
            configure_wrapping_text_view(&self.cmd_view, cmd_w, 6.0);
            let btn_y = 8.0 + ((cmd_h - tokens::CHROME_BTN_H) * 0.5).max(0.0);
            self.btn_copy.setFrame(NSRect::new(
                NSPoint::new(12.0 + cmd_w + 10.0, btn_y),
                NSSize::new(126.0, tokens::CHROME_BTN_H),
            ));
            self.btn_terminal.setFrame(NSRect::new(
                NSPoint::new(12.0 + cmd_w + 144.0, btn_y),
                NSSize::new(132.0, tokens::CHROME_BTN_H),
            ));
        }
    }
}
