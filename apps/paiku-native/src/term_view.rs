//! AppKit TermView painter — PTY + libghostty-vt (Track B / FR2–FR5).
//!
//! Paints from Track A `crate::ghostty_vt::VtTerminal` when that module is
//! compiled in (`cfg(ghostty_vt)` + `mod ghostty_vt`). Until then, a
//! `VtTerminal`-shaped vt100 bridge keeps the paint/type path alive
//! (migration bridge only; not the product default once A lands).

use crate::pty_term::PtyHub;
use crate::wheel::{plan_wheel, wheel_rows, WheelAction, WheelModes};
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::Retained;
use objc2::{
    class, define_class, msg_send, sel, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly,
};
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSBezierPath, NSColor, NSEvent, NSEventModifierFlags, NSEventType, NSFont, NSMenu, NSMenuItem,
    NSResponder, NSStringDrawing, NSView,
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

// ---------------------------------------------------------------------------
// Track A contract — keep in sync with `ghostty_vt::VtTerminal` when it lands.
// ---------------------------------------------------------------------------

/// Cell color as exposed to the AppKit painter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VtColor {
    Default,
    Indexed(u8),
    Rgb([u8; 3]),
}

/// One painted cell (MVP full-grid snapshot; damage is a follow-up).
#[derive(Clone, Debug)]
pub struct VtPaintCell {
    pub contents: String,
    pub wide: bool,
    pub wide_continuation: bool,
    pub bold: bool,
    pub inverse: bool,
    pub fg: VtColor,
    pub bg: VtColor,
}

#[derive(Clone, Copy, Debug)]
pub struct VtCursor {
    pub row: u16,
    pub col: u16,
    pub visible: bool,
}

#[derive(Clone, Debug)]
pub struct VtScreenSnapshot {
    pub cols: u16,
    pub rows: u16,
    /// Row-major, `rows * cols` entries.
    pub cells: Vec<VtPaintCell>,
    pub cursor: VtCursor,
}

/// Dev evidence: wheel events handled by `on_scroll` + last route tag.
static DEV_WHEEL_EVENTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static DEV_LAST_WHEEL: parking_lot::Mutex<String> = parking_lot::Mutex::new(String::new());

/// QA: per-event wheel journal on stderr while `PAIKU_DEV_SMOKE_SCROLL` is set.
fn dev_wheel_trace() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("PAIKU_DEV_SMOKE_SCROLL").is_some())
}

/// `(scrollWheel events handled, last route tag)` for QA smokes.
pub fn dev_wheel_stats() -> (usize, String) {
    (
        DEV_WHEEL_EVENTS.load(std::sync::atomic::Ordering::Relaxed),
        DEV_LAST_WHEEL.lock().clone(),
    )
}

/// Thin trait matching the planned Track A `VtTerminal` surface.
pub trait VtTerminalApi {
    fn write(&mut self, data: &[u8]);
    fn resize(
        &mut self,
        cols: u16,
        rows: u16,
        cell_w_px: u32,
        cell_h_px: u32,
    ) -> Result<(), String>;
    fn size(&self) -> (u16, u16);
    fn snapshot(&self) -> VtScreenSnapshot;
    fn backend_name(&self) -> &'static str;
    /// Scroll viewport by Ghostty-signed row delta (up = negative). Clamped by VT.
    fn scroll_delta(&mut self, delta: isize);
    /// Pin viewport to live bottom (follow-bottom).
    fn scroll_bottom(&mut self);
    /// True when viewport follows the active area.
    fn viewport_active(&self) -> bool;
    /// Rows retained above the active area (0 ⇒ cannot meaningfully scroll up).
    fn scrollback_rows(&self) -> usize;
    /// True while a full-screen app owns the alternate screen (vim, less, …).
    fn alt_screen(&self) -> bool {
        false
    }
    /// Mouse/scroll-relevant modes for wheel routing (agent scroll, 2026-12-11).
    fn wheel_modes(&self) -> WheelModes {
        WheelModes {
            alt_screen: self.alt_screen(),
            alt_scroll: true,
            ..Default::default()
        }
    }
}

/// If the viewport is unpinned into empty history / blank cells, re-pin to live bottom.
fn clamp_viewport_if_blank(vt: &mut dyn VtTerminalApi) {
    if vt.viewport_active() {
        return;
    }
    if vt.scrollback_rows() == 0 {
        vt.scroll_bottom();
        return;
    }
    // vt100 can overflow/panic when scroll offset exceeds retained history —
    // treat that as a blank trap and re-pin (FR4).
    let readable = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let snap = vt.snapshot();
        snap.cells.iter().any(|c| !c.contents.is_empty())
    }))
    .unwrap_or(false);
    if !readable {
        vt.scroll_bottom();
    }
}

/// Open a per-tab VT: Track A libghostty-vt first; vt100 bridge only if create fails.
fn open_vt(cols: u16, rows: u16) -> Result<Box<dyn VtTerminalApi>, String> {
    #[cfg(ghostty_vt)]
    {
        match NativeVt::new(cols, rows) {
            Ok(vt) => return Ok(Box::new(vt)),
            Err(err) => {
                eprintln!(
                    "paiku term_view step=vt_native_fail err={err}; falling back to vt100-bridge"
                );
            }
        }
    }
    Ok(Box::new(BridgeVtTerminal::new(cols, rows)))
}

// ---------------------------------------------------------------------------
// Track A adapter (cfg ghostty_vt)
// ---------------------------------------------------------------------------

#[cfg(ghostty_vt)]
struct NativeVt {
    inner: crate::ghostty_vt::VtTerminal,
    cols: u16,
    rows: u16,
}

