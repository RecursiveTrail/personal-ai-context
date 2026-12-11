//! libghostty-vt FFI + safe [`VtTerminal`] wrappers (Track A / FR1).
//!
//! Product panes (Track B) feed PTY bytes through [`VtTerminal::vt_write`] and
//! read cells / plain text for AppKit paint. This module does not touch TermView
//! or `ui/terminal.rs`.

#![cfg(all(target_os = "macos", ghostty_vt))]
// Public API is for Track B / product panes; FR1 only needs the unit smoke.
#![allow(dead_code)]

use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_void};
use std::ptr;

/// Vendored pin from `build.rs` / `vendor/ghostty-vt.VERSION`.
pub const PINNED_VERSION: &str = env!("PAIKU_GHOSTTY_VT_VERSION");

/// Product scrollback budget (libghostty default is only 10 KiB). Pages are allocated as
/// history grows, so idle tabs do not pay for it. Agent-scroll FR5 (2026-12-11): the old
/// 8 MiB budget kept only ~4.5k rows of wide (200-col) styled output; 40 MiB keeps
/// ≥ 20k rows at 200 cols / ≥ 10k at ~400 cols.
pub const DEFAULT_SCROLLBACK_MAX_BYTES: usize = 40 * 1024 * 1024;
/// Soft line cap alongside the byte budget (long agent transcripts ≥ 10k lines).
pub const DEFAULT_SCROLLBACK_MAX_LINES: usize = 20_000;

/// Opaque terminal handle (`GhosttyTerminal`).
pub type GhosttyTerminal = *mut c_void;
/// Opaque formatter handle (`GhosttyFormatter`).
pub type GhosttyFormatter = *mut c_void;

/// `GhosttyResult` — success is 0; errors are negative.
pub type GhosttyResult = c_int;

pub const GHOSTTY_SUCCESS: GhosttyResult = 0;
pub const GHOSTTY_OUT_OF_MEMORY: GhosttyResult = -1;
pub const GHOSTTY_INVALID_VALUE: GhosttyResult = -2;
pub const GHOSTTY_OUT_OF_SPACE: GhosttyResult = -3;
pub const GHOSTTY_NO_VALUE: GhosttyResult = -4;
pub const GHOSTTY_IO_ERROR: GhosttyResult = -5;
pub const GHOSTTY_LIMIT_EXCEEDED: GhosttyResult = -6;
pub const GHOSTTY_REJECTED: GhosttyResult = -7;
pub const GHOSTTY_UNSUPPORTED: GhosttyResult = -8;

const GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES: c_int = 28;
const GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES: c_int = 29;

const GHOSTTY_TERMINAL_SCROLL_VIEWPORT_TOP: c_int = 0;
const GHOSTTY_TERMINAL_SCROLL_VIEWPORT_BOTTOM: c_int = 1;
const GHOSTTY_TERMINAL_SCROLL_VIEWPORT_DELTA: c_int = 2;

const GHOSTTY_TERMINAL_DATA_SCROLLBAR: c_int = 9;
const GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS: c_int = 15;
const GHOSTTY_TERMINAL_DATA_VIEWPORT_ACTIVE: c_int = 32;
const GHOSTTY_TERMINAL_DATA_MOUSE_TRACKING: c_int = 11;
const GHOSTTY_TERMINAL_DATA_MODE: c_int = 37;

/// `GhosttyTerminalModeConfig` (frozen layout: u16 packed mode + bool value).
#[repr(C)]
struct GhosttyTerminalModeConfig {
    mode: u16,
    value: bool,
}

/// Scrollbar snapshot (`GhosttyTerminalScrollbar`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VtScrollbar {
    pub total: u64,
    pub offset: u64,
    pub len: u64,
}

#[repr(C)]
union GhosttyTerminalScrollViewportValue {
    delta: isize,
    row: usize,
    delta_prompt: isize,
    _padding: [u64; 2],
}

#[repr(C)]
struct GhosttyTerminalScrollViewport {
    tag: c_int,
    value: GhosttyTerminalScrollViewportValue,
}

