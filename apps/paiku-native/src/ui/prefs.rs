//! Preferences panel — workbench/editor/terminal themes + clipboard + auto-resume.
//! Theme / clipboard / auto-resume use `NSPopUpButton` selects (not free-text fields).

use crate::ui::actions::wire_button;
use crate::ui::tokens;
use crate::ui::widgets::{label, paint_cream, rounded_button};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSButton, NSPopUpButton, NSView, NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use paiku_host::terminal_prefs::{self, TerminalPrefs};

/// Display label → stored theme id (same catalog as desktop `THEME_PRESETS`).
const THEME_OPTIONS: &[(&str, &str)] = &[
    ("Paiku Soft", "paiku-soft"),
    ("Light+", "light-plus"),
    ("Quiet Light", "quiet-light"),
    ("Dark+", "dark-plus"),
    ("Solarized Dark", "solarized-dark"),
    ("Monokai", "monokai"),
];

const CLIPBOARD_OPTIONS: &[(&str, &str)] = &[
    ("Ask", "ask"),
    ("Allow", "allow"),
    ("Deny", "deny"),
];

const BOOL_OPTIONS: &[(&str, &str)] = &[("Yes", "true"), ("No", "false")];

pub struct PrefsController {
    window: Retained<NSWindow>,
    workbench_popup: Retained<NSPopUpButton>,
    editor_popup: Retained<NSPopUpButton>,
    terminal_popup: Retained<NSPopUpButton>,
    workbench_font_popup: Retained<NSPopUpButton>,
    editor_font_popup: Retained<NSPopUpButton>,
    terminal_font_popup: Retained<NSPopUpButton>,
    clipboard_popup: Retained<NSPopUpButton>,
    auto_resume_popup: Retained<NSPopUpButton>,
    btn_save: Retained<NSButton>,
    btn_close: Retained<NSButton>,
}

fn popup(
    mtm: MainThreadMarker,
    frame: NSRect,
    options: &[(&str, &str)],
) -> Retained<NSPopUpButton> {
    let btn = unsafe {
        let b = NSPopUpButton::alloc(mtm);
        let b: Retained<NSPopUpButton> = msg_send![b, initWithFrame: frame pullsDown: false];
        b
    };
    unsafe {
        btn.removeAllItems();
        for (label, _id) in options {
            btn.addItemWithTitle(&NSString::from_str(label));
        }
    }
    btn
}

fn select_by_id(popup: &NSPopUpButton, options: &[(&str, &str)], id: &str) {
    let normalized = if id == "default" { "paiku-soft" } else { id };
    let label = options
        .iter()
        .find(|(_, opt_id)| *opt_id == normalized)
        .map(|(l, _)| *l)
        .unwrap_or(options[0].0);
    unsafe {
        popup.selectItemWithTitle(&NSString::from_str(label));
    }
}

fn font_popup(
    mtm: MainThreadMarker,
    frame: NSRect,
    min: u32,
    max: u32,
) -> Retained<NSPopUpButton> {
    let btn = unsafe {
        let b = NSPopUpButton::alloc(mtm);
        let b: Retained<NSPopUpButton> = msg_send![b, initWithFrame: frame pullsDown: false];
        b
    };
    unsafe {
        btn.removeAllItems();
        for size in min..=max {
            btn.addItemWithTitle(&NSString::from_str(&size.to_string()));
        }
    }
    btn
}

fn select_font(popup: &NSPopUpButton, size: u32, min: u32, max: u32) {
    let n = size.clamp(min, max);
    unsafe {
        popup.selectItemWithTitle(&NSString::from_str(&n.to_string()));
    }
}

fn selected_font(popup: &NSPopUpButton, fallback: u32) -> u32 {
    unsafe { popup.titleOfSelectedItem() }
        .and_then(|s| s.to_string().parse().ok())
        .unwrap_or(fallback)
}

fn selected_id(popup: &NSPopUpButton, options: &[(&str, &str)]) -> String {
    let title = unsafe { popup.titleOfSelectedItem() }
        .map(|s| s.to_string())
        .unwrap_or_default();
    options
        .iter()
        .find(|(label, _)| *label == title)
        .map(|(_, id)| (*id).to_string())
        .unwrap_or_else(|| options[0].1.to_string())
}