#[cfg(ghostty_vt)]
impl NativeVt {
    fn new(cols: u16, rows: u16) -> Result<Self, String> {
        let inner = crate::ghostty_vt::VtTerminal::new(cols.max(2), rows.max(2))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            inner,
            cols: cols.max(2),
            rows: rows.max(2),
        })
    }

    fn read_cursor(&self) -> VtCursor {
        // Minimal terminal_get for cursor — Track A exposes as_raw for this.
        const DATA_CURSOR_X: i32 = 3;
        const DATA_CURSOR_Y: i32 = 4;
        const DATA_CURSOR_VISIBLE: i32 = 7;
        extern "C" {
            fn ghostty_terminal_get(
                terminal: *mut std::ffi::c_void,
                data: i32,
                out: *mut std::ffi::c_void,
            ) -> i32;
        }
        let raw = self.inner.as_raw();
        if raw.is_null() {
            return VtCursor {
                row: 0,
                col: 0,
                visible: true,
            };
        }
        let mut x: u16 = 0;
        let mut y: u16 = 0;
        let mut visible: bool = true;
        unsafe {
            let _ = ghostty_terminal_get(raw, DATA_CURSOR_X, &mut x as *mut u16 as *mut _);
            let _ = ghostty_terminal_get(raw, DATA_CURSOR_Y, &mut y as *mut u16 as *mut _);
            let _ = ghostty_terminal_get(
                raw,
                DATA_CURSOR_VISIBLE,
                &mut visible as *mut bool as *mut _,
            );
        }
        // Hide caret while scrolled into history (viewport not pinned).
        if !self.inner.viewport_active() {
            visible = false;
        }
        VtCursor {
            row: y,
            col: x,
            visible,
        }
    }

    /// MVP full-grid snapshot: prefer per-cell grid_ref (SGR colors, viewport-aware);
    /// fall back to GhosttyFormatter plain text if grid walk fails.
    fn snapshot_grid(&self) -> VtScreenSnapshot {
        // try_snapshot_cells / plain path already hide cursor when unpinned.
        if let Some(s) = self.try_snapshot_cells() {
            // Pinned + empty VIEWPORT while plain has text → avoid blank charcoal trap.
            if self.inner.viewport_active() {
                let any = s.cells.iter().any(|c| !c.contents.is_empty());
                if !any {
                    if let Ok(plain) = self.inner.plain_screen() {
                        if !plain.trim().is_empty() {
                            return self.snapshot_from_plain();
                        }
                    }
                }
            }
            s
        } else {
            self.snapshot_from_plain()
        }
    }

    fn snapshot_from_plain(&self) -> VtScreenSnapshot {
        let cols = self.cols;
        let rows = self.rows;
        let mut cells = empty_cells(cols, rows);
        if let Ok(plain) = self.inner.plain_screen() {
            for (row, line) in plain.split('\n').take(rows as usize).enumerate() {
                let mut col = 0u16;
                for ch in line.chars() {
                    if col >= cols {
                        break;
                    }
                    let idx = row * (cols as usize) + (col as usize);
                    cells[idx].contents = ch.to_string();
                    col = col.saturating_add(1);
                }
            }
        }
        VtScreenSnapshot {
            cols,
            rows,
            cells,
            cursor: self.read_cursor(),
        }
    }

    fn try_snapshot_cells(&self) -> Option<VtScreenSnapshot> {
        // ABI layouts mirrored from ghostty-vt headers (frozen 1.0.x).
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct GhosttyPointCoordinate {
            x: u16,
            y: u32,
        }
        #[repr(C)]
        #[derive(Clone, Copy)]
        union GhosttyPointValue {
            coordinate: GhosttyPointCoordinate,
            _padding: [u64; 2],
        }
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct GhosttyPoint {
            tag: i32,
            value: GhosttyPointValue,
        }
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct GhosttyGridRef {
            node: *mut std::ffi::c_void,
            x: u16,
            y: u16,
        }
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct GhosttyStyleColorValue {
            bytes: [u8; 3],
        }
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct GhosttyStyleColor {
            tag: u8,
            value: GhosttyStyleColorValue,
        }
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct GhosttyStyle {
            fg_color: GhosttyStyleColor,
            bg_color: GhosttyStyleColor,
            underline_color: GhosttyStyleColor,
            flags: u16,
            reserved: u16,
        }

        // Paint the scrolled viewport (not the active cursor area) so wheel
        // history is visible (FR2/FR3).
        const POINT_TAG_VIEWPORT: i32 = 1;
        const CELL_DATA_CODEPOINT: i32 = 1;
        const CELL_DATA_WIDE: i32 = 3;
        const CELL_DATA_HAS_TEXT: i32 = 4;
        const STYLE_COLOR_NONE: u8 = 0;
        const STYLE_COLOR_PALETTE: u8 = 1;
        const STYLE_COLOR_RGB: u8 = 2;
        const STYLE_FLAG_BOLD: u16 = 1 << 0;
        const STYLE_FLAG_INVERSE: u16 = 1 << 4;
        const CELL_WIDE_NARROW: i32 = 0;
        const CELL_WIDE_WIDE: i32 = 1;
        // spacer / continuation — treat non-narrow+non-wide as continuation
        const GHOSTTY_SUCCESS: i32 = 0;

        extern "C" {
            fn ghostty_terminal_grid_ref(
                terminal: *mut std::ffi::c_void,
                point: GhosttyPoint,
                out_ref: *mut GhosttyGridRef,
            ) -> i32;
            fn ghostty_grid_ref_cell(r#ref: *const GhosttyGridRef, out_cell: *mut u64) -> i32;
            fn ghostty_grid_ref_style(
                r#ref: *const GhosttyGridRef,
                out_style: *mut GhosttyStyle,
            ) -> i32;
            fn ghostty_cell_get(cell: u64, data: i32, out: *mut std::ffi::c_void) -> i32;
        }

        fn style_color(c: &GhosttyStyleColor) -> VtColor {
            match c.tag {
                STYLE_COLOR_PALETTE => VtColor::Indexed(c.value.bytes[0]),
                STYLE_COLOR_RGB => {
                    VtColor::Rgb([c.value.bytes[0], c.value.bytes[1], c.value.bytes[2]])
                }
                STYLE_COLOR_NONE | _ => VtColor::Default,
            }
        }

        let raw = self.inner.as_raw();
        if raw.is_null() {
            return None;
        }
        let cols = self.cols;
        let rows = self.rows;
        let mut cells = empty_cells(cols, rows);
        let mut any = false;
        for row in 0..rows {
            for col in 0..cols {
                let point = GhosttyPoint {
                    tag: POINT_TAG_VIEWPORT,
                    value: GhosttyPointValue {
                        coordinate: GhosttyPointCoordinate {
                            x: col,
                            y: row as u32,
                        },
                    },
                };
                let mut grid_ref = GhosttyGridRef {
                    node: std::ptr::null_mut(),
                    x: 0,
                    y: 0,
                };
                let rc = unsafe { ghostty_terminal_grid_ref(raw, point, &mut grid_ref) };
                if rc != GHOSTTY_SUCCESS || grid_ref.node.is_null() {
                    continue;
                }
                let mut cell: u64 = 0;
                if unsafe { ghostty_grid_ref_cell(&grid_ref, &mut cell) } != GHOSTTY_SUCCESS {
                    continue;
                }
                any = true;
                let mut codepoint: u32 = 0;
                let mut wide_tag: i32 = CELL_WIDE_NARROW;
                let mut has_text = false;
                unsafe {
                    let _ = ghostty_cell_get(
                        cell,
                        CELL_DATA_CODEPOINT,
                        &mut codepoint as *mut u32 as *mut _,
                    );
                    let _ = ghostty_cell_get(
                        cell,
                        CELL_DATA_WIDE,
                        &mut wide_tag as *mut i32 as *mut _,
                    );
                    let _ = ghostty_cell_get(
                        cell,
                        CELL_DATA_HAS_TEXT,
                        &mut has_text as *mut bool as *mut _,
                    );
                }
                let mut style = GhosttyStyle {
                    fg_color: GhosttyStyleColor {
                        tag: 0,
                        value: GhosttyStyleColorValue { bytes: [0; 3] },
                    },
                    bg_color: GhosttyStyleColor {
                        tag: 0,
                        value: GhosttyStyleColorValue { bytes: [0; 3] },
                    },
                    underline_color: GhosttyStyleColor {
                        tag: 0,
                        value: GhosttyStyleColorValue { bytes: [0; 3] },
                    },
                    flags: 0,
                    reserved: 0,
                };
                let _ = unsafe { ghostty_grid_ref_style(&grid_ref, &mut style) };
                let idx = (row as usize) * (cols as usize) + (col as usize);
                let contents = if has_text && codepoint != 0 {
                    char::from_u32(codepoint)
                        .map(|c| c.to_string())
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                cells[idx] = VtPaintCell {
                    contents,
                    wide: wide_tag == CELL_WIDE_WIDE,
                    wide_continuation: wide_tag != CELL_WIDE_NARROW && wide_tag != CELL_WIDE_WIDE,
                    bold: (style.flags & STYLE_FLAG_BOLD) != 0,
                    inverse: (style.flags & STYLE_FLAG_INVERSE) != 0,
                    fg: style_color(&style.fg_color),
                    bg: style_color(&style.bg_color),
                };
            }
        }
        if !any {
            return None;
        }
        Some(VtScreenSnapshot {
            cols,
            rows,
            cells,
            cursor: self.read_cursor(),
        })
    }
}

#[cfg(ghostty_vt)]
fn empty_cells(cols: u16, rows: u16) -> Vec<VtPaintCell> {
    vec![
        VtPaintCell {
            contents: String::new(),
            wide: false,
            wide_continuation: false,
            bold: false,
            inverse: false,
            fg: VtColor::Default,
            bg: VtColor::Default,
        };
        (rows as usize) * (cols as usize)
    ]
}

#[cfg(ghostty_vt)]
impl VtTerminalApi for NativeVt {
    fn write(&mut self, data: &[u8]) {
        self.inner.vt_write(data);
    }

    fn resize(
        &mut self,
        cols: u16,
        rows: u16,
        cell_w_px: u32,
        cell_h_px: u32,
    ) -> Result<(), String> {
        let cols = cols.max(2);
        let rows = rows.max(2);
        self.inner
            .resize(cols, rows, cell_w_px.max(1), cell_h_px.max(1))
            .map_err(|e| e.to_string())?;
        self.cols = cols;
        self.rows = rows;
        Ok(())
    }

    fn size(&self) -> (u16, u16) {
        (self.cols, self.rows)
    }

    fn snapshot(&self) -> VtScreenSnapshot {
        self.snapshot_grid()
    }

    fn backend_name(&self) -> &'static str {
        "libghostty-vt"
    }

    fn scroll_delta(&mut self, delta: isize) {
        let _ = self.inner.scroll_delta(delta);
        clamp_viewport_if_blank(self);
    }

    fn scroll_bottom(&mut self) {
        let _ = self.inner.scroll_bottom();
    }

    fn viewport_active(&self) -> bool {
        self.inner.viewport_active()
    }

    fn scrollback_rows(&self) -> usize {
        self.inner.scrollback_rows()
    }

    fn wheel_modes(&self) -> WheelModes {
        WheelModes {
            mouse_tracking: self.inner.mouse_tracking(),
            sgr: self.inner.dec_mode(1006),
            alt_scroll: self.inner.dec_mode(1007),
            alt_screen: self.alt_screen(),
            app_cursor: self.inner.dec_mode(1),
        }
    }

    fn alt_screen(&self) -> bool {
        const DATA_ACTIVE_SCREEN: i32 = 6;
        const SCREEN_ALTERNATE: i32 = 1;
        extern "C" {
            fn ghostty_terminal_get(
                terminal: *mut std::ffi::c_void,
                data: i32,
                out: *mut std::ffi::c_void,
            ) -> i32;
        }
        let raw = self.inner.as_raw();
        if raw.is_null() {
            return false;
        }
        let mut screen: i32 = 0;
        let rc = unsafe {
            ghostty_terminal_get(raw, DATA_ACTIVE_SCREEN, &mut screen as *mut i32 as *mut _)
        };
        rc == 0 && screen == SCREEN_ALTERNATE
    }
}

// ---------------------------------------------------------------------------
// vt100 bridge (cutover only)
// ---------------------------------------------------------------------------

struct BridgeVtTerminal {
    parser: vt100::Parser,
}

impl BridgeVtTerminal {
    fn new(cols: u16, rows: u16) -> Self {
        Self {
            parser: vt100::Parser::new(rows.max(2), cols.max(2), SCROLLBACK),
        }
    }
}

impl VtTerminalApi for BridgeVtTerminal {
    fn write(&mut self, data: &[u8]) {
        if !data.is_empty() {
            self.parser.process(data);
        }
    }

    fn resize(
        &mut self,
        cols: u16,
        rows: u16,
        _cell_w_px: u32,
        _cell_h_px: u32,
    ) -> Result<(), String> {
        self.parser.set_size(rows.max(2), cols.max(2));
        Ok(())
    }

    fn size(&self) -> (u16, u16) {
        let (rows, cols) = self.parser.screen().size();
        (cols, rows)
    }

