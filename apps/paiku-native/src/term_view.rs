//! Homemade TermView painter for PTY fallback when GhosttyKit is off or fails.

use crate::pty_term::PtyHub;
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::Retained;
use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSColor, NSEvent, NSEventModifierFlags, NSEventType, NSFont, NSResponder, NSStringDrawing,
    NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use parking_lot::Mutex;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const SCROLLBACK: usize = 5_000;
const PAD: f64 = 6.0;
const LINE_HEIGHT: f64 = 1.15;

struct TermIvars {
    hub: Arc<PtyHub>,
    grids: RefCell<HashMap<String, vt100::Parser>>,
    active: RefCell<Option<String>>,
    cols: Cell<u16>,
    rows: Cell<u16>,
    cell_w: Cell<f64>,
    cell_h: Cell<f64>,
    ascender: Cell<f64>,
    fg: Cell<[u8; 3]>,
    bg: Cell<[u8; 3]>,
    cursor: Cell<[u8; 3]>,
    poll_armed: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "PaikuTermView"]
    #[ivars = TermIvars]
    struct TermView;

    impl TermView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(isOpaque))]
        fn is_opaque(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: &NSEvent) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.paint();
            }))
            .is_err()
            {
                eprintln!("paiku term_view drawRect panic (suppressed)");
            }
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.on_key(event);
            }))
            .is_err()
            {
                eprintln!("paiku term_view keyDown panic (suppressed)");
            }
        }

        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> objc2::runtime::Bool {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let Some(window) = self.ns().window() else {
                    return false;
                };
                if !window.isKeyWindow() {
                    return false;
                }
                let Some(fr) = window.firstResponder() else {
                    return false;
                };
                let is_fr = std::ptr::eq(
                    Retained::as_ptr(&fr) as *const std::ffi::c_void,
                    self as *const Self as *const std::ffi::c_void,
                );
                if !is_fr {
                    return false;
                }
                let flags = event.modifierFlags();
                if flags.contains(NSEventModifierFlags::Control) {
                    self.on_key(event);
                    return true;
                }
                if flags.contains(NSEventModifierFlags::Command)
                    && !flags.contains(NSEventModifierFlags::Shift)
                {
                    let ch = event
                        .charactersIgnoringModifiers()
                        .map(|s| s.to_string().to_lowercase())
                        .unwrap_or_default();
                    if ch == "v" {
                        self.paste();
                        return true;
                    }
                }
                false
            }));
            res.unwrap_or(false).into()
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if self.ns().isHidden() {
                    eprintln!("paiku termview step=mouseDown reason=view_hidden");
                    return;
                }
                if self.ns().window().is_none() {
                    eprintln!("paiku termview step=mouseDown reason=no_window");
                    return;
                }
                self.claim_focus();
            }))
            .is_err()
            {
                eprintln!("paiku termview step=mouseDown reason=panic_suppressed");
            }
        }
    }
);

impl TermView {
    fn create(mtm: MainThreadMarker, hub: Arc<PtyHub>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TermIvars {
            hub,
            grids: RefCell::new(HashMap::new()),
            active: RefCell::new(None),
            cols: Cell::new(80),
            rows: Cell::new(24),
            cell_w: Cell::new(8.0),
            cell_h: Cell::new(16.0),
            ascender: Cell::new(12.0),
            fg: Cell::new([0xD0, 0xD4, 0xDC]),
            bg: Cell::new([0x1E, 0x24, 0x2E]),
            cursor: Cell::new([0xA8, 0xC0, 0x80]),
            poll_armed: Cell::new(false),
        });
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    fn ns(&self) -> &NSView {
        unsafe { &*(self as *const Self as *const NSView) }
    }