// Linked via build.rs (`cargo:rustc-link-lib=static=ghostty-vt`).
extern "C" {
    fn ghostty_terminal_new(
        allocator: *const c_void,
        terminal: *mut GhosttyTerminal,
        cols: u16,
        rows: u16,
    ) -> GhosttyResult;

    fn ghostty_terminal_free(terminal: GhosttyTerminal);

    fn ghostty_terminal_resize(
        terminal: GhosttyTerminal,
        cols: u16,
        rows: u16,
        cell_width_px: u32,
        cell_height_px: u32,
    ) -> GhosttyResult;

    fn ghostty_terminal_vt_write(terminal: GhosttyTerminal, data: *const u8, len: usize);

    fn ghostty_terminal_set(
        terminal: GhosttyTerminal,
        option: c_int,
        value: *const c_void,
    ) -> GhosttyResult;

    fn ghostty_terminal_get(
        terminal: GhosttyTerminal,
        data: c_int,
        out: *mut c_void,
    ) -> GhosttyResult;

    fn ghostty_terminal_scroll_viewport(
        terminal: GhosttyTerminal,
        behavior: GhosttyTerminalScrollViewport,
    ) -> GhosttyResult;

    fn ghostty_formatter_terminal_new(
        allocator: *const c_void,
        formatter: *mut GhosttyFormatter,
        terminal: GhosttyTerminal,
    ) -> GhosttyResult;

    fn ghostty_formatter_format_alloc(
        formatter: GhosttyFormatter,
        allocator: *const c_void,
        out_ptr: *mut *mut u8,
        out_len: *mut usize,
    ) -> GhosttyResult;

    fn ghostty_formatter_free(formatter: GhosttyFormatter);

    fn ghostty_free(allocator: *const c_void, ptr: *mut u8, len: usize);

    fn ghostty_version() -> *const c_char;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VtError {
    Create(GhosttyResult),
    Resize(GhosttyResult),
    Scroll(GhosttyResult),
    Format(GhosttyResult),
    NullHandle,
}

impl std::fmt::Display for VtError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VtError::Create(code) => write!(f, "ghostty_terminal_new failed ({code})"),
            VtError::Resize(code) => write!(f, "ghostty_terminal_resize failed ({code})"),
            VtError::Scroll(code) => write!(f, "ghostty_terminal_scroll_viewport failed ({code})"),
            VtError::Format(code) => write!(f, "ghostty_formatter failed ({code})"),
            VtError::NullHandle => write!(f, "null libghostty-vt handle"),
        }
    }
}

impl std::error::Error for VtError {}

/// Owned libghostty-vt terminal for Track B / product panes.
pub struct VtTerminal {
    raw: GhosttyTerminal,
}

impl VtTerminal {
    /// Create an empty terminal grid (`cols` × `rows`, both must be > 0).
    pub fn new(cols: u16, rows: u16) -> Result<Self, VtError> {
        if cols == 0 || rows == 0 {
            return Err(VtError::Create(GHOSTTY_INVALID_VALUE));
        }
        let mut raw: GhosttyTerminal = ptr::null_mut();
        let rc = unsafe { ghostty_terminal_new(ptr::null(), &mut raw, cols, rows) };
        if rc != GHOSTTY_SUCCESS || raw.is_null() {
            return Err(VtError::Create(rc));
        }
        let term = Self { raw };
        // Raise scrollback above the library's tiny 10 KiB default so wheel
        // history (seq / ls) is usable in product panes.
        term.apply_product_scrollback();
        Ok(term)
    }

    fn apply_product_scrollback(&self) {
        if self.raw.is_null() {
            return;
        }
        let bytes = DEFAULT_SCROLLBACK_MAX_BYTES;
        let lines = DEFAULT_SCROLLBACK_MAX_LINES;
        unsafe {
            let _ = ghostty_terminal_set(
                self.raw,
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES,
                &bytes as *const usize as *const c_void,
            );
            let _ = ghostty_terminal_set(
                self.raw,
                GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES,
                &lines as *const usize as *const c_void,
            );
        }
    }