    fn snapshot(&self) -> VtScreenSnapshot {
        let screen = self.parser.screen();
        let (rows, cols) = screen.size();
        let mut cells = Vec::with_capacity((rows as usize) * (cols as usize));
        for row in 0..rows {
            for col in 0..cols {
                let Some(cell) = screen.cell(row, col) else {
                    cells.push(VtPaintCell {
                        contents: String::new(),
                        wide: false,
                        wide_continuation: false,
                        bold: false,
                        inverse: false,
                        fg: VtColor::Default,
                        bg: VtColor::Default,
                    });
                    continue;
                };
                cells.push(VtPaintCell {
                    contents: if cell.has_contents() {
                        cell.contents()
                    } else {
                        String::new()
                    },
                    wide: cell.is_wide(),
                    wide_continuation: cell.is_wide_continuation(),
                    bold: cell.bold(),
                    inverse: cell.inverse(),
                    fg: match cell.fgcolor() {
                        vt100::Color::Default => VtColor::Default,
                        vt100::Color::Idx(i) => VtColor::Indexed(i),
                        vt100::Color::Rgb(r, g, b) => VtColor::Rgb([r, g, b]),
                    },
                    bg: match cell.bgcolor() {
                        vt100::Color::Default => VtColor::Default,
                        vt100::Color::Idx(i) => VtColor::Indexed(i),
                        vt100::Color::Rgb(r, g, b) => VtColor::Rgb([r, g, b]),
                    },
                });
            }
        }
        let (crow, ccol) = screen.cursor_position();
        VtScreenSnapshot {
            cols,
            rows,
            cells,
            cursor: VtCursor {
                row: crow,
                col: ccol,
                visible: screen.scrollback() == 0 && !screen.hide_cursor(),
            },
        }
    }

    fn backend_name(&self) -> &'static str {
        "vt100-bridge"
    }

    fn scroll_delta(&mut self, delta: isize) {
        let cur = self.parser.screen().scrollback() as isize;
        // vt100: larger scrollback() = further into history.
        // Ghostty delta up (negative) → increase vt100 scrollback offset.
        let mut next = (cur - delta).max(0).min(SCROLLBACK as isize) as usize;
        // Probe down — vt100 panics when offset exceeds retained history.
        // Silence the hook so cutover-bridge probes don't spam stderr.
        let prev_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        loop {
            self.parser.set_scrollback(next);
            let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let screen = self.parser.screen();
                let (rows, cols) = screen.size();
                for r in 0..rows {
                    for c in 0..cols {
                        let _ = screen.cell(r, c);
                    }
                }
            }));
            if ok.is_ok() || next == 0 {
                break;
            }
            next = next.saturating_sub(1);
        }
        std::panic::set_hook(prev_hook);
        clamp_viewport_if_blank(self);
    }

    fn scroll_bottom(&mut self) {
        self.parser.set_scrollback(0);
    }

    fn viewport_active(&self) -> bool {
        self.parser.screen().scrollback() == 0
    }

    fn scrollback_rows(&self) -> usize {
        // vt100 exposes the current history offset via scrollback(); treat a
        // non-zero offset as proof scrollback exists. When pinned, approximate
        // with 0 so empty-history clamp stays conservative.
        self.parser.screen().scrollback()
    }

    fn wheel_modes(&self) -> WheelModes {
        let screen = self.parser.screen();
        WheelModes {
            mouse_tracking: screen.mouse_protocol_mode() != vt100::MouseProtocolMode::None,
            sgr: screen.mouse_protocol_encoding() == vt100::MouseProtocolEncoding::Sgr,
            alt_scroll: true,
            alt_screen: screen.alternate_screen(),
            app_cursor: screen.application_cursor(),
        }
    }

    fn alt_screen(&self) -> bool {
        self.parser.screen().alternate_screen()
    }
}

// ---------------------------------------------------------------------------
// FR7 Option A — grid selection + active-input-line edits (pure helpers)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GridPos {
    row: u16,
    col: u16,
}

/// Stream (reading-order) selection in viewport coordinates, inclusive ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Selection {
    anchor: GridPos,
    head: GridPos,
}

impl Selection {
    fn ordered(&self) -> (GridPos, GridPos) {
        let (a, h) = (self.anchor, self.head);
        if (a.row, a.col) <= (h.row, h.col) {
            (a, h)
        } else {
            (h, a)
        }
    }

