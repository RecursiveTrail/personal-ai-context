//! Pure scroll-wheel routing for TermView (agent-scroll requirements, 2026-12-11).
//!
//! Full-screen agent TUIs (Claude Code 2.1.x: `?1049h` + `?1000/1002/1003h` + `?1006h`)
//! own the alternate screen, which has no local scrollback. Their transcript scrolls only
//! when the wheel is **reported to the PTY**. Routing (matches Ghostty.app defaults):
//!
//! 1. Shift held → local scrollback (escape hatch, FR4).
//! 2. Mouse tracking on → wheel buttons 64/65 encoded (SGR 1006 or legacy X10) to the PTY (FR1).
//! 3. Alternate screen + alternate-scroll (1007, default on) → ↑/↓ keys, DECCKM-aware (FR2).
//! 4. Otherwise → local viewport scrollback (FR3, 0.4.15 behaviour).

/// Mode bits sampled from the vt for one wheel event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WheelModes {
    /// Any of X10 (9) / 1000 / 1002 / 1003.
    pub mouse_tracking: bool,
    /// SGR mouse encoding (1006).
    pub sgr: bool,
    /// Alternate scroll (1007).
    pub alt_scroll: bool,
    /// Alternate screen active.
    pub alt_screen: bool,
    /// DECCKM application cursor keys (mode 1).
    pub app_cursor: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WheelAction {
    /// Move the local viewport by a Ghostty-signed row delta (up = negative).
    Local(isize),
    /// Write these bytes to the PTY (viewport does not move).
    Pty(Vec<u8>),
    None,
}

/// Upper bound of reports/arrows per wheel event (a flick should not flood the PTY).
pub const MAX_WHEEL_REPORTS: usize = 30;

/// Decide what one wheel event does. `rows` is the Ghostty-signed row delta
/// (negative = up into history). `col`/`row` are 0-based cells under the pointer.
pub fn plan_wheel(modes: WheelModes, shift: bool, rows: isize, col: u16, row: u16) -> WheelAction {
    if rows == 0 {
        return WheelAction::None;
    }
    if shift {
        return WheelAction::Local(rows);
    }
    let up = rows < 0;
    let count = rows.unsigned_abs().min(MAX_WHEEL_REPORTS);
    if modes.mouse_tracking {
        let one = encode_wheel(up, col, row, modes.sgr);
        if one.is_empty() {
            return WheelAction::None;
        }
        return WheelAction::Pty(one.repeat(count));
    }
    if modes.alt_screen && modes.alt_scroll {
        return WheelAction::Pty(arrow(up, modes.app_cursor).repeat(count));
    }
    WheelAction::Local(rows)
}

/// One wheel report. Button 64 = wheel up, 65 = wheel down. `col`/`row` 0-based.
/// SGR: `ESC [ < b ; x ; y M` (1-based). Legacy X10: `ESC [ M` + (32+b) (32+x) (32+y),
/// empty when the cell is beyond the legacy 223 limit.
pub fn encode_wheel(up: bool, col: u16, row: u16, sgr: bool) -> Vec<u8> {
    let button: u32 = if up { 64 } else { 65 };
    let x = u32::from(col) + 1;
    let y = u32::from(row) + 1;
    if sgr {
        return format!("\x1b[<{button};{x};{y}M").into_bytes();
    }
    if x > 223 || y > 223 {
        return Vec::new();
    }
    vec![
        0x1b,
        b'[',
        b'M',
        (32 + button) as u8,
        (32 + x) as u8,
        (32 + y) as u8,
    ]
}

/// Cursor up/down: `ESC O A` / `ESC O B` with DECCKM, else `ESC [ A` / `ESC [ B`.
pub fn arrow(up: bool, app_cursor: bool) -> Vec<u8> {
    let last = if up { b'A' } else { b'B' };
    let mid = if app_cursor { b'O' } else { b'[' };
    vec![0x1b, mid, last]
}