    /// Feed VT/PTY bytes into the parser (never fails; malformed input is ignored).
    pub fn vt_write(&mut self, data: &[u8]) {
        if self.raw.is_null() || data.is_empty() {
            return;
        }
        unsafe { ghostty_terminal_vt_write(self.raw, data.as_ptr(), data.len()) };
    }

    /// Resize grid + cell pixel metrics (for PTY `TIOCSWINSZ` + image protocols).
    pub fn resize(
        &mut self,
        cols: u16,
        rows: u16,
        cell_width_px: u32,
        cell_height_px: u32,
    ) -> Result<(), VtError> {
        if self.raw.is_null() {
            return Err(VtError::NullHandle);
        }
        let rc = unsafe {
            ghostty_terminal_resize(self.raw, cols, rows, cell_width_px, cell_height_px)
        };
        if rc != GHOSTTY_SUCCESS {
            return Err(VtError::Resize(rc));
        }
        Ok(())
    }

    /// Scroll viewport by `delta` rows (Ghostty: up is negative, down positive).
    pub fn scroll_delta(&mut self, delta: isize) -> Result<(), VtError> {
        if delta == 0 {
            return Ok(());
        }
        self.scroll_behavior(GhosttyTerminalScrollViewport {
            tag: GHOSTTY_TERMINAL_SCROLL_VIEWPORT_DELTA,
            value: GhosttyTerminalScrollViewportValue { delta },
        })
    }

    /// Pin viewport to the live (bottom) active area — follow-bottom.
    pub fn scroll_bottom(&mut self) -> Result<(), VtError> {
        self.scroll_behavior(GhosttyTerminalScrollViewport {
            tag: GHOSTTY_TERMINAL_SCROLL_VIEWPORT_BOTTOM,
            value: GhosttyTerminalScrollViewportValue { delta: 0 },
        })
    }

    /// Jump to the top of scrollback.
    pub fn scroll_top(&mut self) -> Result<(), VtError> {
        self.scroll_behavior(GhosttyTerminalScrollViewport {
            tag: GHOSTTY_TERMINAL_SCROLL_VIEWPORT_TOP,
            value: GhosttyTerminalScrollViewportValue { delta: 0 },
        })
    }

    fn scroll_behavior(&mut self, behavior: GhosttyTerminalScrollViewport) -> Result<(), VtError> {
        if self.raw.is_null() {
            return Err(VtError::NullHandle);
        }
        let rc = unsafe { ghostty_terminal_scroll_viewport(self.raw, behavior) };
        if rc != GHOSTTY_SUCCESS {
            return Err(VtError::Scroll(rc));
        }
        Ok(())
    }

    /// True when the viewport is pinned to the active area (follow-bottom).
    pub fn viewport_active(&self) -> bool {
        if self.raw.is_null() {
            return true;
        }
        let mut active = true;
        let rc = unsafe {
            ghostty_terminal_get(
                self.raw,
                GHOSTTY_TERMINAL_DATA_VIEWPORT_ACTIVE,
                &mut active as *mut bool as *mut c_void,
            )
        };
        if rc != GHOSTTY_SUCCESS {
            return true;
        }
        active
    }

    /// Current value of a DEC private mode (e.g. 1 = DECCKM, 1006 = SGR mouse,
    /// 1007 = alternate scroll). `false` on error / unknown mode.
    pub fn dec_mode(&self, value: u16) -> bool {
        if self.raw.is_null() {
            return false;
        }
        let mut cfg = GhosttyTerminalModeConfig {
            mode: value & 0x7FFF,
            value: false,
        };
        let rc = unsafe {
            ghostty_terminal_get(
                self.raw,
                GHOSTTY_TERMINAL_DATA_MODE,
                &mut cfg as *mut GhosttyTerminalModeConfig as *mut c_void,
            )
        };
        rc == GHOSTTY_SUCCESS && cfg.value
    }

