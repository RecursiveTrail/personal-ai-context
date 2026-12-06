# Task 1 report: Rust TerminalSessions

Status: DONE

Commit: see `git log -1` ("Add Rust PTY session manager for Paiku terminal.")

Changes: `Cargo.toml` (+portable-pty 0.8), `Cargo.lock`, `src/terminal.rs` (new), `src/lib.rs` (`pub mod terminal;`).

TDD: tests written first; failed to compile (TerminalSessions missing); then implemented. All 6 `terminal::` tests pass; full suite 51 passed, no warnings.

Implementation-note resolution:
- Reader cleanup: instead of `Arc<TerminalSessions>` (which would change `new()`/`create` signatures used by the brief's tests), `TerminalSessions` holds `Arc<Mutex<Inner>>`; reader thread clones it and removes the session on EOF. Public API matches the brief exactly.
- Slave dropped right after `spawn_command`.
- portable-pty 0.8 trait names `MasterPty`, `ChildKiller` worked as in the brief.

Deviations/additions beyond brief:
- Reader thread owns the `Child` and calls `wait()` after EOF: reaps the process (no zombies) and gives a real exit code in `terminal://exit` (`code: Some(n)`), rather than always `None`.
- `take_utf8` helper carries incomplete UTF-8 sequences across 8 KiB reads (avoids U+FFFD splitting multibyte chars); extra unit test added.
- `Default` impl for `TerminalSessions`.
- `terminal://exit` is emitted on any EOF, including after explicit `close` (frontend should tolerate that).

Concerns: none blocking. `close` kills but the exit event still fires afterward; Task 2 should handle idempotently.

## Review fix (Important findings)

- `list()` now sorts by numeric `Session.index` (new field) instead of title string; test `list_orders_numerically_past_ten` creates 11 sessions and asserts Terminal 1..11 order.
- `write()` now clones a per-session `Arc<Mutex<Box<dyn Write + Send>>>` and releases the global map lock before `write_all`/`flush`.
- Added `natural_shell_exit_removes_session` (unix): writes `exit\n`, polls `list()` until empty (10s timeout).
- Public API unchanged.

Command: `CARGO_TARGET_DIR="${TMPDIR:-/tmp}/personal-os-desktop-target" cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml terminal:: -- --nocapture`
Result: 8 passed; 0 failed (terminal:: tests), ~0.87s.