    fn claim_focus(&self) {
        if self.ns().isHidden() {
            eprintln!("paiku term_view claim_focus skipped reason=view_hidden");
            return;
        }
        let Some(window) = self.ns().window() else {
            eprintln!("paiku term_view claim_focus skipped reason=no_window");
            return;
        };
        if let Some(fr) = window.firstResponder() {
            let is_fr = std::ptr::eq(
                Retained::as_ptr(&fr) as *const std::ffi::c_void,
                self as *const Self as *const std::ffi::c_void,
            );
            if is_fr {
                return;
            }
        }
        let responder = unsafe { &*(self as *const Self as *const NSResponder) };
        let ok = window.makeFirstResponder(Some(responder));
        eprintln!("termview claim_focus: makeFirstResponder ok={ok}");
        if ok {
            let dir = std::path::PathBuf::from("/tmp/paiku-dev-evidence/fr1-terminal-input");
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(
                dir.join("termview-focus.txt"),
                format!("makeFirstResponder ok=true ts={}\n", chrono::Utc::now().to_rfc3339()),
            );
        }
    }

    fn sync_font(&self) {
        let font = font_named("Menlo", 13.0);
        let sample = NSString::from_str("M");
        let attrs = text_attrs(&font, &color_rgb([255, 255, 255]));
        let measured = unsafe { sample.sizeWithAttributes(Some(&attrs)) };
        let ascender = font.ascender().max(1.0);
        let descender = font.descender();
        let leading = font.leading();
        let natural_h = (ascender - descender + leading)
            .max(measured.height)
            .max(1.0);
        let max_w = (13.0_f64 * 0.85).max(1.0);
        self.ivars()
            .cell_w
            .set(measured.width.max(1.0).min(max_w));
        self.ivars()
            .cell_h
            .set((natural_h * LINE_HEIGHT).ceil().max(1.0));
        self.ivars().ascender.set(ascender);
    }

    fn resize_grid(&self) {
        self.sync_font();
        let size = self.ns().bounds().size;
        let inner_w = (size.width - PAD * 2.0).max(1.0);
        let inner_h = (size.height - PAD * 2.0).max(1.0);
        let cols = ((inner_w / self.ivars().cell_w.get()).floor() as u16).clamp(2, 500);
        let rows = ((inner_h / self.ivars().cell_h.get()).floor() as u16).clamp(2, 200);
        if cols == self.ivars().cols.get() && rows == self.ivars().rows.get() {
            return;
        }
        self.ivars().cols.set(cols);
        self.ivars().rows.set(rows);
        for parser in self.ivars().grids.borrow_mut().values_mut() {
            parser.set_size(rows, cols);
        }
        if let Some(id) = self.ivars().active.borrow().clone() {
            let _ = self.ivars().hub.resize(&id, cols, rows);
        }
    }

    fn ingest(&self, id: &str, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let rows = self.ivars().rows.get();
        let cols = self.ivars().cols.get();
        let mut grids = self.ivars().grids.borrow_mut();
        let parser = grids
            .entry(id.to_string())
            .or_insert_with(|| vt100::Parser::new(rows, cols, SCROLLBACK));
        parser.process(bytes);
        drop(grids);
        self.ns().setNeedsDisplay(true);
    }

    fn poll_output(&self) {
        let Some(id) = self.ivars().active.borrow().clone() else {
            return;
        };
        let bytes = self.ivars().hub.take_output(&id);
        if !bytes.is_empty() {
            self.ingest(&id, &bytes);
        }
    }

    fn arm_poll(&self) {
        if self.ivars().poll_armed.get() {
            return;
        }
        self.ivars().poll_armed.set(true);
        let ptr = self as *const Self as usize;
        schedule_poll(ptr);
    }

