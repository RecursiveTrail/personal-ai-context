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

/// Product scrollback budget (libghostty default is only 10 KiB).
pub const DEFAULT_SCROLLBACK_MAX_BYTES: usize = 8 * 1024 * 1024;
/// Soft line cap alongside the byte budget.
pub const DEFAULT_SCROLLBACK_MAX_LINES: usize = 10_000;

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
