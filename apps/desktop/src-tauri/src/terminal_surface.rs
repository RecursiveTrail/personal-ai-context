//! Native terminal grid drawn over the webview pane.
//!
//! The PTY still lives in [`crate::terminal`]. On macOS an `NSView` paints the
//! cells and sends keys straight to that PTY. Other platforms leave painting
//! to xterm and [`SurfaceHub::apply_bounds`] returns false.

use parking_lot::Mutex;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, WebviewWindow};

use crate::terminal::TerminalSessions;

const SCROLLBACK: usize = 10_000;
const MAX_PENDING: usize = 2 * 1024 * 1024;
const PAD: f64 = 2.0;
/// Match xterm's default line-height so glyphs aren't cramped or sparse.
const LINE_HEIGHT: f64 = 1.2;
const CLIPBOARD_ASK: &str = "terminal://clipboard-ask";

pub struct SurfaceHub {
    pending: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    dropped: Mutex<Vec<String>>,
    scheduled: AtomicBool,
    #[cfg(all(target_os = "macos", not(ghostty_kit)))]
    view: std::sync::atomic::AtomicPtr<std::ffi::c_void>,
    #[cfg(ghostty_kit)]
    ghostty: crate::ghostty_surface::GhosttyOverlay,
}

impl SurfaceHub {
    pub fn new() -> Self {
        Self {
            pending: Arc::new(Mutex::new(HashMap::new())),
            dropped: Mutex::new(Vec::new()),
            scheduled: AtomicBool::new(false),
            #[cfg(all(target_os = "macos", not(ghostty_kit)))]
            view: std::sync::atomic::AtomicPtr::new(std::ptr::null_mut()),
            #[cfg(ghostty_kit)]
            ghostty: crate::ghostty_surface::GhosttyOverlay::new(),
        }
    }

    /// Queue PTY output for the native grid. No-op where the grid is not drawn.
    pub fn push(self: &Arc<Self>, app: &AppHandle, id: &str, data: &[u8]) {
        #[cfg(target_os = "macos")]
        {
            if data.is_empty() {
                return;
            }
            {
                let mut map = self.pending.lock();
                let buf = map.entry(id.to_string()).or_default();
                if buf.len() < MAX_PENDING {
                    let room = MAX_PENDING - buf.len();
                    let take = room.min(data.len());
                    buf.extend_from_slice(&data[..take]);
                }
            }
            self.schedule(app);
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (self, app, id, data);
        }
    }

    pub fn drop_session(self: &Arc<Self>, app: &AppHandle, id: &str) {
        #[cfg(target_os = "macos")]
        {
            #[cfg(ghostty_kit)]
            self.ghostty.remove(id);
            self.dropped.lock().push(id.to_string());
            self.pending.lock().remove(id);
            self.schedule(app);
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (self, app, id);
        }
    }

    /// Inject text into the native surface when it owns the shell (Ghostty).
    /// Returns true when handled natively so callers can skip the Paiku PTY.
    pub fn inject_text(&self, id: &str, data: &str) -> bool {
        #[cfg(ghostty_kit)]
        {
            self.ghostty.inject_text(id, data)
        }
        #[cfg(not(ghostty_kit))]
        {
            let _ = (self, id, data);
            false
        }
    }

    /// Ghostty fill of an AppKit parent (native Terminal workbench).
    #[cfg(all(target_os = "macos", ghostty_kit))]
    pub fn apply_fill_parent(
        &self,
        parent: &objc2_app_kit::NSView,
        bounds: SurfaceBounds,
    ) -> Result<(), String> {
        self.ghostty.apply_fill_parent(parent, &bounds)
    }

    /// TermView fill of an AppKit parent (native Terminal workbench without GhosttyKit).
    #[cfg(all(target_os = "macos", not(ghostty_kit)))]
    pub fn apply_fill_parent(
        self: &Arc<Self>,
        app: &AppHandle,
        sessions: &Arc<TerminalSessions>,
        parent: &objc2_app_kit::NSView,
        bounds: SurfaceBounds,
    ) -> Result<(), String> {
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return Err("TermView requires main thread".into());
        };
        if self.view.load(Ordering::Acquire).is_null() {
            let view = TermView::create(
                mtm,
                TermIvars {
                    sessions: Arc::clone(sessions),
                    app: app.clone(),
                    grids: std::cell::RefCell::new(HashMap::new()),
                    active: std::cell::RefCell::new(None),
                    cols: std::cell::Cell::new(80),
                    rows: std::cell::Cell::new(24),
                    cell_w: std::cell::Cell::new(8.0),
                    cell_h: std::cell::Cell::new(16.0),
                    ascender: std::cell::Cell::new(12.0),
                    font_key: std::cell::RefCell::new((String::new(), 0)),
                    fg: std::cell::Cell::new([0xd4, 0xd4, 0xd4]),
                    bg: std::cell::Cell::new([0x1e, 0x1e, 0x1e]),
                    cursor_color: std::cell::Cell::new([0xdc, 0x8a, 0x78]),
                    ansi: std::cell::Cell::new(DEFAULT_ANSI),
                    clipboard: std::cell::RefCell::new("ask".to_string()),
                    shown: std::cell::Cell::new(false),
                },
            );
            let ptr = objc2::rc::Retained::as_ptr(&view) as *mut std::ffi::c_void;
            parent.addSubview(view.ns());
            self.view.store(ptr, Ordering::Release);
            drop(view);
        }
        let ptr = self.view.load(Ordering::Acquire);
        if ptr.is_null() {
            return Err("TermView missing after create".into());
        }
        let view = unsafe { &*(ptr as *const TermView) };
        let as_view = view.ns();
        // Keep under the workbench pane (content-view overlay fights chrome).
        let needs_reparent = match unsafe { as_view.superview() } {
            Some(sv) => !std::ptr::eq(
                objc2::rc::Retained::as_ptr(&sv) as *const _,
                parent as *const _ as *const _,
            ),
            None => true,
        };
        if needs_reparent {
            parent.addSubview(as_view);
        }
        // Local pane coords: fill parent.bounds().
        let mut local = bounds;
        local.x = 0.0;
        local.y = 0.0;
        local.width = parent.bounds().size.width;
        local.height = parent.bounds().size.height;
        local.viewport_height = local.height;
        view.apply(parent, sessions, &local);
        self.flush_main();
        Ok(())
    }

    #[cfg(all(target_os = "macos", ghostty_kit))]
    pub fn hide_ghostty(&self) {
        self.ghostty.hide_surfaces();
    }

    /// Place the grid over the pane. Returns true when this platform owns painting.
    pub fn apply_bounds(
        self: &Arc<Self>,
        app: &AppHandle,
        window: &WebviewWindow,
        sessions: &Arc<TerminalSessions>,
        bounds: SurfaceBounds,
    ) -> bool {
        #[cfg(target_os = "macos")]
        {
            self.apply_bounds_mac(app, window, sessions, bounds)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (self, app, window, sessions, bounds);
            false
        }
    }

    pub fn paste(self: &Arc<Self>, sessions: &Arc<TerminalSessions>, id: &str) {
        #[cfg(target_os = "macos")]
        {
            self.paste_mac(sessions, id);
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (self, sessions, id);
        }
    }
}

