# Task 5 report: Theme panel + live xterm options

Status: DONE (manual smoke not run; no Tauri runtime in this session).

- `lib/terminalTheme.ts`: presets duplicated from Rust `preset_theme` (default/solarized-dark/monokai), `presetTheme()`, `DEFAULT_THEME`, font size bounds 10–32.
- `TerminalThemePanel`: preset select (+Custom), font family, font size (draft; only valid 10–32 emitted), fg/bg/cursor color inputs. Preset change -> preset fields + id; any manual edit -> `preset: "custom"`.
- `XtermPane`: required `theme` prop; used at construction; effect updates `term.options.fontFamily/fontSize/theme` and refits/resizes when active.
- `TerminalPage`: Theme button toggles panel (after prefs load); edits update local prefs instantly, `setTerminalPrefs` debounced 300ms (latest prefs at fire time); pending save flushed on unmount; all panes get same theme (DEFAULT_THEME fallback before prefs load).
- `test-setup.ts` Terminal mock now holds `options`.
- Tests: `npm test -w @personal-os/desktop` 33/33 pass; `tsc --noEmit` clean.

Concerns: save response is not applied to state (avoids clobbering in-flight edits); a debounced save sends full prefs, so a File->Open Folder change within the 300ms window is protected only via the prefs event updating the ref. Backend normalizes/clamps on its side.