    /// True when any mouse tracking mode (X10 / 1000 / 1002 / 1003) is on.
    pub fn mouse_tracking(&self) -> bool {
        if self.raw.is_null() {
            return false;
        }
        let mut on = false;
        let rc = unsafe {
            ghostty_terminal_get(
                self.raw,
                GHOSTTY_TERMINAL_DATA_MOUSE_TRACKING,
                &mut on as *mut bool as *mut c_void,
            )
        };
        rc == GHOSTTY_SUCCESS && on
    }

    /// Rows currently retained above the active area.
    pub fn scrollback_rows(&self) -> usize {
        if self.raw.is_null() {
            return 0;
        }
        let mut rows: usize = 0;
        let rc = unsafe {
            ghostty_terminal_get(
                self.raw,
                GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS,
                &mut rows as *mut usize as *mut c_void,
            )
        };
        if rc != GHOSTTY_SUCCESS {
            return 0;
        }
        rows
    }

    /// Scrollbar geometry (total / offset / visible len) for clamp / UI.
    pub fn scrollbar(&self) -> VtScrollbar {
        if self.raw.is_null() {
            return VtScrollbar::default();
        }
        let mut bar = VtScrollbar::default();
        let rc = unsafe {
            ghostty_terminal_get(
                self.raw,
                GHOSTTY_TERMINAL_DATA_SCROLLBAR,
                &mut bar as *mut VtScrollbar as *mut c_void,
            )
        };
        if rc != GHOSTTY_SUCCESS {
            return VtScrollbar::default();
        }
        bar
    }

    /// Plain-text snapshot of the screen (styles stripped) via GhosttyFormatter.
    pub fn plain_screen(&self) -> Result<String, VtError> {
        if self.raw.is_null() {
            return Err(VtError::NullHandle);
        }
        let mut formatter: GhosttyFormatter = ptr::null_mut();
        let rc = unsafe {
            ghostty_formatter_terminal_new(ptr::null(), &mut formatter, self.raw)
        };
        if rc != GHOSTTY_SUCCESS || formatter.is_null() {
            return Err(VtError::Format(rc));
        }

        let mut buf: *mut u8 = ptr::null_mut();
        let mut len: usize = 0;
        let fmt_rc = unsafe {
            ghostty_formatter_format_alloc(formatter, ptr::null(), &mut buf, &mut len)
        };
        if fmt_rc != GHOSTTY_SUCCESS {
            unsafe { ghostty_formatter_free(formatter) };
            return Err(VtError::Format(fmt_rc));
        }

        let text = if buf.is_null() || len == 0 {
            String::new()
        } else {
            let bytes = unsafe { std::slice::from_raw_parts(buf, len) };
            String::from_utf8_lossy(bytes).into_owned()
        };

        unsafe {
            ghostty_free(ptr::null(), buf, len);
            ghostty_formatter_free(formatter);
        }
        Ok(text)
    }

    /// Borrowed opaque handle for advanced FFI (Track B render/grid APIs).
    pub fn as_raw(&self) -> GhosttyTerminal {
        self.raw
    }

    /// Runtime library version string (e.g. `"1.0.2"`).
    pub fn library_version() -> String {
        let ptr = unsafe { ghostty_version() };
        if ptr.is_null() {
            return String::new();
        }
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }

    /// True when this crate was built with the vendored static lib linked.
    pub fn is_linked() -> bool {
        true
    }
}

impl Drop for VtTerminal {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { ghostty_terminal_free(self.raw) };
            self.raw = ptr::null_mut();
        }
    }
}

// SAFETY: libghostty-vt terminals are not Sync; Track B must keep one terminal
// per pane on a single owner thread (or mutex). Send is ok for moving ownership.
unsafe impl Send for VtTerminal {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_write_read_sgr_smoke() {
        let mut term = VtTerminal::new(80, 24).expect("terminal_new");
        let sample = b"Hello, \x1b[1;32mworld\x1b[0m!\r\n";
        term.vt_write(sample);
        let plain = term.plain_screen().expect("plain_screen");
        assert!(
            plain.contains("Hello, world!"),
            "expected plain screen to contain Hello, world!; got {plain:?}"
        );
        let ver = VtTerminal::library_version();
        assert!(
            ver.starts_with('1'),
            "expected libghostty-vt 1.x, got {ver:?}"
        );
        assert_eq!(PINNED_VERSION, "1.0.2");
    }

