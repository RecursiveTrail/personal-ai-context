//! First-launch Choose Pack Folder sheet (non-blocking `beginSheet_completionHandler`).

use crate::ui::actions::wire_button;
use crate::ui::theme::{get_preset, ThemePreset};
use crate::ui::tokens;
use crate::ui::widgets::{
    apply_label_ink, label, paint_pill_styled, paint_rgb, pill_button, tint_chrome_button,
};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSButton, NSFont, NSModalResponse, NSTextField, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

pub const PACK_RESP_CHOOSE_EXISTING: NSModalResponse = 1000;
pub const PACK_RESP_USE_SUGGESTED: NSModalResponse = 1001;
pub const PACK_RESP_CANCEL: NSModalResponse = 0;

pub struct PackChooserController {
    window: Retained<NSWindow>,
    content: Retained<NSView>,
    title: Retained<NSTextField>,
    body: Retained<NSTextField>,
    btn_choose: Retained<NSButton>,
    btn_suggested: Retained<NSButton>,
    btn_cancel: Retained<NSButton>,
}

impl PackChooserController {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(500.0, 206.0));
        let style = NSWindowStyleMask::Titled;
        let window = unsafe {
            let w = NSWindow::alloc(mtm);
            let w: Retained<NSWindow> = msg_send![
                w,
                initWithContentRect: frame,
                styleMask: style,
                backing: 2usize,
                defer: false
            ];
            w.setTitle(&NSString::from_str("Choose Pack Folder…"));
            w.orderOut(None);
            w
        };
        let content = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: frame];
            window.setContentView(Some(&v));
            v
        };

        let title = label(
            mtm,
            "Choose Pack Folder…",
            NSRect::new(NSPoint::new(24.0, 158.0), NSSize::new(452.0, 24.0)),
        );
        unsafe {
            title.setFont(Some(&NSFont::boldSystemFontOfSize(16.0)));
        }

        let body = label(
            mtm,
            "Paiku stores your notes under shelves/ and agent skills under skills/ inside one pack folder.\n\nChoose an existing folder (or create one in the picker), or explicitly select ~/Paiku.",
            NSRect::new(NSPoint::new(24.0, 66.0), NSSize::new(452.0, 82.0)),
        );
        unsafe {
            body.setFont(Some(&NSFont::systemFontOfSize(tokens::FONT_UI)));
            let _: () = msg_send![&*body, setMaximumNumberOfLines: 5isize];
        }

        let btn_cancel = pill_button(
            mtm,
            "Cancel",
            NSRect::new(NSPoint::new(24.0, 20.0), NSSize::new(92.0, tokens::CHROME_BTN_H)),
        );
        let btn_suggested = pill_button(
            mtm,
            "Use ~/Paiku",
            NSRect::new(NSPoint::new(212.0, 20.0), NSSize::new(116.0, tokens::CHROME_BTN_H)),
        );
        let btn_choose = pill_button(
            mtm,
            "Choose Existing…",
            NSRect::new(NSPoint::new(338.0, 20.0), NSSize::new(138.0, tokens::CHROME_BTN_H)),
        );
        unsafe {
            btn_cancel.setKeyEquivalent(&NSString::from_str("\u{1b}"));
            btn_choose.setKeyEquivalent(&NSString::from_str("\r"));
            content.addSubview(&title);
            content.addSubview(&body);
            content.addSubview(&btn_cancel);
            content.addSubview(&btn_suggested);
            content.addSubview(&btn_choose);
        }

        let mut me = Self {
            window,
            content,
            title,
            body,
            btn_choose,
            btn_suggested,
            btn_cancel,
        };
        let soft = get_preset("paiku-soft");
        me.apply_theme(soft);
        me
    }

    pub fn wire_actions(&self, target: &AnyObject) {
        wire_button(&self.btn_choose, target, sel!(packChooserChooseExisting:));
        wire_button(&self.btn_suggested, target, sel!(packChooserUseSuggested:));
        wire_button(&self.btn_cancel, target, sel!(packChooserCancel:));
    }

    pub fn apply_theme(&mut self, workbench: &ThemePreset) {
        paint_rgb(&self.content, workbench.workbench.canvas);
        apply_label_ink(&self.title, workbench.workbench.ink);
        apply_label_ink(&self.body, workbench.workbench.ink_muted);
        unsafe {
            self.btn_choose
                .setFont(Some(&NSFont::boldSystemFontOfSize(tokens::FONT_UI)));
            self.btn_suggested
                .setFont(Some(&NSFont::systemFontOfSize(tokens::FONT_UI)));
            self.btn_cancel
                .setFont(Some(&NSFont::systemFontOfSize(tokens::FONT_UI)));
        }
        tint_chrome_button(&self.btn_choose, workbench.workbench.surface);
        paint_pill_styled(
            self.btn_choose.as_ref(),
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
        for btn in [&self.btn_suggested, &self.btn_cancel] {
            tint_chrome_button(btn, workbench.workbench.ink);
            paint_pill_styled(
                btn.as_ref(),
                secondary_fill,
                Some(workbench.workbench.outline_or_line()),
                tokens::CHROME_BTN_H,
            );
        }
    }

    pub fn show(
        &self,
        parent: &NSWindow,
        handler: &RcBlock<dyn Fn(NSModalResponse)>,
    ) {
        parent.beginSheet_completionHandler(&self.window, Some(handler));
    }

    pub fn end_with(&self, parent: &NSWindow, response: NSModalResponse) {
        parent.endSheet_returnCode(&self.window, response);
        unsafe {
            self.window.orderOut(None);
        }
    }

    pub fn is_visible(&self) -> bool {
        self.window.isVisible()
    }
}