    fn paint(&self) {
        let bg = self.ivars().bg.get();
        color_rgb(bg).setFill();
        objc2_app_kit::NSRectFill(self.ns().bounds());
        let Ok(active_guard) = self.ivars().active.try_borrow() else {
            return;
        };
        let Some(id) = active_guard.clone() else {
            return;
        };
        drop(active_guard);
        let Ok(grids) = self.ivars().grids.try_borrow() else {
            return;
        };
        let Some(parser) = grids.get(&id) else {
            return;
        };
        let screen = parser.screen();
        let (rows, cols) = screen.size();
        let font = font_named("Menlo", 13.0);
        let bold = font_named("Menlo-Bold", 13.0);
        let cell_w = self.ivars().cell_w.get();
        let cell_h = self.ivars().cell_h.get();
        let text_y_nudge =
            ((cell_h - self.ivars().ascender.get()).max(0.0) * 0.35).min(cell_h * 0.2);
        let fg_default = self.ivars().fg.get();
        for row in 0..rows {
            for col in 0..cols {
                let Some(cell) = screen.cell(row, col) else {
                    continue;
                };
                if cell.is_wide_continuation() {
                    continue;
                }
                let mut fg = match cell.fgcolor() {
                    vt100::Color::Default => fg_default,
                    vt100::Color::Idx(i) => ansi_color(i, cell.bold()),
                    vt100::Color::Rgb(r, g, b) => [r, g, b],
                };
                let mut cell_bg = match cell.bgcolor() {
                    vt100::Color::Default => bg,
                    vt100::Color::Idx(i) => ansi_color(i, false),
                    vt100::Color::Rgb(r, g, b) => [r, g, b],
                };
                if cell.inverse() {
                    std::mem::swap(&mut fg, &mut cell_bg);
                }
                let x = PAD + col as f64 * cell_w;
                let y = PAD + row as f64 * cell_h;
                let width = if cell.is_wide() { 2.0 } else { 1.0 };
                if cell_bg != bg {
                    color_rgb(cell_bg).setFill();
                    objc2_app_kit::NSRectFill(NSRect::new(
                        NSPoint::new(x, y),
                        NSSize::new(width * cell_w, cell_h),
                    ));
                }
                if cell.has_contents() {
                    let text = NSString::from_str(&cell.contents());
                    let face = if cell.bold() { &bold } else { &font };
                    let attrs = text_attrs(face, &color_rgb(fg));
                    unsafe {
                        text.drawAtPoint_withAttributes(
                            NSPoint::new(x, y + text_y_nudge),
                            Some(&attrs),
                        );
                    }
                }
            }
        }
        if screen.scrollback() == 0 && !screen.hide_cursor() {
            let (row, col) = screen.cursor_position();
            let x = PAD + col as f64 * cell_w;
            let y = PAD + row as f64 * cell_h;
            color_rgb(self.ivars().cursor.get()).setFill();
            objc2_app_kit::NSRectFill(NSRect::new(
                NSPoint::new(x, y),
                NSSize::new(cell_w, cell_h),
            ));
        }
    }

    fn on_key(&self, event: &NSEvent) {
        self.claim_focus();
        let flags = event.modifierFlags();
        if flags.contains(NSEventModifierFlags::Command)
            && !flags.contains(NSEventModifierFlags::Control)
        {
            let ch = event
                .charactersIgnoringModifiers()
                .map(|s| s.to_string().to_lowercase())
                .unwrap_or_default();
            if ch == "v" {
                self.paste();
                return;
            }
            return;
        }
        let Some(id) = self.ivars().active.borrow().clone() else {
            return;
        };
        let key_code = event.keyCode();
        let text = event
            .characters()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let bytes = encode_key(
            key_code,
            &text,
            flags.contains(NSEventModifierFlags::Control),
            flags.contains(NSEventModifierFlags::Shift),
            flags.contains(NSEventModifierFlags::Option),
        );
        if !bytes.is_empty() {
            let _ = self.ivars().hub.write(&id, &bytes);
        }
    }

    fn paste(&self) {
        let mode = paiku_host::terminal_prefs::load_prefs().clipboard_access;
        if mode == "deny" {
            return;
        }
        let Ok(text) = paiku_host::clipboard::read_text() else {
            return;
        };
        if text.is_empty() {
            return;
        }
        let Some(id) = self.ivars().active.borrow().clone() else {
            return;
        };
        let payload = text.replace("\r\n", "\r").replace('\n', "\r");
        let _ = self.ivars().hub.inject_text(&id, &payload);
    }
}

pub struct TermViewHost {
    view: Mutex<Option<Retained<TermView>>>,
    mtm: MainThreadMarker,
    hub: Arc<PtyHub>,
}

impl TermViewHost {
    pub fn new(mtm: MainThreadMarker, hub: Arc<PtyHub>) -> Self {
        Self {
            view: Mutex::new(None),
            mtm,
            hub,
        }
    }