    #[test]
    fn resize_smoke() {
        let mut term = VtTerminal::new(40, 12).expect("terminal_new");
        term.vt_write(b"resize-ok\r\n");
        term.resize(80, 24, 8, 16).expect("resize");
        let plain = term.plain_screen().expect("plain_screen");
        assert!(plain.contains("resize-ok"), "got {plain:?}");
    }

    #[test]
    fn mode_queries_track_dec_private_modes() {
        let mut term = VtTerminal::new(80, 24).expect("terminal_new");
        assert!(!term.mouse_tracking());
        assert!(!term.dec_mode(1006));
        assert!(!term.dec_mode(1), "DECCKM off by default");
        // Ghostty default: alternate scroll (1007) is on.
        assert!(term.dec_mode(1007), "1007 default on (Ghostty default)");
        // What Claude Code 2.1.x sends on start (see agent-scroll Diagnosis).
        term.vt_write(b"\x1b[?1049h\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h\x1b[?1h");
        assert!(term.mouse_tracking());
        assert!(term.dec_mode(1006));
        assert!(term.dec_mode(1003));
        assert!(term.dec_mode(1));
        term.vt_write(b"\x1b[?1006l\x1b[?1003l\x1b[?1002l\x1b[?1000l\x1b[?1l\x1b[?1049l");
        assert!(!term.mouse_tracking());
        assert!(!term.dec_mode(1006));
        assert!(!term.dec_mode(1));
    }

    /// Recorded Claude Code 2.1.345 PTY trace (agent-scroll Diagnosis; path/usage text sanitized).
    const CLAUDE_TRACE: &[u8] = include_bytes!("../tests/fixtures/claude-2.1.345-fullscreen.raw");

    #[test]
    fn claude_trace_enters_alt_screen_with_sgr_mouse_tracking() {
        use crate::wheel::{plan_wheel, WheelAction, WheelModes};
        let mut term = VtTerminal::new(120, 40).expect("terminal_new");
        term.vt_write(CLAUDE_TRACE);
        assert!(term.dec_mode(1049), "claude fullscreen uses the alternate screen");
        assert!(term.mouse_tracking(), "claude turns on mouse tracking (1000/1002/1003)");
        assert!(term.dec_mode(1006), "SGR mouse encoding");
        assert!(term.dec_mode(2004), "bracketed paste");
        assert!(!term.dec_mode(1), "DECCKM stays off");
        let modes = WheelModes {
            mouse_tracking: term.mouse_tracking(),
            sgr: term.dec_mode(1006),
            alt_scroll: term.dec_mode(1007),
            alt_screen: term.dec_mode(1049),
            app_cursor: term.dec_mode(1),
        };
        // Root cause: wheel must be reported to claude (it scrolls its own transcript);
        // the local viewport has nothing to show on the alt screen.
        assert_eq!(
            plan_wheel(modes, false, -3, 10, 5),
            WheelAction::Pty(b"\x1b[<64;11;6M".repeat(3))
        );
        assert_eq!(plan_wheel(modes, true, -3, 10, 5), WheelAction::Local(-3));
    }

    #[test]
    fn seq_5000_primary_screen_keeps_full_history() {
        let mut term = VtTerminal::new(131, 43).expect("terminal_new");
        let mut out = Vec::new();
        for i in 1..=5000 {
            out.extend_from_slice(format!("{i}\r\n").as_bytes());
        }
        term.vt_write(&out);
        assert!(!term.mouse_tracking());
        assert!(!term.dec_mode(1049));
        assert!(term.scrollback_rows() >= 5000 - 43, "rows={}", term.scrollback_rows());
        term.scroll_top().expect("top");
        let top = term.plain_screen().expect("plain");
        assert_eq!(top.lines().next().map(str::trim), Some("1"), "{top:?}");
    }