impl PrefsController {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(520.0, 380.0));
        let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable;
        let window = unsafe {
            let w = NSWindow::alloc(mtm);
            let w: Retained<NSWindow> = msg_send![
                w,
                initWithContentRect: frame,
                styleMask: style,
                backing: 2usize,
                defer: false
            ];
            w.setTitle(&NSString::from_str("Preferences"));
            // Created at launch — stay hidden until show() (avoids early CG "Preferences" window).
            w.orderOut(None);
            w
        };
        let content = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: frame];
            paint_cream(&v);
            window.setContentView(Some(&v));
            v
        };

        let field_w = 300.0;
        let field_h = tokens::CHROME_BTN_H;
        let font_x = 336.0;
        let font_w = 164.0;
        let heading = label(
            mtm,
            "Choose a preset for each layer",
            NSRect::new(NSPoint::new(20.0, 340.0), NSSize::new(460.0, 24.0)),
        );
        let wb_label = label(
            mtm,
            "Workbench theme",
            NSRect::new(NSPoint::new(20.0, 310.0), NSSize::new(200.0, 18.0)),
        );
        let wb_size_label = label(
            mtm,
            "Font size",
            NSRect::new(NSPoint::new(font_x, 310.0), NSSize::new(font_w, 18.0)),
        );
        let workbench_popup = popup(
            mtm,
            NSRect::new(NSPoint::new(20.0, 278.0), NSSize::new(field_w, field_h)),
            THEME_OPTIONS,
        );
        let workbench_font_popup = font_popup(
            mtm,
            NSRect::new(NSPoint::new(font_x, 278.0), NSSize::new(font_w, field_h)),
            terminal_prefs::MIN_WORKBENCH_FONT_SIZE,
            terminal_prefs::MAX_WORKBENCH_FONT_SIZE,
        );
        let ed_label = label(
            mtm,
            "Editor theme",
            NSRect::new(NSPoint::new(20.0, 250.0), NSSize::new(200.0, 18.0)),
        );
        let ed_size_label = label(
            mtm,
            "Font size",
            NSRect::new(NSPoint::new(font_x, 250.0), NSSize::new(font_w, 18.0)),
        );
        let editor_popup = popup(
            mtm,
            NSRect::new(NSPoint::new(20.0, 218.0), NSSize::new(field_w, field_h)),
            THEME_OPTIONS,
        );
        let editor_font_popup = font_popup(
            mtm,
            NSRect::new(NSPoint::new(font_x, 218.0), NSSize::new(font_w, field_h)),
            terminal_prefs::MIN_EDITOR_FONT_SIZE,
            terminal_prefs::MAX_EDITOR_FONT_SIZE,
        );
        let term_label = label(
            mtm,
            "Terminal theme",
            NSRect::new(NSPoint::new(20.0, 190.0), NSSize::new(200.0, 18.0)),
        );
        let term_size_label = label(
            mtm,
            "Font size",
            NSRect::new(NSPoint::new(font_x, 190.0), NSSize::new(font_w, 18.0)),
        );
        let terminal_popup = popup(
            mtm,
            NSRect::new(NSPoint::new(20.0, 158.0), NSSize::new(field_w, field_h)),
            THEME_OPTIONS,
        );
        let terminal_font_popup = font_popup(
            mtm,
            NSRect::new(NSPoint::new(font_x, 158.0), NSSize::new(font_w, field_h)),
            terminal_prefs::MIN_FONT_SIZE,
            terminal_prefs::MAX_FONT_SIZE,
        );
        let clip_label = label(
            mtm,
            "Clipboard access",
            NSRect::new(NSPoint::new(20.0, 130.0), NSSize::new(280.0, 18.0)),
        );
        let clipboard_popup = popup(
            mtm,
            NSRect::new(NSPoint::new(20.0, 98.0), NSSize::new(480.0, field_h)),
            CLIPBOARD_OPTIONS,
        );
        let resume_label = label(
            mtm,
            "Auto-resume agents",
            NSRect::new(NSPoint::new(20.0, 70.0), NSSize::new(280.0, 18.0)),
        );
        let auto_resume_popup = popup(
            mtm,
            NSRect::new(NSPoint::new(20.0, 38.0), NSSize::new(480.0, field_h)),
            BOOL_OPTIONS,
        );
        let btn_save = rounded_button(
            mtm,
            "Save",
            NSRect::new(NSPoint::new(320.0, 6.0), NSSize::new(80.0, tokens::CHROME_BTN_H)),
        );
        let btn_close = rounded_button(
            mtm,
            "Close",
            NSRect::new(NSPoint::new(410.0, 6.0), NSSize::new(80.0, tokens::CHROME_BTN_H)),
        );
        unsafe {
            content.addSubview(&heading);
            content.addSubview(&wb_label);
            content.addSubview(&wb_size_label);
            content.addSubview(&workbench_popup);
            content.addSubview(&workbench_font_popup);
            content.addSubview(&ed_label);
            content.addSubview(&ed_size_label);
            content.addSubview(&editor_popup);
            content.addSubview(&editor_font_popup);
            content.addSubview(&term_label);
            content.addSubview(&term_size_label);
            content.addSubview(&terminal_popup);
            content.addSubview(&terminal_font_popup);
            content.addSubview(&clip_label);
            content.addSubview(&clipboard_popup);
            content.addSubview(&resume_label);
            content.addSubview(&auto_resume_popup);
            content.addSubview(&btn_save);
            content.addSubview(&btn_close);
        }
        Self {
            window,
            workbench_popup,
            editor_popup,
            terminal_popup,
            workbench_font_popup,
            editor_font_popup,
            terminal_font_popup,
            clipboard_popup,
            auto_resume_popup,
            btn_save,
            btn_close,
        }
    }

    pub fn wire_actions(&self, target: &AnyObject) {
        wire_button(&self.btn_save, target, sel!(prefsSave:));
        wire_button(&self.btn_close, target, sel!(prefsClose:));
    }

    pub fn show(&self, prefs: &TerminalPrefs, auto_resume: bool) {
        select_by_id(
            &self.workbench_popup,
            THEME_OPTIONS,
            &prefs.workbench_theme_id,
        );
        select_by_id(&self.editor_popup, THEME_OPTIONS, &prefs.editor_theme_id);
        select_by_id(&self.terminal_popup, THEME_OPTIONS, &prefs.theme.preset);
        select_font(
            &self.workbench_font_popup,
            prefs.workbench_font_size,
            terminal_prefs::MIN_WORKBENCH_FONT_SIZE,
            terminal_prefs::MAX_WORKBENCH_FONT_SIZE,
        );
        select_font(
            &self.editor_font_popup,
            prefs.editor_font_size,
            terminal_prefs::MIN_EDITOR_FONT_SIZE,
            terminal_prefs::MAX_EDITOR_FONT_SIZE,
        );
        select_font(
            &self.terminal_font_popup,
            prefs.theme.font_size,
            terminal_prefs::MIN_FONT_SIZE,
            terminal_prefs::MAX_FONT_SIZE,
        );
        select_by_id(
            &self.clipboard_popup,
            CLIPBOARD_OPTIONS,
            &prefs.clipboard_access,
        );
        select_by_id(
            &self.auto_resume_popup,
            BOOL_OPTIONS,
            if auto_resume { "true" } else { "false" },
        );
        unsafe {
            self.window.center();
            self.window.makeKeyAndOrderFront(None);
        }
    }

    pub fn hide(&self) {
        unsafe {
            self.window.orderOut(None);
        }
    }

    pub fn read_auto_resume(&self) -> bool {
        selected_id(&self.auto_resume_popup, BOOL_OPTIONS) == "true"
    }

    pub fn save_prefs(&self) -> Result<TerminalPrefs, String> {
        let mut prefs = terminal_prefs::load_prefs();
        prefs.workbench_theme_id = selected_id(&self.workbench_popup, THEME_OPTIONS);
        prefs.editor_theme_id = selected_id(&self.editor_popup, THEME_OPTIONS);
        prefs.workbench_font_size = terminal_prefs::clamp_workbench_font_size(selected_font(
            &self.workbench_font_popup,
            prefs.workbench_font_size,
        ));
        prefs.editor_font_size = terminal_prefs::clamp_editor_font_size(selected_font(
            &self.editor_font_popup,
            prefs.editor_font_size,
        ));
        prefs.theme.font_size = selected_font(&self.terminal_font_popup, prefs.theme.font_size)
            .clamp(terminal_prefs::MIN_FONT_SIZE, terminal_prefs::MAX_FONT_SIZE);
        let terminal = selected_id(&self.terminal_popup, THEME_OPTIONS);
        prefs.theme = terminal_prefs::apply_terminal_preset(&prefs.theme, &terminal);
        prefs.clipboard_access =
            terminal_prefs::normalize_clipboard_access(&selected_id(
                &self.clipboard_popup,
                CLIPBOARD_OPTIONS,
            ));
        terminal_prefs::save_prefs(&prefs)?;
        Ok(prefs)
    }
}