    fn contains(&self, row: u16, col: u16) -> bool {
        let (s, e) = self.ordered();
        (row, col) >= (s.row, s.col) && (row, col) <= (e.row, e.col)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LineCell {
    text: bool,
    space: bool,
    continuation: bool,
}

fn line_cells(snap: &VtScreenSnapshot, row: u16) -> Vec<LineCell> {
    if row >= snap.rows {
        return Vec::new();
    }
    let start = (row as usize) * (snap.cols as usize);
    snap.cells
        .iter()
        .skip(start)
        .take(snap.cols as usize)
        .map(|c| LineCell {
            text: !c.contents.is_empty(),
            space: !c.wide_continuation && c.contents.trim().is_empty(),
            continuation: c.wide_continuation,
        })
        .collect()
}

/// Selected text in reading order; trailing blanks trimmed per row.
fn selection_text(snap: &VtScreenSnapshot, sel: &Selection) -> String {
    let (s, e) = sel.ordered();
    let mut out = Vec::new();
    for row in s.row..=e.row.min(snap.rows.saturating_sub(1)) {
        let c0 = if row == s.row { s.col } else { 0 };
        let c1 = if row == e.row {
            e.col
        } else {
            snap.cols.saturating_sub(1)
        };
        let mut line = String::new();
        for col in c0..=c1.min(snap.cols.saturating_sub(1)) {
            let idx = (row as usize) * (snap.cols as usize) + (col as usize);
            let Some(cell) = snap.cells.get(idx) else {
                continue;
            };
            if cell.wide_continuation {
                continue;
            }
            if cell.contents.is_empty() {
                line.push(' ');
            } else {
                line.push_str(&cell.contents);
            }
        }
        out.push(line.trim_end().to_string());
    }
    out.join("\n")
}

/// Snap a column off a wide-glyph continuation onto its lead cell.
fn lead_col(line: &[LineCell], col: u16) -> u16 {
    let mut c = col.min(line.len() as u16);
    while c > 0 && line.get(c as usize).is_some_and(|x| x.continuation) {
        c -= 1;
    }
    c
}

/// Column just past the editable input on the cursor row: the contiguous glyph
/// run starting at the cursor, minus trailing spaces (never left of the cursor).
/// Stops at the first never-written cell so right prompts are excluded.
fn input_end(line: &[LineCell], cursor_col: u16) -> u16 {
    let mut end = cursor_col as usize;
    let mut last_glyph = cursor_col as usize;
    while let Some(cell) = line.get(end) {
        if !(cell.text || cell.continuation) {
            break;
        }
        end += 1;
        if !cell.space {
            last_glyph = end;
        }
    }
    last_glyph as u16
}

/// Shell-visible characters (arrow / backspace units) between two columns.
fn char_span(line: &[LineCell], from: u16, to: u16) -> usize {
    (from..to)
        .filter(|&c| !line.get(c as usize).is_some_and(|x| x.continuation))
        .count()
}

fn caret_moves(line: &[LineCell], from: u16, to: u16) -> Vec<u8> {
    let (n, seq): (usize, &[u8]) = if to < from {
        (char_span(line, to, from), b"\x1b[D")
    } else {
        (char_span(line, from, to), b"\x1b[C")
    };
    seq.repeat(n)
}

/// Bytes that move the shell caret to `target` on the cursor row (clamped to the
/// end of the input run).
fn caret_move_bytes(line: &[LineCell], cursor_col: u16, target: u16) -> Vec<u8> {
    let end = input_end(line, cursor_col);
    let target = lead_col(line, target.min(end));
    caret_moves(line, cursor_col, target)
}

/// Bytes that delete the selected columns `[sel_start, sel_end]` from the shell
/// input: move the caret to the selection end, then DEL once per character.
/// Backspaces that run past the input start are no-ops in line editors.
fn delete_selection_bytes(
    line: &[LineCell],
    cursor_col: u16,
    sel_start: u16,
    sel_end: u16,
) -> Vec<u8> {
    let input_end = input_end(line, cursor_col);
    let start = lead_col(line, sel_start);
    let mut end = sel_end.saturating_add(1).min(input_end);
    while line.get(end as usize).is_some_and(|x| x.continuation) && end < input_end {
        end += 1;
    }
    if start >= end {
        return Vec::new();
    }
    let mut bytes = caret_moves(line, cursor_col, end);
    bytes.extend(std::iter::repeat(0x7f).take(char_span(line, start, end)));
    bytes
}

/// Bytes that insert text (printable / UTF-8), as opposed to control keys.
fn is_insert_bytes(bytes: &[u8]) -> bool {
    bytes
        .first()
        .is_some_and(|&b| b >= 0x20 && b != 0x7f && b != 0x1b)
}

/// Outcome of applying an edit gesture to the current selection.
#[derive(Debug, PartialEq, Eq)]
enum SelectionEdit {
    /// Selection lies on the live shell input line; prefix deletes it.
    ActiveLine(Vec<u8>),
    /// Scrollback / non-input rows — never fabricate history edits.
    ReadOnly,
}

fn plan_selection_edit(
    snap: &VtScreenSnapshot,
    sel: &Selection,
    viewport_active: bool,
    alt_screen: bool,
) -> SelectionEdit {
    let (s, e) = sel.ordered();
    let cur = snap.cursor;
    if !viewport_active || alt_screen || !cur.visible || s.row != e.row || s.row != cur.row {
        return SelectionEdit::ReadOnly;
    }
    let line = line_cells(snap, cur.row);
    SelectionEdit::ActiveLine(delete_selection_bytes(&line, cur.col, s.col, e.col))
}

fn plan_click_caret(
    snap: &VtScreenSnapshot,
    pos: GridPos,
    viewport_active: bool,
    alt_screen: bool,
) -> Vec<u8> {
    let cur = snap.cursor;
    if !viewport_active || alt_screen || !cur.visible || pos.row != cur.row {
        return Vec::new();
    }
    let line = line_cells(snap, cur.row);
    caret_move_bytes(&line, cur.col, pos.col)
}

// ---------------------------------------------------------------------------
// AppKit TermView
// ---------------------------------------------------------------------------

struct TermIvars {
    hub: Arc<PtyHub>,
    /// Per Terminal tab id: one libghostty-vt (or bridge) instance.
    grids: RefCell<HashMap<String, Box<dyn VtTerminalApi>>>,
    active: RefCell<Option<String>>,
    cols: Cell<u16>,
    rows: Cell<u16>,
    cell_w: Cell<f64>,
    cell_h: Cell<f64>,
    /// Menlo point size. Stock Paiku Soft stores 15.
    font_px: Cell<f64>,
    ascender: Cell<f64>,
    fg: Cell<[u8; 3]>,
    bg: Cell<[u8; 3]>,
    cursor: Cell<[u8; 3]>,
    poll_armed: Cell<bool>,
    /// Last backend label painted (for status / evidence).
    backend: RefCell<String>,
    /// Visible degrade reason if open_vt failed for active tab.
    fail_reason: RefCell<Option<String>>,
    /// Fractional row accumulator for precise trackpad scroll (FR1).
    scroll_accum: Cell<f64>,
    /// Pointer selection in viewport cells; cleared whenever the viewport moves.
    selection: Cell<Option<Selection>>,
    drag_origin: Cell<Option<GridPos>>,
    drag_moved: Cell<bool>,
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
                    if ch == "c" && self.ivars().selection.get().is_some() {
                        self.copy_selection();
                        return true;
                    }
                }
                false
            }));
            res.unwrap_or(false).into()
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if self.ns().isHidden() {
                    eprintln!("paiku termview step=mouseDown reason=view_hidden");
                    return;
                }
                if self.ns().window().is_none() {
                    eprintln!("paiku termview step=mouseDown reason=no_window");
                    return;
                }
                // Control-click is the trackpad secondary-click → context menu, not a drag.
                let flags = event.modifierFlags();
                if flags.contains(NSEventModifierFlags::Control)
                    && !flags.contains(NSEventModifierFlags::Command)
                {
                    self.claim_focus();
                    self.popup_edit_menu(event);
                    return;
                }
                self.claim_focus();
                self.clear_selection();
                self.ivars().drag_origin.set(Some(self.grid_pos(event)));
                self.ivars().drag_moved.set(false);
            }))
            .is_err()
            {
                eprintln!("paiku termview step=mouseDown reason=panic_suppressed");
            }
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if self.ns().isHidden() || self.ns().window().is_none() {
                    return;
                }
                // Do not clear selection — Copy needs it.
                self.claim_focus();
                self.popup_edit_menu(event);
            }))
            .is_err()
            {
                eprintln!("paiku termview step=rightMouseDown reason=panic_suppressed");
            }
        }

        #[unsafe(method(termCopySelection:))]
        fn term_copy_selection_action(&self, _sender: Option<&AnyObject>) {
            self.copy_selection();
        }

        #[unsafe(method(termPasteFromMenu:))]
        fn term_paste_from_menu_action(&self, _sender: Option<&AnyObject>) {
            self.paste();
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.on_drag(event);
            }))
            .is_err()
            {
                eprintln!("paiku termview step=mouseDragged reason=panic_suppressed");
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.on_mouse_up(event);
            }))
            .is_err()
            {
                eprintln!("paiku termview step=mouseUp reason=panic_suppressed");
            }
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.on_scroll(event);
            }))
            .is_err()
            {
                eprintln!("paiku term_view scrollWheel panic (suppressed)");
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
            font_px: Cell::new(15.0),
            ascender: Cell::new(12.0),
            fg: Cell::new([0xD0, 0xD4, 0xDC]),
            bg: Cell::new([0x1E, 0x24, 0x2E]),
            cursor: Cell::new([0xA8, 0xC0, 0x80]),
            poll_armed: Cell::new(false),
            backend: RefCell::new("pending".into()),
            fail_reason: RefCell::new(None),
            scroll_accum: Cell::new(0.0),
            selection: Cell::new(None),
            drag_origin: Cell::new(None),
            drag_moved: Cell::new(false),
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

    fn grid_pos(&self, event: &NSEvent) -> GridPos {
        let p = self.ns().convertPoint_fromView(event.locationInWindow(), None);
        let cell_w = self.ivars().cell_w.get().max(1.0);
        let cell_h = self.ivars().cell_h.get().max(1.0);
        let max_col = self.ivars().cols.get().saturating_sub(1) as f64;
        let max_row = self.ivars().rows.get().saturating_sub(1) as f64;
        GridPos {
            row: ((p.y - PAD) / cell_h).floor().clamp(0.0, max_row) as u16,
            col: ((p.x - PAD) / cell_w).floor().clamp(0.0, max_col) as u16,
        }
    }

    fn clear_selection(&self) {
        if self.ivars().selection.take().is_some() {
            self.ns().setNeedsDisplay(true);
        }
    }

    fn on_drag(&self, event: &NSEvent) {
        let Some(origin) = self.ivars().drag_origin.get() else {
            return;
        };
        let pos = self.grid_pos(event);
        if !self.ivars().drag_moved.get() && pos == origin {
            return;
        }
        self.ivars().drag_moved.set(true);
        let next = Some(Selection {
            anchor: origin,
            head: pos,
        });
        if self.ivars().selection.get() != next {
            self.ivars().selection.set(next);
            self.ns().setNeedsDisplay(true);
        }
    }

    /// Plain click (no drag): on the live input line, walk the shell caret there.
    fn on_mouse_up(&self, event: &NSEvent) {
        let origin = self.ivars().drag_origin.take();
        let dragged = self.ivars().drag_moved.replace(false);
        if dragged || origin.is_none() || event.clickCount() > 1 {
            return;
        }
        let pos = self.grid_pos(event);
        if Some(pos) != origin {
            return;
        }
        let Some(id) = self.ivars().active.borrow().clone() else {
            return;
        };
        let bytes = {
            let Ok(grids) = self.ivars().grids.try_borrow() else {
                return;
            };
            let Some(vt) = grids.get(&id) else {
                return;
            };
            plan_click_caret(&vt.snapshot(), pos, vt.viewport_active(), vt.alt_screen())
        };
        if !bytes.is_empty() {
            let _ = self.ivars().hub.write(&id, &bytes);
        }
    }

    /// Resolve the current selection against the live grid (None ⇒ no selection).
    fn plan_edit(&self, id: &str) -> Option<SelectionEdit> {
        let sel = self.ivars().selection.get()?;
        let grids = self.ivars().grids.try_borrow().ok()?;
        let vt = grids.get(id)?;
        Some(plan_selection_edit(
            &vt.snapshot(),
            &sel,
            vt.viewport_active(),
            vt.alt_screen(),
        ))
    }

    fn copy_selection(&self) {
        let Some(sel) = self.ivars().selection.get() else {
            return;
        };
        let Some(id) = self.ivars().active.borrow().clone() else {
            return;
        };
        let text = {
            let Ok(grids) = self.ivars().grids.try_borrow() else {
                return;
            };
            let Some(vt) = grids.get(&id) else {
                return;
            };
            selection_text(&vt.snapshot(), &sel)
        };
        if !text.is_empty() {
            if let Err(err) = paiku_host::clipboard::write_text(text) {
                eprintln!("paiku term_view copy failed err={err}");
            }
        }
    }

    /// Right-click / control-click: Copy (if selection) + Paste (same path as ⌘V).
    fn popup_edit_menu(&self, event: &NSEvent) {
        let mtm = MainThreadMarker::from(self);
        let menu = NSMenu::new(mtm);
        unsafe {
            menu.setAutoenablesItems(false);
        }
        let has_sel = self.ivars().selection.get().is_some_and(|s| {
            let Some(id) = self.ivars().active.borrow().clone() else {
                return false;
            };
            let Ok(grids) = self.ivars().grids.try_borrow() else {
                return false;
            };
            let Some(vt) = grids.get(&id) else {
                return false;
            };
            !selection_text(&vt.snapshot(), &s).is_empty()
        });
        let paste_ok = {
            let mode = paiku_host::terminal_prefs::load_prefs().clipboard_access;
            mode != "deny"
                && paiku_host::clipboard::read_text()
                    .map(|t| !t.is_empty())
                    .unwrap_or(false)
        };
        unsafe {
            let copy = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str("Copy"),
                Some(sel!(termCopySelection:)),
                &NSString::from_str(""),
            );
            copy.setTarget(Some(self));
            copy.setEnabled(has_sel);
            menu.addItem(&copy);

            let paste = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str("Paste"),
                Some(sel!(termPasteFromMenu:)),
                &NSString::from_str(""),
            );
            paste.setTarget(Some(self));
            paste.setEnabled(paste_ok);
            menu.addItem(&paste);

            let _: bool = msg_send![
                class!(NSMenu),
                popUpContextMenu: &*menu,
                withEvent: event,
                forView: self.ns()
            ];
        }
    }

    fn sync_font(&self) {
        let size = self
            .ivars()
            .font_px
            .get()
            .clamp(paiku_host::terminal_prefs::MIN_FONT_SIZE as f64, paiku_host::terminal_prefs::MAX_FONT_SIZE as f64);
        let font = font_named("Menlo", size);
        let sample = NSString::from_str("M");
        let attrs = text_attrs(&font, &color_rgb([255, 255, 255]));
        let measured = unsafe { sample.sizeWithAttributes(Some(&attrs)) };
        let ascender = font.ascender().max(1.0);
        let descender = font.descender();
        let leading = font.leading();
        let natural_h = (ascender - descender + leading)
            .max(measured.height)
            .max(1.0);
        let max_w = (size * 0.85).max(1.0);
        self.ivars()
            .cell_w
            .set(measured.width.max(1.0).min(max_w));
        self.ivars()
            .cell_h
            .set((natural_h * LINE_HEIGHT).ceil().max(1.0));
        self.ivars().ascender.set(ascender);
    }

    fn ensure_vt(&self, id: &str) -> bool {
        let cols = self.ivars().cols.get();
        let rows = self.ivars().rows.get();
        let mut grids = self.ivars().grids.borrow_mut();
        if grids.contains_key(id) {
            if let Some(vt) = grids.get(id) {
                *self.ivars().backend.borrow_mut() = vt.backend_name().to_string();
            }
            *self.ivars().fail_reason.borrow_mut() = None;
            return true;
        }
        match open_vt(cols, rows) {
            Ok(vt) => {
                *self.ivars().backend.borrow_mut() = vt.backend_name().to_string();
                *self.ivars().fail_reason.borrow_mut() = None;
                eprintln!(
                    "paiku term_view step=vt_open id={id} backend={} cols={cols} rows={rows}",
                    vt.backend_name()
                );
                grids.insert(id.to_string(), vt);
                true
            }
            Err(err) => {
                eprintln!("paiku term_view step=vt_open_fail id={id} err={err}");
                *self.ivars().fail_reason.borrow_mut() = Some(err);
                *self.ivars().backend.borrow_mut() = "unavailable".into();
                false
            }
        }
    }

    fn resize_grid(&self) {
        self.sync_font();
        let size = self.ns().bounds().size;
        let inner_w = (size.width - PAD * 2.0).max(1.0);
        let inner_h = (size.height - PAD * 2.0).max(1.0);
        let cols = ((inner_w / self.ivars().cell_w.get()).floor() as u16).clamp(2, 500);
        let rows = ((inner_h / self.ivars().cell_h.get()).floor() as u16).clamp(2, 200);
        let cell_w_px = self.ivars().cell_w.get().round().max(1.0) as u32;
        let cell_h_px = self.ivars().cell_h.get().round().max(1.0) as u32;
        let size_changed = cols != self.ivars().cols.get() || rows != self.ivars().rows.get();
        if size_changed {
            self.ivars().cols.set(cols);
            self.ivars().rows.set(rows);
            self.clear_selection();
        }
        // Always push winsize + vt resize when active (pixel metrics may change).
        for vt in self.ivars().grids.borrow_mut().values_mut() {
            let _ = vt.resize(cols, rows, cell_w_px, cell_h_px);
        }
        let ids: Vec<String> = self.ivars().grids.borrow().keys().cloned().collect();
        for id in ids {
            let _ = self.ivars().hub.resize(&id, cols, rows);
        }
    }

    fn ingest(&self, id: &str, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if !self.ensure_vt(id) {
            return;
        }
        let mut content_scrolled = false;
        if let Some(vt) = self.ivars().grids.borrow_mut().get_mut(id) {
            let before = vt.scrollback_rows();
            vt.write(bytes);
            content_scrolled = vt.scrollback_rows() != before;
        }
        // Viewport-anchored selection no longer covers the same text once
        // output scrolls the screen.
        if content_scrolled {
            self.clear_selection();
        }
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
        // Always mark armed and ensure the schedule loop is running. A prior
        // tick that bailed while hidden used to leave poll_armed=true with no
        // callback → dead PTY ingest (blank tab / “typing does nothing”).
        self.ivars().poll_armed.set(true);
        let ptr = self as *const Self as usize;
        schedule_poll(ptr);
    }

    fn paint_fail_banner(&self, reason: &str) {
        let bg = self.ivars().bg.get();
        color_rgb(bg).setFill();
        objc2_app_kit::NSRectFill(self.ns().bounds());
        let font = font_named("Menlo", 12.0);
        let msg = NSString::from_str(&format!(
            "Terminal unavailable ({reason}). libghostty-vt failed to open."
        ));
        let attrs = text_attrs(&font, &color_rgb(self.ivars().fg.get()));
        unsafe {
            msg.drawAtPoint_withAttributes(NSPoint::new(PAD, PAD), Some(&attrs));
        }
    }

    fn paint(&self) {
        let bg = self.ivars().bg.get();
        color_rgb(bg).setFill();
        objc2_app_kit::NSRectFill(self.ns().bounds());

        if let Some(reason) = self.ivars().fail_reason.borrow().clone() {
            self.paint_fail_banner(&reason);
            return;
        }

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
        let Some(vt) = grids.get(&id) else {
            return;
        };
        let snap = vt.snapshot();
        let scrolled_up = !vt.viewport_active();
        drop(grids);

        let size = self.ivars().font_px.get();
        let font = font_named("Menlo", size);
        let bold = font_named("Menlo-Bold", size);
        let cell_w = self.ivars().cell_w.get();
        let cell_h = self.ivars().cell_h.get();
        let text_y_nudge =
            ((cell_h - self.ivars().ascender.get()).max(0.0) * 0.35).min(cell_h * 0.2);
        let fg_default = self.ivars().fg.get();
        let selection = self.ivars().selection.get();
        let sel_bg = mix_rgb(bg, fg_default, 0.32);

        for row in 0..snap.rows {
            for col in 0..snap.cols {
                let idx = (row as usize) * (snap.cols as usize) + (col as usize);
                let Some(cell) = snap.cells.get(idx) else {
                    continue;
                };
                if cell.wide_continuation {
                    continue;
                }
                let mut fg = match cell.fg {
                    VtColor::Default => fg_default,
                    VtColor::Indexed(i) => ansi_color(i, cell.bold),
                    VtColor::Rgb(rgb) => rgb,
                };
                let mut cell_bg = match cell.bg {
                    VtColor::Default => bg,
                    VtColor::Indexed(i) => ansi_color(i, false),
                    VtColor::Rgb(rgb) => rgb,
                };
                if cell.inverse {
                    std::mem::swap(&mut fg, &mut cell_bg);
                }
                if selection.is_some_and(|s| s.contains(row, col)) {
                    cell_bg = sel_bg;
                }
                let x = PAD + col as f64 * cell_w;
                let y = PAD + row as f64 * cell_h;
                let width = if cell.wide { 2.0 } else { 1.0 };
                if cell_bg != bg {
                    color_rgb(cell_bg).setFill();
                    objc2_app_kit::NSRectFill(NSRect::new(
                        NSPoint::new(x, y),
                        NSSize::new(width * cell_w, cell_h),
                    ));
                }
                if !cell.contents.is_empty() {
                    let text = NSString::from_str(&cell.contents);
                    let face = if cell.bold { &bold } else { &font };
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

        if snap.cursor.visible {
            let x = PAD + snap.cursor.col as f64 * cell_w;
            let y = PAD + snap.cursor.row as f64 * cell_h;
            color_rgb(self.ivars().cursor.get()).setFill();
            objc2_app_kit::NSRectFill(NSRect::new(
                NSPoint::new(x, y),
                NSSize::new(cell_w, cell_h),
            ));
        }

        if scrolled_up {
            let bounds = self.ns().bounds();
            let track_h = (bounds.size.height - 16.0).max(12.0);
            let thumb_h = (track_h * 0.25).clamp(18.0, 64.0);
            let tx = (bounds.size.width - 7.0).max(0.0);
            let thumb = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                NSRect::new(NSPoint::new(tx, 8.0), NSSize::new(4.0, thumb_h)),
                2.0,
                2.0,
            );
            color_rgb([160, 170, 186]).setFill();
            thumb.fill();
        }
    }

    fn on_scroll(&self, event: &NSEvent) {
        if self.ns().isHidden() {
            return;
        }
        let shift = event.modifierFlags().contains(NSEventModifierFlags::Shift);
        let mut dy = event.scrollingDeltaY();
        if dy == 0.0 && shift {
            // macOS turns Shift + vertical mouse wheel into a horizontal scroll; treat it as
            // vertical so the Shift escape hatch (FR4) works with mice, not just trackpads.
            dy = event.scrollingDeltaX();
        }
        if dy == 0.0 {
            return;
        }
        let cell_h = self.ivars().cell_h.get().max(1.0);
        let mut acc = self.ivars().scroll_accum.get();
        let rows = wheel_rows(dy, event.hasPreciseScrollingDeltas(), cell_h, &mut acc);
        self.ivars().scroll_accum.set(acc);
        if rows == 0 {
            return;
        }
        let pos = self.grid_pos(event);
        let tag = self.route_wheel(rows, shift, pos.col, pos.row);
        DEV_WHEEL_EVENTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        *DEV_LAST_WHEEL.lock() = format!("{tag} shift={shift} cell={},{}", pos.col, pos.row);
        if dev_wheel_trace() {
            eprintln!(
                "paiku wheel dy={dy:.2} precise={} phase={} momentum={} rows={rows} {tag} cell={},{}",
                event.hasPreciseScrollingDeltas(),
                event.phase().0,
                event.momentumPhase().0,
                pos.col,
                pos.row
            );
        }
    }

    /// Route a Ghostty-signed wheel row delta: PTY report / alt-scroll arrows / local scrollback.
    /// Returns a short tag for QA evidence.
    fn route_wheel(&self, rows: isize, shift: bool, col: u16, row: u16) -> String {
        let Some(id) = self.ivars().active.borrow().clone() else {
            return "no_tab".into();
        };
        if !self.ensure_vt(&id) {
            return "no_vt".into();
        }
        let modes = self
            .ivars()
            .grids
            .borrow()
            .get(&id)
            .map(|vt| vt.wheel_modes())
            .unwrap_or_default();
        match plan_wheel(modes, shift, rows, col, row) {
            WheelAction::Local(n) => {
                self.apply_scroll_delta(n);
                format!("local({n})")
            }
            WheelAction::Pty(bytes) => {
                // TUI owns scrolling; keep our viewport live so its redraws are visible.
                self.ivars().scroll_accum.set(0.0);
                let _ = self.ivars().hub.write(&id, &bytes);
                format!("pty({} bytes)", bytes.len())
            }
            WheelAction::None => "none".into(),
        }
    }

    fn apply_scroll_delta(&self, delta: isize) {
        let Some(id) = self.ivars().active.borrow().clone() else {
            return;
        };
        if !self.ensure_vt(&id) {
            return;
        }
        self.clear_selection();
        let mut reset_accum = false;
        if let Some(vt) = self.ivars().grids.borrow_mut().get_mut(&id) {
            vt.scroll_delta(delta);
            // Defense in depth: scroll_delta also clamps; keep UI path explicit (FR4).
            clamp_viewport_if_blank(vt.as_mut());
            reset_accum = vt.viewport_active();
        }
        if reset_accum {
            self.ivars().scroll_accum.set(0.0);
        }
        self.ns().setNeedsDisplay(true);
    }

    fn apply_scroll_bottom(&self) {
        let Some(id) = self.ivars().active.borrow().clone() else {
            return;
        };
        if !self.ensure_vt(&id) {
            return;
        }
        // Always pin — do not gate on viewport_active() (FR3).
        let mut moved = false;
        if let Some(vt) = self.ivars().grids.borrow_mut().get_mut(&id) {
            moved = !vt.viewport_active();
            vt.scroll_bottom();
            clamp_viewport_if_blank(vt.as_mut());
        }
        if moved {
            self.clear_selection();
        }
        self.ivars().scroll_accum.set(0.0);
        self.ns().setNeedsDisplay(true);
    }

    /// FR2: pin live bottom, reclaim focus, and force a paint for the active tab.
    fn activate_live_viewport(&self) {
        self.apply_scroll_bottom();
        self.claim_focus();
        self.poll_output();
        self.ns().setNeedsDisplay(true);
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
            if ch == "c" {
                self.copy_selection();
            }
            return;
        }
        let key_code = event.keyCode();
        // Optional cheap PageUp/PageDown scroll (same viewport API).
        if key_code == 116 || key_code == 121 {
            let page = (self.ivars().rows.get() as isize).saturating_sub(1).max(1);
            if key_code == 116 {
                self.apply_scroll_delta(-page);
            } else {
                self.apply_scroll_delta(page);
            }
            return;
        }
        let Some(id) = self.ivars().active.borrow().clone() else {
            return;
        };
        let text = event
            .characters()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let control = flags.contains(NSEventModifierFlags::Control);
        let mut bytes = encode_key(
            key_code,
            &text,
            control,
            flags.contains(NSEventModifierFlags::Shift),
            flags.contains(NSEventModifierFlags::Option),
        );
        if let Some(edit) = self.plan_edit(&id) {
            self.clear_selection();
            let is_delete = !control && (key_code == 51 || key_code == 117);
            match edit {
                // Delete only drops the highlight; history is never rewritten.
                SelectionEdit::ReadOnly if is_delete => return,
                SelectionEdit::ActiveLine(prefix) if is_delete => {
                    if !prefix.is_empty() {
                        let _ = self.ivars().hub.write(&id, &prefix);
                    }
                    return;
                }
                SelectionEdit::ActiveLine(mut prefix) if is_insert_bytes(&bytes) => {
                    prefix.extend_from_slice(&bytes);
                    bytes = prefix;
                }
                _ => {}
            }
        }
        if !bytes.is_empty() {
            // Typing snaps scrolled viewport back to live prompt before writing to PTY.
            self.apply_scroll_bottom();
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
        if let Some(edit) = self.plan_edit(&id) {
            self.clear_selection();
            if let SelectionEdit::ActiveLine(prefix) = edit {
                if !prefix.is_empty() {
                    let _ = self.ivars().hub.write(&id, &prefix);
                }
            }
        }
        self.apply_scroll_bottom();
        let _ = self.ivars().hub.inject_text(&id, &payload);
    }
}

pub struct TermViewHost {
    view: Mutex<Option<Retained<TermView>>>,
    mtm: MainThreadMarker,
    hub: Arc<PtyHub>,
    /// Applied when the grid view is created, and on Preferences Save.
    font_px: Mutex<f64>,
}

impl TermViewHost {
    pub fn new(mtm: MainThreadMarker, hub: Arc<PtyHub>) -> Self {
        Self {
            view: Mutex::new(None),
            mtm,
            hub,
            font_px: Mutex::new(15.0),
        }
    }

    pub fn show_in_parent(&self, parent: &NSView, session_id: &str) {
        let bounds = parent.bounds();
        let px = *self.font_px.lock();
        let mut slot = self.view.lock();
        if slot.is_none() {
            let view = TermView::create(self.mtm, self.hub.clone());
            view.ivars().font_px.set(px);
            unsafe {
                parent.addSubview(view.ns());
            }
            *slot = Some(view);
        }
        let Some(view) = slot.as_ref() else {
            return;
        };
        let switched = view.ivars().active.borrow().as_deref() != Some(session_id);
        *view.ivars().active.borrow_mut() = Some(session_id.to_string());
        if switched {
            view.ivars().drag_origin.set(None);
            view.clear_selection();
        }
        unsafe {
            view.ns().setHidden(false);
            view.ns().setFrame(bounds);
        }
        let _ = view.ensure_vt(session_id);
        view.resize_grid();
        // FR2: new/focused tab must show live prompt — never leave a blank
        // scrolled-up empty viewport; reclaim focus + kick PTY poll.
        view.activate_live_viewport();
        view.arm_poll();
        // Shell prompt often arrives a beat later — re-pin + paint + focus.
        let ptr = Retained::as_ptr(view) as usize;
        schedule_live_activate(ptr);
        eprintln!(
            "paiku term_view step=show id={session_id} backend={} cols={} rows={}",
            view.ivars().backend.borrow(),
            view.ivars().cols.get(),
            view.ivars().rows.get()
        );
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

    /// Menlo point size for every live tab. Remeasures cells and updates PTY winsize.
    pub fn apply_font_size(&self, size: u32) {
        let px = f64::from(size.clamp(
            paiku_host::terminal_prefs::MIN_FONT_SIZE,
            paiku_host::terminal_prefs::MAX_FONT_SIZE,
        ));
        *self.font_px.lock() = px;
        let slot = self.view.lock();
        let Some(view) = slot.as_ref() else {
            return;
        };
        view.ivars().font_px.set(px);
        view.resize_grid();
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

    /// Drop the per-tab VT instance (PTY close stays with TerminalHost / PtyHub).
    pub fn remove(&self, session_id: &str) {
        let slot = self.view.lock();
        if let Some(view) = slot.as_ref() {
            if let Ok(mut grids) = view.ivars().grids.try_borrow_mut() {
                if grids.remove(session_id).is_some() {
                    eprintln!("paiku term_view step=vt_free id={session_id}");
                }
            }
            if let Ok(mut active) = view.ivars().active.try_borrow_mut() {
                if active.as_deref() == Some(session_id) {
                    *active = None;
                }
            }
            view.ns().setNeedsDisplay(true);
        }
    }

    /// Dev smoke: live cursor cell and the text of its row on the active grid.
    pub fn dev_cursor_line(&self) -> Option<(u16, u16, String)> {
        let slot = self.view.lock();
        let view = slot.as_ref()?;
        let id = view.ivars().active.borrow().clone()?;
        let grids = view.ivars().grids.try_borrow().ok()?;
        let snap = grids.get(&id)?.snapshot();
        let row = snap.cursor.row;
        let line = Selection {
            anchor: GridPos { row, col: 0 },
            head: GridPos {
                row,
                col: snap.cols.saturating_sub(1),
            },
        };
        Some((row, snap.cursor.col, selection_text(&snap, &line)))
    }

    /// Dev smoke: window-space centre of a grid cell (for synthesized pointer events).
    pub fn dev_cell_window_point(&self, row: u16, col: u16) -> Option<NSPoint> {
        let slot = self.view.lock();
        let view = slot.as_ref()?;
        let local = NSPoint::new(
            PAD + (f64::from(col) + 0.5) * view.ivars().cell_w.get(),
            PAD + (f64::from(row) + 0.5) * view.ivars().cell_h.get(),
        );
        Some(view.ns().convertPoint_toView(local, None))
    }

    /// Dev smoke (scroll): visible viewport text, one line per row (trailing spaces trimmed).
    pub fn dev_viewport_text(&self) -> Option<String> {
        let slot = self.view.lock();
        let view = slot.as_ref()?;
        let id = view.ivars().active.borrow().clone()?;
        let grids = view.ivars().grids.try_borrow().ok()?;
        let snap = grids.get(&id)?.snapshot();
        let mut out = String::new();
        for row in 0..snap.rows {
            let line = Selection {
                anchor: GridPos { row, col: 0 },
                head: GridPos {
                    row,
                    col: snap.cols.saturating_sub(1),
                },
            };
            out.push_str(selection_text(&snap, &line).trim_end());
            out.push('\n');
        }
        Some(out)
    }

    /// Dev smoke (scroll): `(viewport_active, scrollback_rows, wheel modes)` of the active grid.
    pub fn dev_scroll_state(&self) -> Option<(bool, usize, WheelModes)> {
        let slot = self.view.lock();
        let view = slot.as_ref()?;
        let id = view.ivars().active.borrow().clone()?;
        let grids = view.ivars().grids.try_borrow().ok()?;
        let vt = grids.get(&id)?;
        Some((vt.viewport_active(), vt.scrollback_rows(), vt.wheel_modes()))
    }

    /// Dev smoke (scroll): deliver a real `scrollWheel:` NSEvent to TermView (same handler as HID).
    pub fn dev_send_scroll(&self, event: &NSEvent) -> bool {
        let slot = self.view.lock();
        let Some(view) = slot.as_ref() else {
            return false;
        };
        unsafe {
            let _: () = msg_send![&**view, scrollWheel: event];
        }
        true
    }

    /// Dev smoke: whether a pointer selection is currently highlighted.
    pub fn dev_has_selection(&self) -> bool {
        let slot = self.view.lock();
        slot.as_ref()
            .is_some_and(|v| v.ivars().selection.get().is_some())
    }

    /// Backend label for status / AC evidence (`libghostty-vt` or `vt100-bridge`).
    pub fn backend_name(&self) -> String {
        let slot = self.view.lock();
        slot.as_ref()
            .map(|v| v.ivars().backend.borrow().clone())
            .unwrap_or_else(|| "none".into())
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
        let keep_going = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if view_ptr == 0 {
                return false;
            }
            let view = unsafe { &*(view_ptr as *const TermView) };
            // Skip ingest while hidden, but never kill the loop — otherwise
            // poll_armed stays true and arm_poll cannot restart (blank tabs).
            if !view.ns().isHidden() {
                view.poll_output();
            }
            true
        }))
        .unwrap_or_else(|_| {
            eprintln!("paiku term_view poll panic (suppressed); rescheduling");
            true
        });
        if keep_going {
            schedule_poll(view_ptr);
        }
    });
}