    #[test]
    fn scrollback_budget_holds_long_agent_sessions() {
        // FR5: ≥ 10,000 lines of wide, styled agent output must stay in history.
        let mut term = VtTerminal::new(200, 50).expect("terminal_new");
        let body = "x".repeat(150);
        for i in 1..=12_000 {
            term.vt_write(format!("\x1b[38;2;200;100;50m{i:05} {body}\x1b[0m\r\n").as_bytes());
        }
        let rows = term.scrollback_rows();
        assert!(rows >= 11_900, "scrollback_rows={rows}");
        term.scroll_top().expect("top");
        let top = term.plain_screen().expect("plain");
        assert!(top.starts_with("00001 "), "first line kept: {:?}", &top[..20.min(top.len())]);
    }

    #[test]
    fn output_while_scrolled_up_does_not_yank_viewport() {
        let mut term = VtTerminal::new(40, 8).expect("terminal_new");
        for i in 1..=60 {
            term.vt_write(format!("LINE-{i:02}\r\n").as_bytes());
        }
        term.scroll_delta(-20).expect("scroll up");
        let before = term.scrollbar();
        for i in 61..=90 {
            term.vt_write(format!("LINE-{i:02}\r\n").as_bytes());
        }
        assert!(!term.viewport_active(), "new output must not re-pin bottom");
        let after = term.scrollbar();
        // Same top row (offset) while history grows underneath.
        assert_eq!(before.offset, after.offset, "viewport must stay put: {before:?} → {after:?}");
        assert!(after.total > before.total);
    }

    /// Diagnosis helper: `PAIKU_TRACE_FILE=/path/raw cargo test … trace_replay -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn trace_replay() {
        let path = std::env::var("PAIKU_TRACE_FILE").expect("PAIKU_TRACE_FILE");
        let bytes = std::fs::read(&path).expect("read trace");
        let mut term = VtTerminal::new(120, 40).expect("terminal_new");
        let before = term.scrollback_rows();
        term.vt_write(&bytes);
        println!(
            "trace={path} bytes={} scrollback_rows before={before} after={} mouse_tracking={} m1000={} m1002={} m1003={} m1006={} m1007={} m1049={} m2004={} decckm={}",
            bytes.len(),
            term.scrollback_rows(),
            term.mouse_tracking(),
            term.dec_mode(1000),
            term.dec_mode(1002),
            term.dec_mode(1003),
            term.dec_mode(1006),
            term.dec_mode(1007),
            term.dec_mode(1049),
            term.dec_mode(2004),
            term.dec_mode(1),
        );
    }

    #[test]
    fn scroll_viewport_delta_reveals_history() {
        let mut term = VtTerminal::new(40, 8).expect("terminal_new");
        // Fill more than one screen so scrollback exists.
        for i in 1..=40 {
            term.vt_write(format!("LINE-{i:02}\r\n").as_bytes());
        }
        assert!(
            term.scrollback_rows() > 0,
            "expected scrollback after filling screen"
        );
        assert!(term.viewport_active(), "should start pinned to bottom");
        let bottom = term.plain_screen().expect("bottom");
        assert!(
            bottom.contains("LINE-40"),
            "bottom should show latest line; got {bottom:?}"
        );

        // Ghostty: up into history is negative delta.
        term.scroll_delta(-20).expect("scroll up");
        assert!(
            !term.viewport_active(),
            "viewport should unpin after scroll into history"
        );
        let scrolled = term.plain_screen().expect("scrolled");
        // After scrolling up, the latest line should leave the viewport.
        assert!(
            !scrolled.contains("LINE-40") || scrolled.contains("LINE-01"),
            "scrolled viewport should show earlier history; got {scrolled:?}"
        );

        term.scroll_bottom().expect("scroll bottom");
        assert!(
            term.viewport_active(),
            "scroll_bottom should re-pin follow-bottom"
        );
        let again = term.plain_screen().expect("again");
        assert!(
            again.contains("LINE-40"),
            "bottom after pin; got {again:?}"
        );

        let bar = term.scrollbar();
        assert!(bar.len > 0, "scrollbar len should match rows");
        assert!(bar.total >= bar.len, "total >= visible");
    }
}