#[cfg(target_os = "macos")]
impl SurfaceHub {
    fn schedule(self: &Arc<Self>, app: &AppHandle) {
        if self.scheduled.swap(true, Ordering::AcqRel) {
            return;
        }
        let hub = Arc::clone(self);
        let app_for_cb = app.clone();
        let _ = app.run_on_main_thread(move || {
            hub.scheduled.store(false, Ordering::Release);
            if !hub.flush_main() {
                return;
            }
            let more = !hub.pending.lock().is_empty() || !hub.dropped.lock().is_empty();
            if more {
                hub.schedule(&app_for_cb);
            }
        });
    }

    /// Returns false when there is no view yet, so the caller does not spin.
    fn flush_main(&self) -> bool {
        #[cfg(ghostty_kit)]
        {
            // Ghostty owns IO in the spike; discard buffered PTY paint batches.
            let _ = std::mem::take(&mut *self.pending.lock());
            let _ = std::mem::take(&mut *self.dropped.lock());
            true
        }
        #[cfg(not(ghostty_kit))]
        {
            let batches = std::mem::take(&mut *self.pending.lock());
            let dropped = std::mem::take(&mut *self.dropped.lock());
            let ptr = self.view.load(Ordering::Acquire);
            if ptr.is_null() {
                if !batches.is_empty() {
                    let mut pending = self.pending.lock();
                    for (id, bytes) in batches {
                        pending.entry(id).or_default().extend(bytes);
                    }
                }
                if !dropped.is_empty() {
                    self.dropped.lock().extend(dropped);
                }
                return false;
            }
            // The superview owns the NSView for the process lifetime.
            let view = unsafe { &*(ptr as *const TermView) };
            view.ingest(batches, dropped);
            true
        }
    }

    fn apply_bounds_mac(
        self: &Arc<Self>,
        app: &AppHandle,
        window: &WebviewWindow,
        sessions: &Arc<TerminalSessions>,
        bounds: SurfaceBounds,
    ) -> bool {
        #[cfg(ghostty_kit)]
        {
            let _ = app;
            let mut bounds = bounds;
            // Prefer session cwd when React has not filled it yet (Ghostty shell spawn).
            if bounds.cwd.is_empty() && !bounds.session_id.is_empty() {
                if let Some(cwd) = sessions.session_cwd(&bounds.session_id) {
                    bounds.cwd = cwd.to_string_lossy().into_owned();
                }
            }
            match self.ghostty.apply(window, &bounds) {
                Ok(()) => true,
                Err(e) => {
                    // Do not sticky-own a dead surface — frontend falls back to xterm.
                    eprintln!("[paiku] ghostty surface: {e}");
                    false
                }
            }
        }
        #[cfg(not(ghostty_kit))]
        {
            let Some(mtm) = objc2::MainThreadMarker::new() else {
                return false;
            };
            let content_ptr = match window.ns_view() {
                Ok(ptr) if !ptr.is_null() => ptr,
                _ => return false,
            };
            let content = unsafe { &*(content_ptr as *const objc2_app_kit::NSView) };
            if self.view.load(Ordering::Acquire).is_null() {
                let view = TermView::create(
                    mtm,
                    TermIvars {
                        sessions: Arc::clone(sessions),
                        app: app.clone(),
                        grids: std::cell::RefCell::new(HashMap::new()),
                        active: std::cell::RefCell::new(None),
                        cols: std::cell::Cell::new(80),
                        rows: std::cell::Cell::new(24),
                        cell_w: std::cell::Cell::new(8.0),
                        cell_h: std::cell::Cell::new(16.0),
                        ascender: std::cell::Cell::new(12.0),
                        font_key: std::cell::RefCell::new((String::new(), 0)),
                        fg: std::cell::Cell::new([0xd4, 0xd4, 0xd4]),
                        bg: std::cell::Cell::new([0x1e, 0x1e, 0x1e]),
                        cursor_color: std::cell::Cell::new([0xdc, 0x8a, 0x78]),
                        ansi: std::cell::Cell::new(DEFAULT_ANSI),
                        clipboard: std::cell::RefCell::new("ask".to_string()),
                        shown: std::cell::Cell::new(false),
                    },
                );
                let ptr = objc2::rc::Retained::as_ptr(&view) as *mut std::ffi::c_void;
                attach_view(content, &view);
                self.view.store(ptr, Ordering::Release);
                // Superview retains the view. Drop our Retained so we don't double-free.
                drop(view);
            }
            let ptr = self.view.load(Ordering::Acquire);
            if ptr.is_null() {
                return false;
            }
            let view = unsafe { &*(ptr as *const TermView) };
            view.apply(content, sessions, &bounds);
            self.flush_main();
            true
        }
    }

