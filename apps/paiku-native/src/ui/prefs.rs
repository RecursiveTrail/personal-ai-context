//! Preferences panel — workbench/editor/terminal themes + clipboard access + auto-resume.

use crate::ui::actions::wire_button;
use crate::ui::widgets::{label, paint_cream, rounded_button};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSButton, NSTextField, NSView, NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use paiku_host::terminal_prefs::{self, TerminalPrefs};

pub struct PrefsController {
    window: Retained<NSWindow>,
    clipboard_field: Retained<NSTextField>,
    workbench_field: Retained<NSTextField>,
    editor_field: Retained<NSTextField>,
    terminal_field: Retained<NSTextField>,
    auto_resume_field: Retained<NSTextField>,
    btn_save: Retained<NSButton>,
    btn_close: Retained<NSButton>,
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
            w
        };
        let content = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: frame];
            paint_cream(&v);
            window.setContentView(Some(&v));
            v
        };
        let heading = label(
            mtm,
            "Themes (paiku-soft | solarized-dark | monokai | …)",
            NSRect::new(NSPoint::new(20.0, 340.0), NSSize::new(460.0, 24.0)),
        );
        let wb_label = label(
            mtm,
            "Workbench theme",
            NSRect::new(NSPoint::new(20.0, 310.0), NSSize::new(200.0, 18.0)),
        );
        let workbench_field = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> = msg_send![f, initWithFrame: NSRect::new(
                NSPoint::new(20.0, 280.0),
                NSSize::new(480.0, 24.0),
            )];
            f
        };
        let ed_label = label(
            mtm,
            "Editor theme",
            NSRect::new(NSPoint::new(20.0, 250.0), NSSize::new(200.0, 18.0)),
        );
        let editor_field = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> = msg_send![f, initWithFrame: NSRect::new(
                NSPoint::new(20.0, 220.0),
                NSSize::new(480.0, 24.0),
            )];
            f
        };
        let term_label = label(
            mtm,
            "Terminal theme",
            NSRect::new(NSPoint::new(20.0, 190.0), NSSize::new(200.0, 18.0)),
        );
        let terminal_field = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> = msg_send![f, initWithFrame: NSRect::new(
                NSPoint::new(20.0, 160.0),
                NSSize::new(480.0, 24.0),
            )];
            f
        };
        let clip_label = label(
            mtm,
            "Clipboard access (ask|allow|deny)",
            NSRect::new(NSPoint::new(20.0, 130.0), NSSize::new(280.0, 18.0)),
        );
        let clipboard_field = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> = msg_send![f, initWithFrame: NSRect::new(
                NSPoint::new(20.0, 100.0),
                NSSize::new(480.0, 24.0),
            )];
            f
        };
        let resume_label = label(
            mtm,
            "Auto-resume agents (true|false)",
            NSRect::new(NSPoint::new(20.0, 70.0), NSSize::new(280.0, 18.0)),
        );
        let auto_resume_field = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> = msg_send![f, initWithFrame: NSRect::new(
                NSPoint::new(20.0, 40.0),
                NSSize::new(480.0, 24.0),
            )];
            f
        };
        let btn_save = rounded_button(
            mtm,
            "Save",
            NSRect::new(NSPoint::new(320.0, 8.0), NSSize::new(80.0, 28.0)),
        );
        let btn_close = rounded_button(
            mtm,
            "Close",
            NSRect::new(NSPoint::new(410.0, 8.0), NSSize::new(80.0, 28.0)),
        );
        unsafe {
            content.addSubview(&heading);
            content.addSubview(&wb_label);
            content.addSubview(&workbench_field);
            content.addSubview(&ed_label);
            content.addSubview(&editor_field);
            content.addSubview(&term_label);
            content.addSubview(&terminal_field);
            content.addSubview(&clip_label);
            content.addSubview(&clipboard_field);
            content.addSubview(&resume_label);
            content.addSubview(&auto_resume_field);
            content.addSubview(&btn_save);
            content.addSubview(&btn_close);
        }
        Self {
            window,
            clipboard_field,
            workbench_field,
            editor_field,
            terminal_field,
            auto_resume_field,
            btn_save,
            btn_close,
        }
    }

    pub fn wire_actions(&self, target: &AnyObject) {
        wire_button(&self.btn_save, target, sel!(prefsSave:));
        wire_button(&self.btn_close, target, sel!(prefsClose:));
    }

    pub fn show(&self, prefs: &TerminalPrefs, auto_resume: bool) {
        self.workbench_field
            .setStringValue(&NSString::from_str(&prefs.workbench_theme_id));
        self.editor_field
            .setStringValue(&NSString::from_str(&prefs.editor_theme_id));
        self.terminal_field
            .setStringValue(&NSString::from_str(&prefs.theme.preset));
        self.clipboard_field
            .setStringValue(&NSString::from_str(&prefs.clipboard_access));
        self.auto_resume_field.setStringValue(&NSString::from_str(
            if auto_resume { "true" } else { "false" },
        ));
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
        matches!(
            self.auto_resume_field
                .stringValue()
                .to_string()
                .to_lowercase()
                .as_str(),
            "true" | "1" | "yes" | "on"
        )
    }

    pub fn save_prefs(&self) -> Result<TerminalPrefs, String> {
        let mut prefs = terminal_prefs::load_prefs();
        prefs.workbench_theme_id = self.workbench_field.stringValue().to_string();
        prefs.editor_theme_id = self.editor_field.stringValue().to_string();
        let terminal = self.terminal_field.stringValue().to_string();
        if let Some(preset) = terminal_prefs::preset_theme(&terminal) {
            prefs.theme = preset;
        }
        prefs.clipboard_access = terminal_prefs::normalize_clipboard_access(
            &self.clipboard_field.stringValue().to_string(),
        );
        terminal_prefs::save_prefs(&prefs)?;
        Ok(prefs)
    }
}