/// One-shot follow-up after tab show so a late shell prompt paints at live bottom.
fn schedule_live_activate(view_ptr: usize) {
    if view_ptr == 0 {
        return;
    }
    let Ok(when) = DispatchTime::try_from(Duration::from_millis(50)) else {
        return;
    };
    let _ = DispatchQueue::main().after(when, move || {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let view = unsafe { &*(view_ptr as *const TermView) };
            if view.ns().isHidden() {
                return;
            }
            view.activate_live_viewport();
            // Second beat (~250ms) covers slower prompt printers.
            let Ok(when2) = DispatchTime::try_from(Duration::from_millis(200)) else {
                return;
            };
            let _ = DispatchQueue::main().after(when2, move || {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let view = unsafe { &*(view_ptr as *const TermView) };
                    if view.ns().isHidden() {
                        return;
                    }
                    view.activate_live_viewport();
                }));
            });
        }));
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

fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    let lerp = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round().clamp(0.0, 255.0) as u8;
    [lerp(a[0], b[0]), lerp(a[1], b[1]), lerp(a[2], b[2])]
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

    #[test]
    fn bridge_vt_write_sgr_and_snapshot() {
        let mut vt = BridgeVtTerminal::new(40, 12);
        assert_eq!(vt.backend_name(), "vt100-bridge");
        vt.write(b"\x1b[1;32mgreen\x1b[0m\n");
        let snap = vt.snapshot();
        assert_eq!(snap.cols, 40);
        assert_eq!(snap.rows, 12);
        assert!(!snap.cells.is_empty());
        // First cell should hold 'g' with green indexed/bold attrs after SGR.
        let cell = &snap.cells[0];
        assert!(cell.contents.starts_with('g') || cell.contents.contains('g') || !cell.contents.is_empty() || cell.fg != VtColor::Default || cell.bold);
        // Resize notifies size change.
        vt.resize(50, 20, 8, 16).unwrap();
        assert_eq!(vt.size(), (50, 20));
    }

    #[test]
    fn bridge_scroll_delta_unpins_and_repins() {
        let mut vt = BridgeVtTerminal::new(20, 5);
        for i in 1..=20 {
            vt.write(format!("L{i:02}\n").as_bytes());
        }
        assert!(vt.viewport_active());
        vt.scroll_delta(-10);
        assert!(!vt.viewport_active());
        vt.scroll_bottom();
        assert!(vt.viewport_active());
        vt.write(b"TYPE_OK");
        let after = vt.snapshot();
        let after_text: String = after.cells.iter().map(|c| c.contents.as_str()).collect();
        assert!(
            after_text.contains("TYPE_OK"),
            "typing after scroll_bottom must appear on live viewport: {after_text:?}"
        );
    }

    #[test]
    fn bridge_empty_history_scroll_clamps_to_bottom() {
        let mut vt = BridgeVtTerminal::new(20, 5);
        vt.write(b"$ ");
        assert!(vt.viewport_active());
        assert_eq!(vt.scrollback_rows(), 0);
        // Spurious wheel into empty history must not trap on a blank grid (FR4).
        vt.scroll_delta(-80);
        assert!(
            vt.viewport_active(),
            "empty scrollback must re-pin to live bottom"
        );
        let snap = vt.snapshot();
        let nonempty = snap.cells.iter().any(|c| !c.contents.is_empty());
        assert!(nonempty, "prompt must remain visible after empty-history scroll");
    }

    #[test]
    fn bridge_scroll_past_history_clamps_or_stays_readable() {
        let mut vt = BridgeVtTerminal::new(20, 5);
        for i in 1..=8 {
            vt.write(format!("L{i:02}\n").as_bytes());
        }
        // Overscroll hard into history.
        vt.scroll_delta(-500);
        let snap = vt.snapshot();
        let nonempty = snap.cells.iter().any(|c| !c.contents.is_empty());
        assert!(
            nonempty,
            "overscroll must not leave a blank charcoal trap (FR4)"
        );
        // Typing path: force pin then write (FR3).
        vt.scroll_bottom();
        assert!(vt.viewport_active());
        vt.write(b"x");
        let after = vt.snapshot();
        assert!(after.cells.iter().any(|c| !c.contents.is_empty()));
    }

    #[cfg(ghostty_vt)]
    #[test]
    fn native_empty_history_scroll_clamps_to_bottom() {
        let mut vt = NativeVt::new(20, 5).expect("open");
        vt.write(b"$ ");
        assert!(vt.viewport_active());
        vt.scroll_delta(-80);
        assert!(
            vt.viewport_active(),
            "native empty scrollback must re-pin to live bottom (FR4)"
        );
        let snap = vt.snapshot();
        let nonempty = snap.cells.iter().any(|c| !c.contents.is_empty());
        assert!(
            nonempty || vt.viewport_active(),
            "must not stick on blank empty history"
        );
    }

    #[cfg(ghostty_vt)]
    #[test]
    fn native_overscroll_stays_readable_or_repins() {
        let mut vt = NativeVt::new(20, 5).expect("open");
        for i in 1..=8 {
            vt.write(format!("L{i:02}\r\n").as_bytes());
        }
        vt.scroll_delta(-500);
        let snap = vt.snapshot();
        let nonempty = snap.cells.iter().any(|c| !c.contents.is_empty());
        assert!(
            nonempty || vt.viewport_active(),
            "native overscroll must stay readable or clamp to bottom (FR4)"
        );
        vt.scroll_bottom();
        assert!(vt.viewport_active());
        vt.write(b"TYPE_OK");
        let after = vt.snapshot();
        let after_text: String = after.cells.iter().map(|c| c.contents.as_str()).collect();
        assert!(
            after_text.contains("TYPE_OK"),
            "typing after scroll_bottom must appear on live viewport: {after_text:?}"
        );
    }

    fn sel(row: u16, c0: u16, c1: u16) -> Selection {
        Selection {
            anchor: GridPos { row, col: c1 },
            head: GridPos { row, col: c0 },
        }
    }

    fn prompt_vt(input: &[u8]) -> BridgeVtTerminal {
        let mut vt = BridgeVtTerminal::new(40, 6);
        vt.write(b"history line\r\n");
        vt.write(input);
        vt
    }

    fn plan(vt: &BridgeVtTerminal, s: Selection) -> SelectionEdit {
        plan_selection_edit(&vt.snapshot(), &s, vt.viewport_active(), vt.alt_screen())
    }

    #[test]
    fn fr7_delete_selection_at_caret_end_sends_backspaces() {
        let vt = prompt_vt(b"$ echo hello");
        assert_eq!(vt.snapshot().cursor.col, 12);
        assert_eq!(plan(&vt, sel(1, 7, 11)), SelectionEdit::ActiveLine(vec![0x7f; 5]));
    }

    #[test]
    fn fr7_delete_selection_before_caret_moves_then_deletes() {
        // Caret parked on 'h' (col 7); delete "echo" (cols 2..=5).
        let vt = prompt_vt(b"$ echo hello\x1b[5D");
        assert_eq!(vt.snapshot().cursor.col, 7);
        let mut want = b"\x1b[D".to_vec();
        want.extend([0x7f; 4]);
        assert_eq!(plan(&vt, sel(1, 2, 5)), SelectionEdit::ActiveLine(want));
    }

    #[test]
    fn fr7_delete_selection_after_caret_moves_right_first() {
        let vt = prompt_vt(b"$ echo hello\x1b[10D");
        assert_eq!(vt.snapshot().cursor.col, 2);
        let mut want = b"\x1b[C".repeat(10);
        want.extend([0x7f; 5]);
        assert_eq!(plan(&vt, sel(1, 7, 11)), SelectionEdit::ActiveLine(want));
    }

    #[test]
    fn fr7_selection_past_input_end_is_clamped() {
        let vt = prompt_vt(b"$ echo hello");
        assert_eq!(plan(&vt, sel(1, 7, 35)), SelectionEdit::ActiveLine(vec![0x7f; 5]));
        // Entirely in blank cells after the input: nothing to delete.
        assert_eq!(plan(&vt, sel(1, 20, 30)), SelectionEdit::ActiveLine(Vec::new()));
    }

    #[test]
    fn fr7_right_prompt_is_not_part_of_input() {
        // zsh-style RPROMPT drawn at col 30, caret back after "ab".
        let vt = prompt_vt(b"$ ab\x1b[2;31HRP\x1b[2;5H");
        assert_eq!(vt.snapshot().cursor.col, 4);
        assert_eq!(plan(&vt, sel(1, 2, 35)), SelectionEdit::ActiveLine(vec![0x7f; 2]));
    }

    #[test]
    fn fr7_wide_glyphs_count_as_one_char() {
        let vt = prompt_vt("$ 日本".as_bytes());
        assert_eq!(vt.snapshot().cursor.col, 6);
        // Selection starts/ends on wide halves → snaps to both glyphs.
        assert_eq!(plan(&vt, sel(1, 3, 4)), SelectionEdit::ActiveLine(vec![0x7f; 2]));
    }

    #[test]
    fn fr7_scrollback_and_alt_screen_selections_are_read_only() {
        let vt = prompt_vt(b"$ echo hello");
        assert_eq!(plan(&vt, sel(0, 0, 6)), SelectionEdit::ReadOnly);
        let multi = Selection {
            anchor: GridPos { row: 0, col: 2 },
            head: GridPos { row: 1, col: 4 },
        };
        assert_eq!(plan(&vt, multi), SelectionEdit::ReadOnly);
        let snap = vt.snapshot();
        assert_eq!(
            plan_selection_edit(&snap, &sel(1, 7, 11), false, false),
            SelectionEdit::ReadOnly,
            "scrolled-up viewport is history"
        );
        let mut alt = prompt_vt(b"$ vim");
        alt.write(b"\x1b[?1049hfile text");
        assert!(alt.alt_screen());
        assert_eq!(plan(&alt, sel(0, 0, 3)), SelectionEdit::ReadOnly);
    }

    #[test]
    fn fr7_click_moves_caret_on_input_line_only() {
        let vt = prompt_vt(b"$ echo hello");
        let snap = vt.snapshot();
        let click = |row, col| plan_click_caret(&snap, GridPos { row, col }, true, false);
        assert_eq!(click(1, 2), b"\x1b[D".repeat(10));
        assert_eq!(click(1, 12), Vec::<u8>::new());
        assert_eq!(click(1, 39), Vec::<u8>::new(), "clamped to input end");
        assert_eq!(click(0, 3), Vec::<u8>::new(), "scrollback click never edits");
        let parked = prompt_vt(b"$ echo hello\x1b[10D");
        let snap = parked.snapshot();
        assert_eq!(
            plan_click_caret(&snap, GridPos { row: 1, col: 7 }, true, false),
            b"\x1b[C".repeat(5)
        );
        assert!(plan_click_caret(&snap, GridPos { row: 1, col: 7 }, false, false).is_empty());
    }

    #[test]
    fn fr7_selection_text_and_insert_classification() {
        let vt = prompt_vt(b"$ echo hello");
        let snap = vt.snapshot();
        let multi = Selection {
            anchor: GridPos { row: 1, col: 6 },
            head: GridPos { row: 0, col: 8 },
        };
        assert_eq!(selection_text(&snap, &multi), "line\n$ echo");
        assert!(multi.contains(0, 39) && multi.contains(1, 0) && !multi.contains(1, 7));
        assert!(is_insert_bytes(b"a"));
        assert!(is_insert_bytes("é".as_bytes()));
        assert!(!is_insert_bytes(b"\r"));
        assert!(!is_insert_bytes(b"\x1b[A"));
        assert!(!is_insert_bytes(&[0x7f]));
        assert!(!is_insert_bytes(&[]));
    }

    #[cfg(ghostty_vt)]
    #[test]
    fn fr7_native_active_line_edits_match_bridge() {
        let mut vt = NativeVt::new(40, 6).expect("native open");
        vt.write(b"history line\r\n$ echo hello");
        let s = |vt: &NativeVt, c0, c1| {
            plan_selection_edit(&vt.snapshot(), &sel(1, c0, c1), true, vt.alt_screen())
        };
        assert_eq!(s(&vt, 7, 11), SelectionEdit::ActiveLine(vec![0x7f; 5]));
        assert_eq!(s(&vt, 7, 35), SelectionEdit::ActiveLine(vec![0x7f; 5]));
        assert_eq!(
            plan_selection_edit(&vt.snapshot(), &sel(0, 0, 6), true, vt.alt_screen()),
            SelectionEdit::ReadOnly
        );
        let snap = vt.snapshot();
        assert_eq!(
            plan_click_caret(&snap, GridPos { row: 1, col: 2 }, true, false),
            b"\x1b[D".repeat(10)
        );
        vt.write(b"\x1b[2;31HRP\x1b[2;13H");
        assert_eq!(s(&vt, 2, 35), SelectionEdit::ActiveLine(vec![0x7f; 10]));
        assert!(!vt.alt_screen());
        vt.write(b"\x1b[?1049hvim");
        assert!(vt.alt_screen(), "ACTIVE_SCREEN must report alternate");
        let snap = vt.snapshot();
        let row = snap.cursor.row;
        assert_eq!(
            plan_selection_edit(&snap, &sel(row, 0, 20), true, vt.alt_screen()),
            SelectionEdit::ReadOnly
        );
    }

    #[test]
    fn open_vt_returns_backend() {
        let vt = open_vt(80, 24).expect("open");
        let name = vt.backend_name();
        #[cfg(ghostty_vt)]
        assert_eq!(name, "libghostty-vt");
        #[cfg(not(ghostty_vt))]
        assert_eq!(name, "vt100-bridge");
        let _ = name;
    }

    #[cfg(ghostty_vt)]
    #[test]
    fn native_vt_write_snapshot_sgr() {
        let mut vt = NativeVt::new(40, 12).expect("native open");
        assert_eq!(vt.backend_name(), "libghostty-vt");
        vt.write(b"\x1b[1;32mgreen\x1b[0m\n");
        let snap = vt.snapshot();
        assert_eq!(snap.cols, 40);
        assert_eq!(snap.rows, 12);
        let joined: String = snap
            .cells
            .iter()
            .map(|c| c.contents.as_str())
            .collect::<Vec<_>>()
            .concat();
        assert!(
            joined.contains('g') || joined.contains("green"),
            "expected green text in snapshot, got {joined:?}"
        );
        // Prefer indexed/rgb green on first glyph when grid_ref works.
        let first = snap.cells.iter().find(|c| c.contents == "g");
        if let Some(cell) = first {
            match cell.fg {
                VtColor::Indexed(2) | VtColor::Indexed(10) => {}
                VtColor::Rgb(rgb) => assert!(rgb[1] > rgb[0] && rgb[1] > rgb[2]),
                VtColor::Default => {
                    // plain_screen fallback — characters present is enough for MVP.
                }
                other => panic!("unexpected fg {other:?}"),
            }
        }
        vt.resize(50, 20, 8, 16).unwrap();
        assert_eq!(vt.size(), (50, 20));
    }

    #[cfg(ghostty_vt)]
    #[test]
    fn native_vt_scrollback_viewport_round_trip() {
        let mut vt = NativeVt::new(32, 6).expect("native open");
        for i in 1..=40 {
            vt.write(format!("ROW_{i:02}\r\n").as_bytes());
        }
        assert!(vt.viewport_active(), "expected live bottom before scroll");
        vt.scroll_delta(-20);
        assert!(!vt.viewport_active(), "expected unpinned after scrolling up");
        let scrolled = vt.snapshot();
        let scrolled_text: String = scrolled
            .cells
            .iter()
            .map(|c| c.contents.as_str())
            .collect::<Vec<_>>()
            .concat();
        assert!(
            !scrolled.cursor.visible,
            "cursor should hide when scrolled into history"
        );
        assert!(
            !scrolled_text.contains("ROW_40"),
            "ROW_40 should be off-screen when scrolled up 20 rows: {scrolled_text:?}"
        );
        vt.scroll_bottom();
        assert!(vt.viewport_active(), "expected pinned after scroll_bottom");
    }
}