    fn paste_mac(&self, sessions: &Arc<TerminalSessions>, id: &str) {
        #[cfg(ghostty_kit)]
        {
            let _ = sessions;
            let Ok(text) = crate::clipboard::read_text() else {
                return;
            };
            if text.is_empty() {
                return;
            }
            let _ = self.ghostty.inject_text(id, &text);
        }
        #[cfg(not(ghostty_kit))]
        {
            let ptr = self.view.load(Ordering::Acquire);
            if ptr.is_null() {
                let _ = sessions;
                return;
            }
            let view = unsafe { &*(ptr as *const TermView) };
            view.paste_into(id);
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceBounds {
    pub visible: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// `window.innerHeight` — used to detect windowed titlebar / safe-area underlap.
    #[serde(default)]
    pub viewport_height: f64,
    pub session_id: String,
    /// Working directory for Ghostty-owned shells (empty = Ghostty default).
    #[serde(default)]
    pub cwd: String,
    pub font_family: String,
    pub font_size: f64,
    pub foreground: String,
    pub background: String,
    pub cursor: String,
    /// 16 ANSI colors (normal + bright), matching xterm's theme palette.
    #[serde(default)]
    pub ansi: Vec<String>,
    pub clipboard_access: String,
}

pub const DEFAULT_ANSI: [[u8; 3]; 16] = [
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

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub fg: [u8; 3],
    pub bg: [u8; 3],
    pub ansi: [[u8; 3]; 16],
}

/// Parse up to 16 `#rrggbb` colors; missing/invalid entries keep `DEFAULT_ANSI`.
pub fn parse_ansi_palette(colors: &[String]) -> [[u8; 3]; 16] {
    let mut out = DEFAULT_ANSI;
    for (i, hex) in colors.iter().take(16).enumerate() {
        if let Some(rgb) = parse_hex(hex) {
            out[i] = rgb;
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub col: u16,
    pub cols: u16,
    pub text: String,
    pub fg: [u8; 3],
    pub bg: [u8; 3],
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

pub fn parse_hex(input: &str) -> Option<[u8; 3]> {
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

/// Map a CSS/`getBoundingClientRect` rect (origin top-left, y down) into an
/// NSView-local rect. Non-flipped AppKit views use a bottom-left origin.
pub fn css_rect_to_view_local(
    view_height: f64,
    flipped: bool,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> (f64, f64, f64, f64) {
    let origin_y = if flipped {
        y
    } else {
        view_height - y - height
    };
    (x, origin_y, width, height)
}

/// Extra CSS-Y offset so native frames match the web content in windowed mode.
///
/// When the WKWebView NSView is taller than the CSS viewport (titlebar / safe
/// area underlap), `getBoundingClientRect` y=0 is below the view's top. Fullscreen
/// usually reports equal heights, so the inset collapses to zero.
pub fn css_top_inset(webview_height: f64, viewport_height: f64, layout_inset: f64) -> f64 {
    let layout = layout_inset.max(0.0);
    if layout > 0.5 {
        return layout;
    }
    if viewport_height <= 1.0 || webview_height <= 1.0 {
        return 0.0;
    }
    (webview_height - viewport_height).clamp(0.0, 80.0)
}

/// Place a CSS rect into the content view: webview origin + flipped local Y, with
/// optional top inset for windowed titlebar / safe-area underlap.
pub fn compose_surface_frame(
    webview_origin_x: f64,
    webview_origin_y: f64,
    webview_height: f64,
    flipped: bool,
    css_x: f64,
    css_y: f64,
    css_w: f64,
    css_h: f64,
    css_y_inset: f64,
) -> (f64, f64, f64, f64) {
    let (lx, ly, lw, lh) = css_rect_to_view_local(
        webview_height,
        flipped,
        css_x,
        css_y + css_y_inset,
        css_w,
        css_h,
    );
    (
        webview_origin_x + lx,
        webview_origin_y + ly,
        lw,
        lh,
    )
}

/// Pick a real PostScript font name from a CSS `font-family` stack.
pub fn resolve_mono_font_name(family: &str) -> String {
    for raw in family.split(',') {
        let name = raw.trim().trim_matches('"').trim_matches('\'');
        if name.is_empty() {
            continue;
        }
        if name.eq_ignore_ascii_case("monospace")
            || name.eq_ignore_ascii_case("ui-monospace")
            || name.eq_ignore_ascii_case("SF Mono")
            || name.eq_ignore_ascii_case("SFMono-Regular")
        {
            return "Menlo".to_string();
        }
        if font_exists(name) {
            return name.to_string();
        }
    }
    "Menlo".to_string()
}

fn font_exists(name: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        let ns_name = objc2_foundation::NSString::from_str(name);
        objc2_app_kit::NSFont::fontWithName_size(&ns_name, 12.0).is_some()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = name;
        false
    }
}

pub fn grid_size(width: f64, height: f64, cell_w: f64, cell_h: f64) -> (u16, u16) {
    if cell_w < 1.0 || cell_h < 1.0 || width < 1.0 || height < 1.0 {
        return (2, 2);
    }
    let cols = (width / cell_w).floor() as u16;
    let rows = (height / cell_h).floor() as u16;
    (cols.max(2), rows.max(2))
}

/// Spread leftover pane pixels across cells so the grid uses the full width/height.
pub fn stretch_cell_size(inner_w: f64, inner_h: f64, cols: u16, rows: u16) -> (f64, f64) {
    let cell_w = if cols == 0 {
        1.0
    } else {
        (inner_w / f64::from(cols)).max(1.0)
    };
    let cell_h = if rows == 0 {
        1.0
    } else {
        (inner_h / f64::from(rows)).max(1.0)
    };
    (cell_w, cell_h)
}

pub fn row_spans(screen: &vt100::Screen, row: u16, palette: Palette) -> Vec<Span> {
    let cols = screen.size().1;
    let mut spans: Vec<Span> = Vec::new();
    let mut col = 0u16;
    while col < cols {
        let Some(cell) = screen.cell(row, col) else {
            break;
        };
        if cell.is_wide_continuation() {
            col = col.saturating_add(1);
            continue;
        }
        let bold = cell.bold();
        let italic = cell.italic();
        let underline = cell.underline();
        let mut fg = resolve_color(cell.fgcolor(), palette.fg, &palette.ansi, bold);
        let mut bg = resolve_color(cell.bgcolor(), palette.bg, &palette.ansi, false);
        if cell.inverse() {
            std::mem::swap(&mut fg, &mut bg);
        }
        let ch = if cell.has_contents() {
            cell.contents()
        } else {
            " ".to_string()
        };
        let width = if cell.is_wide() { 2 } else { 1 };
        if let Some(last) = spans.last_mut() {
            if last.fg == fg
                && last.bg == bg
                && last.bold == bold
                && last.italic == italic
                && last.underline == underline
            {
                last.text.push_str(&ch);
                last.cols = last.cols.saturating_add(width);
                col = col.saturating_add(width);
                continue;
            }
        }
        spans.push(Span {
            col,
            cols: width,
            text: ch,
            fg,
            bg,
            bold,
            italic,
            underline,
        });
        col = col.saturating_add(width);
    }
    spans
}

fn resolve_color(
    color: vt100::Color,
    default: [u8; 3],
    ansi: &[[u8; 3]; 16],
    bold: bool,
) -> [u8; 3] {
    match color {
        vt100::Color::Default => default,
        vt100::Color::Idx(index) => {
            // Classic terminal: bold + color 0–7 selects the bright pair.
            let idx = if bold && index < 8 { index + 8 } else { index };
            ansi_index(idx, ansi)
        }
        vt100::Color::Rgb(r, g, b) => [r, g, b],
    }
}

fn ansi_index(index: u8, ansi: &[[u8; 3]; 16]) -> [u8; 3] {
    if index < 16 {
        return ansi[index as usize];
    }
    if index >= 232 {
        let v = 8 + 10 * (index - 232);
        return [v, v, v];
    }
    let i = index - 16;
    let r = i / 36;
    let g = (i % 36) / 6;
    let b = i % 6;
    [cube(r), cube(g), cube(b)]
}

fn cube(level: u8) -> u8 {
    if level == 0 {
        0
    } else {
        55 + 40 * level
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum KeyAction {
    Bytes(Vec<u8>),
    Paste,
    Ignore,
}

pub struct KeyInput<'a> {
    pub key_code: u16,
    pub text: &'a str,
    pub control: bool,
    pub command: bool,
    pub option: bool,
    pub shift: bool,
    pub app_cursor: bool,
}

pub fn encode_key(input: &KeyInput<'_>) -> KeyAction {
    if input.command && !input.control && input.text.eq_ignore_ascii_case("v") {
        return KeyAction::Paste;
    }
    if input.command && !input.control {
        return KeyAction::Ignore;
    }
    if let Some(bytes) = special_key(input) {
        return KeyAction::Bytes(bytes);
    }
    if input.control && !input.command {
        if let Some(ch) = input.text.chars().next() {
            if ch.is_ascii_alphabetic() {
                return KeyAction::Bytes(vec![(ch.to_ascii_lowercase() as u8) & 0x1f]);
            }
        }
    }
    if input.text.is_empty() || input.control {
        return KeyAction::Ignore;
    }
    KeyAction::Bytes(input.text.as_bytes().to_vec())
}

fn special_key(input: &KeyInput<'_>) -> Option<Vec<u8>> {
    let bytes = match input.key_code {
        36 | 76 => b"\r".to_vec(),
        48 => b"\t".to_vec(),
        51 => vec![0x7f],
        53 => vec![0x1b],
        117 => b"\x1b[3~".to_vec(),
        115 => b"\x1b[H".to_vec(),
        119 => b"\x1b[F".to_vec(),
        116 => b"\x1b[5~".to_vec(),
        121 => b"\x1b[6~".to_vec(),
        126 => arrow(b'A', input),
        125 => arrow(b'B', input),
        124 => arrow(b'C', input),
        123 => arrow(b'D', input),
        _ => return None,
    };
    Some(bytes)
}

fn arrow(final_byte: u8, input: &KeyInput<'_>) -> Vec<u8> {
    let mut modifier = 1;
    if input.shift {
        modifier += 1;
    }
    if input.option {
        modifier += 2;
    }
    if input.control {
        modifier += 4;
    }
    let letter = final_byte as char;
    if modifier == 1 {
        if input.app_cursor {
            format!("\u{1b}O{letter}").into_bytes()
        } else {
            format!("\u{1b}[{letter}").into_bytes()
        }
    } else {
        format!("\u{1b}[1;{modifier}{letter}").into_bytes()
    }
}

pub fn paste_payload(text: &str, bracketed: bool) -> String {
    let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        format!("\u{1b}[200~{normalized}\u{1b}[201~")
    } else {
        normalized
    }
}

#[cfg(target_os = "macos")]
fn attach_view(content: &objc2_app_kit::NSView, view: &TermView) {
    let as_view = unsafe { &*(view as *const TermView as *const objc2_app_kit::NSView) };
    let webview = find_webview(content);
    if let Some(webview) = webview.as_ref() {
        content.addSubview_positioned_relativeTo(
            as_view,
            objc2_app_kit::NSWindowOrderingMode::Above,
            Some(webview),
        );
    } else {
        content.addSubview(as_view);
    }
    // Do not enable wantsLayer: a layer-backed flipped NSView inverts (or otherwise
    // scrambles) drawRect output, which is exactly the black/misplaced terminal grid.
    as_view.setHidden(true);
}

#[cfg(target_os = "macos")]
fn find_webview(content: &objc2_app_kit::NSView) -> Option<objc2::rc::Retained<objc2_app_kit::NSView>> {
    let subs = content.subviews();
    for i in 0..subs.count() {
        let view = subs.objectAtIndex(i);
        let name = view.class().name();
        if name.to_string_lossy().contains("WebView") {
            return Some(view);
        }
    }
    None
}

#[cfg(target_os = "macos")]
struct TermIvars {
    sessions: Arc<TerminalSessions>,
    app: AppHandle,
    grids: std::cell::RefCell<HashMap<String, vt100::Parser>>,
    active: std::cell::RefCell<Option<String>>,
    cols: std::cell::Cell<u16>,
    rows: std::cell::Cell<u16>,
    cell_w: std::cell::Cell<f64>,
    cell_h: std::cell::Cell<f64>,
    ascender: std::cell::Cell<f64>,
    font_key: std::cell::RefCell<(String, i32)>,
    fg: std::cell::Cell<[u8; 3]>,
    bg: std::cell::Cell<[u8; 3]>,
    cursor_color: std::cell::Cell<[u8; 3]>,
    ansi: std::cell::Cell<[[u8; 3]; 16]>,
    clipboard: std::cell::RefCell<String>,
    shown: std::cell::Cell<bool>,
}

#[cfg(target_os = "macos")]
use objc2::{DefinedClass, MainThreadOnly};
#[cfg(target_os = "macos")]
use objc2_app_kit::NSStringDrawing;

#[cfg(target_os = "macos")]
objc2::define_class!(
    #[unsafe(super(objc2_app_kit::NSView))]
    #[thread_kind = MainThreadOnly]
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

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: objc2_foundation::NSRect) {
            self.paint();
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &objc2_app_kit::NSEvent) {
            self.on_key(event);
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &objc2_app_kit::NSEvent) {
            self.focus_self();
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &objc2_app_kit::NSEvent) {
            self.on_scroll(event.scrollingDeltaY());
        }
    }
);

#[cfg(target_os = "macos")]
impl TermView {
    fn create(mtm: objc2::MainThreadMarker, ivars: TermIvars) -> objc2::rc::Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ivars);
        let frame = objc2_foundation::NSRect::new(
            objc2_foundation::NSPoint::new(0.0, 0.0),
            objc2_foundation::NSSize::new(0.0, 0.0),
        );
        unsafe { objc2::msg_send![super(this), initWithFrame: frame] }
    }

    fn ns(&self) -> &objc2_app_kit::NSView {
        unsafe { &*(self as *const Self as *const objc2_app_kit::NSView) }
    }

    fn apply(&self, content: &objc2_app_kit::NSView, sessions: &Arc<TerminalSessions>, bounds: &SurfaceBounds) {
        *self.ivars().active.borrow_mut() = if bounds.session_id.is_empty() {
            None
        } else {
            Some(bounds.session_id.clone())
        };
        *self.ivars().clipboard.borrow_mut() = if bounds.clipboard_access.is_empty() {
            "ask".to_string()
        } else {
            bounds.clipboard_access.clone()
        };
        if let Some(fg) = parse_hex(&bounds.foreground) {
            self.ivars().fg.set(fg);
        }
        if let Some(bg) = parse_hex(&bounds.background) {
            self.ivars().bg.set(bg);
        }
        if let Some(cursor) = parse_hex(&bounds.cursor) {
            self.ivars().cursor_color.set(cursor);
        }
        if !bounds.ansi.is_empty() {
            self.ivars().ansi.set(parse_ansi_palette(&bounds.ansi));
        }
        self.sync_font(&bounds.font_family, bounds.font_size);

        let show = bounds.visible && bounds.width > 1.0 && bounds.height > 1.0;
        let frame = view_frame(
            content,
            bounds.x,
            bounds.y,
            bounds.width,
            bounds.height,
            bounds.viewport_height,
        );
        self.ns().setFrame(frame);
        self.ns().setHidden(!show);
        if show {
            // Size the PTY from the real NSView box so cols match what agents paint into.
            let box_size = self.ns().bounds().size;
            let inner_w = (box_size.width - PAD * 2.0).max(1.0);
            let inner_h = (box_size.height - PAD * 2.0).max(1.0);
            let (cols, rows) = grid_size(
                inner_w,
                inner_h,
                self.ivars().cell_w.get(),
                self.ivars().cell_h.get(),
            );
            if cols != self.ivars().cols.get() || rows != self.ivars().rows.get() {
                self.ivars().cols.set(cols);
                self.ivars().rows.set(rows);
                for parser in self.ivars().grids.borrow_mut().values_mut() {
                    parser.set_size(rows, cols);
                }
                if let Some(id) = self.ivars().active.borrow().clone() {
                    let _ = sessions.resize(&id, cols, rows);
                }
            }
            if !self.ivars().shown.get() {
                self.ivars().shown.set(true);
                self.focus_self();
            }
        } else {
            self.ivars().shown.set(false);
        }
        self.ns().setNeedsDisplay(true);
    }

    fn sync_font(&self, family: &str, size: f64) {
        let size = size.clamp(8.0, 72.0);
        let tenths = (size * 10.0).round() as i32;
        let name = resolve_mono_font_name(family);
        if *self.ivars().font_key.borrow() == (name.clone(), tenths) {
            return;
        }
        *self.ivars().font_key.borrow_mut() = (name.clone(), tenths);
        let font = font_named(&name, size);
        let sample = objc2_foundation::NSString::from_str("M");
        let attrs = text_attrs(&font, &color_rgb([255, 255, 255]));
        // Measure a real monospace cell ("M"), not maximumAdvancement — system UI
        // fallback fonts report a huge max advance (~35pt) that collapses the grid.
        let measured = unsafe { sample.sizeWithAttributes(Some(&attrs)) };
        let ascender = font.ascender().max(1.0);
        let descender = font.descender();
        let leading = font.leading();
        let natural_h = (ascender - descender + leading)
            .max(measured.height)
            .max(1.0);
        let cell_h = (natural_h * LINE_HEIGHT).ceil().max(1.0);
        // Cap runaway advances (non-mono fallbacks) so PTY cols track the pane.
        let cell_w = measured.width.max(1.0).min((size * 0.85).max(1.0));
        self.ivars().cell_w.set(cell_w);
        self.ivars().cell_h.set(cell_h);
        self.ivars().ascender.set(ascender);
    }

    fn ingest(&self, batches: HashMap<String, Vec<u8>>, dropped: Vec<String>) {
        {
            let mut grids = self.ivars().grids.borrow_mut();
            for id in dropped {
                grids.remove(&id);
            }
            let rows = self.ivars().rows.get();
            let cols = self.ivars().cols.get();
            for (id, bytes) in batches {
                let parser = grids
                    .entry(id)
                    .or_insert_with(|| vt100::Parser::new(rows, cols, SCROLLBACK));
                parser.process(&bytes);
            }
        }
        self.ns().setNeedsDisplay(true);
    }

    fn paint(&self) {
        use objc2_app_kit::NSStringDrawing;
        let ns = self.ns();
        if let Some(ctx) = objc2_app_kit::NSGraphicsContext::currentContext() {
            ctx.setShouldAntialias(true);
        }
        let bg = self.ivars().bg.get();
        color_rgb(bg).setFill();
        objc2_app_kit::NSRectFill(ns.bounds());
        let Some(id) = self.ivars().active.borrow().clone() else {
            return;
        };
        let grids = self.ivars().grids.borrow();
        let Some(parser) = grids.get(&id) else {
            return;
        };
        let screen = parser.screen();
        let (rows, cols) = screen.size();
        let palette = Palette {
            fg: self.ivars().fg.get(),
            bg,
            ansi: self.ivars().ansi.get(),
        };
        let (font_name, tenths) = self.ivars().font_key.borrow().clone();
        let size = if tenths == 0 { 14.0 } else { tenths as f64 / 10.0 };
        let name = if font_name.is_empty() {
            "Menlo"
        } else {
            font_name.as_str()
        };
        let font = font_named(name, size);
        let bold_font = bold_font_named(name, size);
        let bounds = ns.bounds();
        let inner_w = (bounds.size.width - PAD * 2.0).max(1.0);
        let inner_h = (bounds.size.height - PAD * 2.0).max(1.0);
        let (cell_w, cell_h) = stretch_cell_size(inner_w, inner_h, cols, rows);
        let text_y_nudge = ((cell_h - self.ivars().ascender.get()).max(0.0) * 0.35).min(cell_h * 0.2);
        // Flipped NSView: drawAtPoint uses the top-left of the string's bounding box.
        for row in 0..rows {
            for span in row_spans(screen, row, palette) {
                let x = PAD + span.col as f64 * cell_w;
                let y = PAD + row as f64 * cell_h;
                if span.bg != bg {
                    color_rgb(span.bg).setFill();
                    objc2_app_kit::NSRectFill(objc2_foundation::NSRect::new(
                        objc2_foundation::NSPoint::new(x, y),
                        objc2_foundation::NSSize::new(span.cols as f64 * cell_w, cell_h),
                    ));
                }
                if span.text.chars().any(|ch| ch != ' ') {
                    let text = objc2_foundation::NSString::from_str(&span.text);
                    let face = if span.bold { &bold_font } else { &font };
                    let attrs = text_attrs(face, &color_rgb(span.fg));
                    unsafe {
                        text.drawAtPoint_withAttributes(
                            objc2_foundation::NSPoint::new(x, y + text_y_nudge),
                            Some(&attrs),
                        );
                    }
                }
                if span.underline {
                    color_rgb(span.fg).setStroke();
                    let path = objc2_app_kit::NSBezierPath::new();
                    let y_line = y + cell_h - 1.5;
                    path.moveToPoint(objc2_foundation::NSPoint::new(x, y_line));
                    path.lineToPoint(objc2_foundation::NSPoint::new(
                        x + span.cols as f64 * cell_w,
                        y_line,
                    ));
                    path.setLineWidth(1.0);
                    path.stroke();
                }
            }
        }
        if screen.scrollback() == 0 && !screen.hide_cursor() {
            let (row, col) = screen.cursor_position();
            let x = PAD + col as f64 * cell_w;
            let y = PAD + row as f64 * cell_h;
            color_rgb(self.ivars().cursor_color.get()).setFill();
            objc2_app_kit::NSRectFill(objc2_foundation::NSRect::new(
                objc2_foundation::NSPoint::new(x, y),
                objc2_foundation::NSSize::new(cell_w, cell_h),
            ));
            if let Some(cell) = screen.cell(row, col) {
                if cell.has_contents() && !cell.is_wide_continuation() {
                    let text = objc2_foundation::NSString::from_str(&cell.contents());
                    let attrs = text_attrs(&font, &color_rgb(bg));
                    unsafe {
                        text.drawAtPoint_withAttributes(
                            objc2_foundation::NSPoint::new(x, y + text_y_nudge),
                            Some(&attrs),
                        );
                    }
                }
            }
        }
    }

    fn on_key(&self, event: &objc2_app_kit::NSEvent) {
        let flags = event.modifierFlags();
        let text = event
            .characters()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let action = encode_key(&KeyInput {
            key_code: event.keyCode() as u16,
            text: &text,
            control: flags.contains(objc2_app_kit::NSEventModifierFlags::Control),
            command: flags.contains(objc2_app_kit::NSEventModifierFlags::Command),
            option: flags.contains(objc2_app_kit::NSEventModifierFlags::Option),
            shift: flags.contains(objc2_app_kit::NSEventModifierFlags::Shift),
            app_cursor: self.app_cursor(),
        });
        match action {
            KeyAction::Ignore => unsafe { objc2::msg_send![super(self), keyDown: event] }
            KeyAction::Paste => self.begin_paste(),
            KeyAction::Bytes(bytes) => {
                self.scroll_to_bottom();
                self.write_bytes(&bytes);
            }
        }
    }

    fn on_scroll(&self, delta_y: f64) {
        let cell_h = self.ivars().cell_h.get().max(1.0);
        let rows = (delta_y.abs() / cell_h).round() as usize;
        if rows == 0 {
            return;
        }
        let Some(id) = self.ivars().active.borrow().clone() else {
            return;
        };
        let mut grids = self.ivars().grids.borrow_mut();
        let Some(parser) = grids.get_mut(&id) else {
            return;
        };
        if parser.screen().alternate_screen() {
            return;
        }
        let current = parser.screen().scrollback();
        let next = if delta_y > 0.0 {
            current.saturating_add(rows)
        } else {
            current.saturating_sub(rows)
        };
        parser.set_scrollback(next);
        drop(grids);
        self.ns().setNeedsDisplay(true);
    }

    fn begin_paste(&self) {
        let mode = self.ivars().clipboard.borrow().clone();
        let Some(id) = self.ivars().active.borrow().clone() else {
            return;
        };
        if mode == "deny" {
            return;
        }
        if mode == "allow" {
            self.paste_into(&id);
            return;
        }
        let _ = self.ivars().app.emit(
            CLIPBOARD_ASK,
            serde_json::json!({ "id": id }),
        );
    }

    fn paste_into(&self, id: &str) {
        let Ok(text) = crate::clipboard::read_text() else {
            return;
        };
        if text.is_empty() {
            return;
        }
        self.scroll_to_bottom();
        let bracketed = self
            .ivars()
            .grids
            .borrow()
            .get(id)
            .map(|parser| parser.screen().bracketed_paste())
            .unwrap_or(false);
        let payload = paste_payload(&text, bracketed);
        let _ = self.ivars().sessions.write(id, &payload);
    }

    fn write_bytes(&self, bytes: &[u8]) {
        let Ok(text) = std::str::from_utf8(bytes) else {
            return;
        };
        let Some(id) = self.ivars().active.borrow().clone() else {
            return;
        };
        let _ = self.ivars().sessions.write(&id, text);
    }

    fn scroll_to_bottom(&self) {
        let Some(id) = self.ivars().active.borrow().clone() else {
            return;
        };
        if let Some(parser) = self.ivars().grids.borrow_mut().get_mut(&id) {
            parser.set_scrollback(0);
        }
    }

    fn app_cursor(&self) -> bool {
        let Some(id) = self.ivars().active.borrow().clone() else {
            return false;
        };
        self.ivars()
            .grids
            .borrow()
            .get(&id)
            .map(|parser| parser.screen().application_cursor())
            .unwrap_or(false)
    }

    fn focus_self(&self) {
        let Some(window) = self.ns().window() else {
            return;
        };
        let responder = unsafe { &*(self as *const Self as *const objc2_app_kit::NSResponder) };
        window.makeFirstResponder(Some(responder));
    }
}

#[cfg(target_os = "macos")]
fn titlebar_layout_inset(
    content: &objc2_app_kit::NSView,
    webview: &objc2_app_kit::NSView,
) -> f64 {
    // FullSizeContentView / safe-area: CSS y=0 sits below the webview's top while
    // the NSView still fills the content view — common in windowed mode.
    let safe = webview.safeAreaInsets().top.max(0.0);
    let Some(window) = content.window() else {
        return safe;
    };
    let layout = window.contentLayoutRect();
    let wv_in_window = webview.convertRect_toView(webview.bounds(), None);
    let wv_top = wv_in_window.origin.y + wv_in_window.size.height;
    let layout_top = layout.origin.y + layout.size.height;
    let from_layout = (wv_top - layout_top).clamp(0.0, wv_in_window.size.height);
    from_layout.max(safe)
}

#[cfg(target_os = "macos")]
pub(crate) fn view_frame(
    content: &objc2_app_kit::NSView,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    viewport_height: f64,
) -> objc2_foundation::NSRect {
    // getBoundingClientRect is CSS top-left. Map into the content view using the
    // webview's frame in that space (parent is not flipped), plus any windowed
    // titlebar / viewport underlap so the grid doesn't sit on the HTML header.
    let (origin_x, origin_y, view_h, layout_inset, flipped) =
        if let Some(webview) = find_webview(content) {
            let frame = webview.frame();
            (
                frame.origin.x,
                frame.origin.y,
                frame.size.height,
                titlebar_layout_inset(content, &webview),
                webview.isFlipped(),
            )
        } else {
            let bounds = content.bounds();
            (
                0.0,
                0.0,
                bounds.size.height,
                0.0,
                content.isFlipped(),
            )
        };
    let inset = css_top_inset(view_h, viewport_height, layout_inset);
    let (lx, ly, lw, lh) = css_rect_to_view_local(view_h, flipped, x, y + inset, width, height);
    if let Some(webview) = find_webview(content) {
        // convertRect honors bounds.origin / transforms for position; keep the CSS
        // width/height so a bad scale doesn't shrink the grid (half-width agent UI).
        let local = objc2_foundation::NSRect::new(
            objc2_foundation::NSPoint::new(lx, ly),
            objc2_foundation::NSSize::new(lw, lh),
        );
        let mut frame = webview.convertRect_toView(local, Some(content));
        frame.size.width = lw;
        frame.size.height = lh;
        return frame;
    }
    let _ = (origin_x, origin_y);
    objc2_foundation::NSRect::new(
        objc2_foundation::NSPoint::new(origin_x + lx, origin_y + ly),
        objc2_foundation::NSSize::new(lw, lh),
    )
}

#[cfg(target_os = "macos")]
fn font_named(name: &str, size: f64) -> objc2::rc::Retained<objc2_app_kit::NSFont> {
    let ns_name = objc2_foundation::NSString::from_str(name);
    objc2_app_kit::NSFont::fontWithName_size(&ns_name, size)
        .unwrap_or_else(|| objc2_app_kit::NSFont::systemFontOfSize(size))
}

fn bold_font_named(name: &str, size: f64) -> objc2::rc::Retained<objc2_app_kit::NSFont> {
    for candidate in [
        format!("{name}-Bold"),
        format!("{name}Bold"),
        format!("{name} Bold"),
        "Menlo-Bold".to_string(),
    ] {
        let ns_name = objc2_foundation::NSString::from_str(&candidate);
        if let Some(font) = objc2_app_kit::NSFont::fontWithName_size(&ns_name, size) {
            return font;
        }
    }
    font_named(name, size)
}

#[cfg(target_os = "macos")]
fn color_rgb(rgb: [u8; 3]) -> objc2::rc::Retained<objc2_app_kit::NSColor> {
    objc2_app_kit::NSColor::colorWithSRGBRed_green_blue_alpha(
        rgb[0] as f64 / 255.0,
        rgb[1] as f64 / 255.0,
        rgb[2] as f64 / 255.0,
        1.0,
    )
}

#[cfg(target_os = "macos")]
fn text_attrs(
    font: &objc2_app_kit::NSFont,
    color: &objc2_app_kit::NSColor,
) -> objc2::rc::Retained<
    objc2_foundation::NSDictionary<objc2_foundation::NSString, objc2::runtime::AnyObject>,
> {
    let font_obj: &objc2::runtime::AnyObject =
        unsafe { &*(font as *const objc2_app_kit::NSFont as *const objc2::runtime::AnyObject) };
    let color_obj: &objc2::runtime::AnyObject =
        unsafe { &*(color as *const objc2_app_kit::NSColor as *const objc2::runtime::AnyObject) };
    let font_key = unsafe { objc2_app_kit::NSFontAttributeName };
    let color_key = unsafe { objc2_app_kit::NSForegroundColorAttributeName };
    objc2_foundation::NSDictionary::from_slices(&[font_key, color_key], &[font_obj, color_obj])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: u16, text: &str) -> KeyInput<'_> {
        KeyInput {
            key_code: code,
            text,
            control: false,
            command: false,
            option: false,
            shift: false,
            app_cursor: false,
        }
    }

    #[test]
    fn grid_size_fits_cells_and_stays_at_least_two() {
        assert_eq!(grid_size(80.0, 48.0, 8.0, 16.0), (10, 3));
        assert_eq!(grid_size(1.0, 1.0, 8.0, 16.0), (2, 2));
    }

    #[test]
    fn stretch_cell_size_fills_the_pane() {
        let (w, h) = stretch_cell_size(100.0, 48.0, 10, 3);
        assert!((w - 10.0).abs() < f64::EPSILON);
        assert!((h - 16.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bold_indexed_color_uses_bright_pair() {
        let mut parser = vt100::Parser::new(4, 20, 0);
        parser.process(b"\x1b[1;31mHi");
        let spans = row_spans(
            parser.screen(),
            0,
            Palette {
                fg: [255, 255, 255],
                bg: [0, 0, 0],
                ansi: DEFAULT_ANSI,
            },
        );
        assert!(spans[0].bold);
        assert_eq!(spans[0].fg, DEFAULT_ANSI[9]);
    }

    #[test]
    fn plain_text_lands_on_the_first_row() {
        let mut parser = vt100::Parser::new(4, 20, 0);
        parser.process(b"hello");
        let spans = row_spans(
            parser.screen(),
            0,
            Palette {
                fg: [1, 1, 1],
                bg: [0, 0, 0],
                ansi: DEFAULT_ANSI,
            },
        );
        assert_eq!(spans[0].text.starts_with("hello"), true);
        assert_eq!(spans[0].fg, [1, 1, 1]);
    }

    #[test]
    fn ansi_red_uses_the_named_red() {
        let mut parser = vt100::Parser::new(4, 20, 0);
        parser.process(b"\x1b[31mHi");
        let spans = row_spans(
            parser.screen(),
            0,
            Palette {
                fg: [255, 255, 255],
                bg: [0, 0, 0],
                ansi: DEFAULT_ANSI,
            },
        );
        assert_eq!(spans[0].text.starts_with("Hi"), true);
        assert_eq!(spans[0].fg, [205, 49, 49]);
    }

    #[test]
    fn ansi_palette_override_replaces_named_red() {
        let mut ansi = DEFAULT_ANSI;
        ansi[1] = [0xd2, 0x0f, 0x39];
        let mut parser = vt100::Parser::new(4, 20, 0);
        parser.process(b"\x1b[31mHi");
        let spans = row_spans(
            parser.screen(),
            0,
            Palette {
                fg: [255, 255, 255],
                bg: [0, 0, 0],
                ansi,
            },
        );
        assert_eq!(spans[0].fg, [0xd2, 0x0f, 0x39]);
    }

    #[test]
    fn parse_ansi_palette_fills_from_hex() {
        let parsed = parse_ansi_palette(&["#5c5f77".into(), "nope".into()]);
        assert_eq!(parsed[0], [0x5c, 0x5f, 0x77]);
        assert_eq!(parsed[1], DEFAULT_ANSI[1]);
    }

    #[test]
    fn encode_key_maps_typing_arrows_and_paste() {
        assert_eq!(
            encode_key(&key(0, "a")),
            KeyAction::Bytes(b"a".to_vec())
        );
        assert_eq!(
            encode_key(&key(126, "")),
            KeyAction::Bytes(b"\x1b[A".to_vec())
        );
        let mut paste = key(0, "v");
        paste.command = true;
        assert_eq!(encode_key(&paste), KeyAction::Paste);
        let mut interrupt = key(0, "c");
        interrupt.control = true;
        assert_eq!(encode_key(&interrupt), KeyAction::Bytes(vec![0x03]));
        let mut quit = key(0, "q");
        quit.command = true;
        assert_eq!(encode_key(&quit), KeyAction::Ignore);
    }

    #[test]
    fn paste_payload_normalizes_newlines_and_brackets() {
        assert_eq!(paste_payload("a\nb", false), "a\rb");
        assert_eq!(paste_payload("a", true), "\u{1b}[200~a\u{1b}[201~");
    }

    #[test]
    fn parse_hex_reads_css_colors() {
        assert_eq!(parse_hex("#dc8a78"), Some([0xdc, 0x8a, 0x78]));
        assert_eq!(parse_hex("nope"), None);
    }

    #[test]
    fn css_rect_flips_y_for_bottom_left_views() {
        // Pane near the top of an 800pt webview must sit near the top in AppKit
        // (origin near height - y - h), not at CSS y measured from the bottom.
        let (x, y, w, h) = css_rect_to_view_local(800.0, false, 220.0, 60.0, 500.0, 700.0);
        assert_eq!((x, y, w, h), (220.0, 40.0, 500.0, 700.0));
    }

    #[test]
    fn css_rect_keeps_y_for_flipped_views() {
        let (x, y, w, h) = css_rect_to_view_local(800.0, true, 220.0, 60.0, 500.0, 700.0);
        assert_eq!((x, y, w, h), (220.0, 60.0, 500.0, 700.0));
    }

    #[test]
    fn css_top_inset_uses_layout_then_viewport_gap() {
        assert_eq!(css_top_inset(600.0, 572.0, 28.0), 28.0);
        assert_eq!(css_top_inset(600.0, 572.0, 0.0), 28.0);
        assert_eq!(css_top_inset(800.0, 800.0, 0.0), 0.0);
        assert_eq!(css_top_inset(600.0, 0.0, 0.0), 0.0);
    }

    #[test]
    fn compose_surface_frame_applies_windowed_top_inset() {
        // Same CSS pane as a 600pt webview: without inset AppKit y=37; with 28pt
        // titlebar underlap the native frame must sit 28pt lower (y=9).
        let (_, y_raw, _, _) =
            compose_surface_frame(0.0, 0.0, 600.0, false, 220.0, 50.0, 500.0, 513.0, 0.0);
        let (_, y_inset, _, _) =
            compose_surface_frame(0.0, 0.0, 600.0, false, 220.0, 50.0, 500.0, 513.0, 28.0);
        assert_eq!(y_raw, 37.0);
        assert_eq!(y_inset, 9.0);
    }

    #[test]
    fn resolve_mono_font_name_handles_css_stacks_and_generics() {
        assert_eq!(resolve_mono_font_name("monospace"), "Menlo");
        assert_eq!(resolve_mono_font_name("SF Mono, Menlo, monospace"), "Menlo");
        assert_eq!(
            resolve_mono_font_name("Menlo, Monaco, 'Courier New', monospace"),
            "Menlo"
        );
        assert_eq!(resolve_mono_font_name(""), "Menlo");
    }
}
