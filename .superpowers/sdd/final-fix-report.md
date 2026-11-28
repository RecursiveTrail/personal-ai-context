# Final whole-branch review fixes

## Fix 1 — login shell / PATH / LANG (apps/desktop/src-tauri/src/terminal.rs)
- portable-pty 0.8.1 has `CommandBuilder::new_default_prog()` (unix): picks `$SHELL` if executable, else passwd shell, and execs it as a login shell (argv0 `-zsh`). Now used on unix via `build_command()`; Windows keeps `powershell.exe`.
- `ensure_utf8_lang`: sets `LANG` (`en_US.UTF-8` macOS, `C.UTF-8` otherwise) when unset/empty.
- On reader/writer failure after spawn, child is killed and reaped.
- Removed now-unused `default_shell()`.
- New tests: `ensure_utf8_lang_sets_when_unset_and_keeps_existing`, `build_command_uses_login_default_prog`.

## Fix 2 — deferred PTY creation
- `TerminalPage` takes `visible: boolean`; App passes `pathname === "/terminal"`. Init (`terminal_list` / auto `terminal_create`) runs once, first time visible. Stays mounted afterwards.
- Tests: App ("does not create a terminal session until Terminal is first visited"), TerminalPage ("does not list or create sessions until first visible"); existing tests render with `visible`.

## Verification
- `CARGO_TARGET_DIR="${TMPDIR:-/tmp}/personal-os-desktop-target" cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml` -> 56 passed, 0 failed
- `npm test -w @personal-os/desktop` -> 4 files, 24 tests passed
- `npx -w @personal-os/desktop tsc --noEmit` -> clean