    pub fn show_in_parent(&self, parent: &NSView, session_id: &str) {
        let bounds = parent.bounds();
        let mut slot = self.view.lock();
        if slot.is_none() {
            let view = TermView::create(self.mtm, self.hub.clone());
            unsafe {
                parent.addSubview(view.ns());
            }
            *slot = Some(view);
        }
        let Some(view) = slot.as_ref() else {
            return;
        };
        *view.ivars().active.borrow_mut() = Some(session_id.to_string());
        unsafe {
            view.ns().setHidden(false);
            view.ns().setFrame(bounds);
        }
        view.resize_grid();
        view.claim_focus();
        view.arm_poll();
        view.ns().setNeedsDisplay(true);
    }

    pub fn layout(&self, parent: &NSView) {
        let bounds = parent.bounds();
        let slot = self.view.lock();
        let Some(view) = slot.as_ref() else {
            return;
        };
        if view.ns().isHidden() {
            return;
        }
        unsafe {
            view.ns().setFrame(bounds);
        }
        view.resize_grid();
        view.ns().setNeedsDisplay(true);
    }

    pub fn hide(&self) {
        let slot = self.view.lock();
        if let Some(view) = slot.as_ref() {
            unsafe {
                view.ns().setHidden(true);
            }
        }
    }

    pub fn apply_theme(&self, background: &str, foreground: &str, cursor: &str) {
        let slot = self.view.lock();
        let Some(view) = slot.as_ref() else {
            return;
        };
        if let Some(bg) = parse_hex(background) {
            view.ivars().bg.set(bg);
        }
        if let Some(fg) = parse_hex(foreground) {
            view.ivars().fg.set(fg);
        }
        if let Some(c) = parse_hex(cursor) {
            view.ivars().cursor.set(c);
        }
        view.ns().setNeedsDisplay(true);
    }

    pub fn is_visible(&self) -> bool {
        let slot = self.view.lock();
        slot.as_ref()
            .map(|v| !v.ns().isHidden())
            .unwrap_or(false)
    }

    pub fn focus_active(&self) {
        let slot = self.view.lock();
        if let Some(view) = slot.as_ref() {
            if !view.ns().isHidden() {
                view.claim_focus();
            }
        }
    }

    pub fn view_ptr(&self) -> Option<*const std::ffi::c_void> {
        let slot = self.view.lock();
        let view = slot.as_ref()?;
        if view.ns().isHidden() {
            return None;
        }
        Some(Retained::as_ptr(view) as *const std::ffi::c_void)
    }

    pub fn remove(&self, session_id: &str) {
        let slot = self.view.lock();
        if let Some(view) = slot.as_ref() {
            if let Ok(mut grids) = view.ivars().grids.try_borrow_mut() {
                grids.remove(session_id);
            }
            if let Ok(mut active) = view.ivars().active.try_borrow_mut() {
                if active.as_deref() == Some(session_id) {
                    *active = None;
                }
            }
        }
    }

    pub fn forward_key_down(&self, event: &NSEvent) -> bool {
        self.forward_key_event(event)
    }

    /// Consume KeyDown (type) / KeyUp|FlagsChanged (no-op) so the app monitor
    /// owns one path and preview/outline never steal releases.
    pub fn forward_key_event(&self, event: &NSEvent) -> bool {
        let slot = self.view.lock();
        let Some(view) = slot.as_ref() else {
            return false;
        };
        if view.ns().isHidden() {
            return false;
        }
        match event.r#type() {
            NSEventType::KeyDown => {
                view.claim_focus();
                view.on_key(event);
            }
            NSEventType::KeyUp | NSEventType::FlagsChanged => {}
            _ => return false,
        }
        true
    }
}

static POLL_SCHEDULED: AtomicBool = AtomicBool::new(false);

fn schedule_poll(view_ptr: usize) {
    if POLL_SCHEDULED.swap(true, Ordering::AcqRel) {
        return;
    }
    let Ok(when) = DispatchTime::try_from(Duration::from_millis(33)) else {
        POLL_SCHEDULED.store(false, Ordering::Release);
        return;
    };
    let _ = DispatchQueue::main().after(when, move || {
        POLL_SCHEDULED.store(false, Ordering::Release);
        if view_ptr == 0 {
            return;
        }
        let view = unsafe { &*(view_ptr as *const TermView) };
        if view.ns().isHidden() {
            return;
        }
        view.poll_output();
        schedule_poll(view_ptr);
    });
}