/// Convert an AppKit wheel delta into Ghostty-signed rows.
/// Precise (trackpad) deltas accumulate in points via `accum`; line wheels move 3 rows per notch
/// (Ghostty default `mouse-scroll-multiplier`).
pub fn wheel_rows(dy: f64, precise: bool, cell_h: f64, accum: &mut f64) -> isize {
    if dy == 0.0 {
        return 0;
    }
    if precise {
        // macOS: positive dy → reveal history (up) → Ghostty negative.
        let mut acc = *accum - (dy / cell_h.max(1.0));
        let whole = acc.trunc() as i64;
        acc -= whole as f64;
        *accum = acc;
        whole as isize
    } else {
        let notches = (-dy).round() as i64;
        let notches = if notches == 0 { -dy.signum() as i64 } else { notches };
        (notches.saturating_mul(3)) as isize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claude_modes() -> WheelModes {
        // Diagnosis: Claude Code 2.1.345 sets ?1049h ?1000h ?1002h ?1003h ?1006h.
        WheelModes {
            mouse_tracking: true,
            sgr: true,
            alt_scroll: true,
            alt_screen: true,
            app_cursor: false,
        }
    }

    #[test]
    fn sgr_wheel_encoding_up_down_col_row() {
        assert_eq!(encode_wheel(true, 0, 0, true), b"\x1b[<64;1;1M".to_vec());
        assert_eq!(encode_wheel(false, 9, 4, true), b"\x1b[<65;10;5M".to_vec());
        assert_eq!(encode_wheel(true, 299, 99, true), b"\x1b[<64;300;100M".to_vec());
    }

    #[test]
    fn legacy_x10_wheel_encoding() {
        assert_eq!(
            encode_wheel(true, 0, 0, false),
            vec![0x1b, b'[', b'M', 96, 33, 33]
        );
        assert_eq!(
            encode_wheel(false, 9, 4, false),
            vec![0x1b, b'[', b'M', 97, 42, 37]
        );
        assert!(encode_wheel(true, 223, 0, false).is_empty(), "x beyond legacy range");
    }

    #[test]
    fn alt_scroll_arrows_respect_decckm() {
        assert_eq!(arrow(true, false), b"\x1b[A".to_vec());
        assert_eq!(arrow(false, false), b"\x1b[B".to_vec());
        assert_eq!(arrow(true, true), b"\x1bOA".to_vec());
        assert_eq!(arrow(false, true), b"\x1bOB".to_vec());
    }

    #[test]
    fn mouse_tracking_reports_to_pty_not_viewport() {
        let a = plan_wheel(claude_modes(), false, -3, 5, 7);
        assert_eq!(a, WheelAction::Pty(b"\x1b[<64;6;8M".repeat(3)));
        let a = plan_wheel(claude_modes(), false, 2, 0, 0);
        assert_eq!(a, WheelAction::Pty(b"\x1b[<65;1;1M".repeat(2)));
    }

    #[test]
    fn shift_wheel_always_scrolls_locally() {
        assert_eq!(plan_wheel(claude_modes(), true, -3, 5, 7), WheelAction::Local(-3));
    }

    #[test]
    fn alt_screen_without_tracking_sends_arrows() {
        let less = WheelModes {
            alt_screen: true,
            alt_scroll: true,
            ..Default::default()
        };
        assert_eq!(plan_wheel(less, false, -3, 0, 0), WheelAction::Pty(b"\x1b[A".repeat(3)));
        let vim = WheelModes {
            app_cursor: true,
            ..less
        };
        assert_eq!(plan_wheel(vim, false, 2, 0, 0), WheelAction::Pty(b"\x1bOB".repeat(2)));
        // App explicitly disabled 1007 → local (alt screen has no history, effectively no-op).
        let no_1007 = WheelModes {
            alt_scroll: false,
            ..less
        };
        assert_eq!(plan_wheel(no_1007, false, -3, 0, 0), WheelAction::Local(-3));
    }

    #[test]
    fn primary_screen_scrolls_locally() {
        let shell = WheelModes {
            alt_scroll: true,
            ..Default::default()
        };
        assert_eq!(plan_wheel(shell, false, -6, 0, 0), WheelAction::Local(-6));
        assert_eq!(plan_wheel(shell, false, 0, 0, 0), WheelAction::None);
    }

    #[test]
    fn reports_are_capped() {
        match plan_wheel(claude_modes(), false, -500, 0, 0) {
            WheelAction::Pty(b) => assert_eq!(b.len(), b"\x1b[<64;1;1M".len() * MAX_WHEEL_REPORTS),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn wheel_rows_line_and_precise() {
        let mut acc = 0.0;
        assert_eq!(wheel_rows(1.0, false, 16.0, &mut acc), -3, "one notch up = 3 rows");
        assert_eq!(wheel_rows(-2.0, false, 16.0, &mut acc), 6);
        assert_eq!(wheel_rows(0.3, false, 16.0, &mut acc), -3, "sub-notch still moves");
        let mut acc = 0.0;
        assert_eq!(wheel_rows(8.0, true, 16.0, &mut acc), 0);
        assert_eq!(wheel_rows(8.0, true, 16.0, &mut acc), -1, "accumulates to one row");
        assert_eq!(wheel_rows(-48.0, true, 16.0, &mut acc), 3);
    }
}
