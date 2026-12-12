#!/usr/bin/env python3
"""Tiny full-screen TUI for the PAIKU_DEV_SMOKE_SCROLL smoke (agent-scroll, 2026-12-11).

usage: dev-wheel-tui.py mouse|alt <log-path>

mouse: alt screen + mouse tracking (?1000h ?1002h ?1006h) - like Claude Code fullscreen.
alt:   alt screen + DECCKM (?1h), no mouse tracking - like less/vim (alternate scroll 1007).

Logs every raw stdin byte to <log-path> until 'q', then restores the terminal.
"""
import os
import sys
import termios
import tty

MODES = {
    "mouse": (b"\x1b[?1049h\x1b[?1000h\x1b[?1002h\x1b[?1006h", b"\x1b[?1006l\x1b[?1002l\x1b[?1000l\x1b[?1049l"),
    "alt": (b"\x1b[?1049h\x1b[?1h", b"\x1b[?1l\x1b[?1049l"),
}


def main() -> int:
    if len(sys.argv) != 3 or sys.argv[1] not in MODES:
        print(__doc__)
        return 2
    enter, leave = MODES[sys.argv[1]]
    fd = sys.stdin.fileno()
    saved = termios.tcgetattr(fd)
    out = sys.stdout.buffer
    with open(sys.argv[2], "wb") as log:
        try:
            tty.setraw(fd)
            out.write(enter + b"\x1b[2J\x1b[H" + f"WHEEL-TUI {sys.argv[1]} (q quits)".encode())
            out.flush()
            while True:
                data = os.read(fd, 1024)
                if not data:
                    break
                log.write(data)
                log.flush()
                if b"q" in data:
                    break
        finally:
            out.write(leave)
            out.flush()
            termios.tcsetattr(fd, termios.TCSADRAIN, saved)
    return 0


if __name__ == "__main__":
    sys.exit(main())