fn encode_key(key_code: u16, text: &str, control: bool, shift: bool, option: bool) -> Vec<u8> {
    match key_code {
        36 | 76 => return b"\r".to_vec(),
        48 => return b"\t".to_vec(),
        51 => return vec![0x7f],
        53 => return vec![0x1b],
        117 => return b"\x1b[3~".to_vec(),
        126 => return arrow(b'A', shift, option, control),
        125 => return arrow(b'B', shift, option, control),
        124 => return arrow(b'C', shift, option, control),
        123 => return arrow(b'D', shift, option, control),
        _ => {}
    }
    if control {
        if let Some(ch) = text.chars().next() {
            if ch.is_ascii_alphabetic() {
                return vec![(ch.to_ascii_lowercase() as u8) & 0x1f];
            }
        }
        return Vec::new();
    }
    if text.is_empty() {
        return Vec::new();
    }
    text.as_bytes().to_vec()
}

fn arrow(final_byte: u8, shift: bool, option: bool, control: bool) -> Vec<u8> {
    let mut modifier = 1;
    if shift {
        modifier += 1;
    }
    if option {
        modifier += 2;
    }
    if control {
        modifier += 4;
    }
    let letter = final_byte as char;
    if modifier == 1 {
        format!("\u{1b}[{letter}").into_bytes()
    } else {
        format!("\u{1b}[1;{modifier}{letter}").into_bytes()
    }
}

fn ansi_color(index: u8, bold: bool) -> [u8; 3] {
    const ANSI: [[u8; 3]; 16] = [
        [0, 0, 0],
        [205, 49, 49],
        [13, 188, 121],
        [229, 229, 16],
        [36, 114, 200],
        [188, 63, 188],
        [17, 168, 205],
        [229, 229, 229],
        [102, 102, 102],
        [241, 76, 76],
        [35, 209, 139],
        [245, 245, 67],
        [59, 142, 234],
        [214, 112, 214],
        [41, 184, 219],
        [255, 255, 255],
    ];
    let idx = if bold && index < 8 { index + 8 } else { index };
    if (idx as usize) < ANSI.len() {
        ANSI[idx as usize]
    } else {
        [200, 200, 200]
    }
}

fn parse_hex(input: &str) -> Option<[u8; 3]> {
    let s = input.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    Some([
        u8::from_str_radix(&s[0..2], 16).ok()?,
        u8::from_str_radix(&s[2..4], 16).ok()?,
        u8::from_str_radix(&s[4..6], 16).ok()?,
    ])
}

fn font_named(name: &str, size: f64) -> Retained<NSFont> {
    let ns_name = NSString::from_str(name);
    NSFont::fontWithName_size(&ns_name, size).unwrap_or_else(|| NSFont::systemFontOfSize(size))
}

fn color_rgb(rgb: [u8; 3]) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(
        rgb[0] as f64 / 255.0,
        rgb[1] as f64 / 255.0,
        rgb[2] as f64 / 255.0,
        1.0,
    )
}

fn text_attrs(
    font: &NSFont,
    color: &NSColor,
) -> Retained<objc2_foundation::NSDictionary<NSString, objc2::runtime::AnyObject>> {
    let font_obj: &objc2::runtime::AnyObject =
        unsafe { &*(font as *const NSFont as *const objc2::runtime::AnyObject) };
    let color_obj: &objc2::runtime::AnyObject =
        unsafe { &*(color as *const NSColor as *const objc2::runtime::AnyObject) };
    let font_key = unsafe { objc2_app_kit::NSFontAttributeName };
    let color_key = unsafe { objc2_app_kit::NSForegroundColorAttributeName };
    objc2_foundation::NSDictionary::from_slices(&[font_key, color_key], &[font_obj, color_obj])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hex_reads_css() {
        assert_eq!(parse_hex("#1e242e"), Some([0x1e, 0x24, 0x2e]));
        assert_eq!(parse_hex("d0d4dc"), Some([0xd0, 0xd4, 0xdc]));
    }

    #[test]
    fn encode_key_enter_and_arrows() {
        assert_eq!(encode_key(36, "", false, false, false), b"\r");
        assert_eq!(encode_key(126, "", false, false, false), b"\x1b[A");
        assert_eq!(encode_key(0, "a", true, false, false), vec![1]);
    }
}
