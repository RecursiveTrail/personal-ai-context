# paiku-pm parity gate — native rewrite

- Slice: continuous PM-driven parity (wire + explorer + prefs + updater + hooks)
- Date: 2026-12-07

### paiku-pm parity gate
- Slice: P0 action wiring + terminal explorer + prefs + updater + hooks
- Features touched: Terminal, Shelves, Skills, MCP, Preferences, Updates, session/hooks
- Checklist items verified:
  - [x] Nav Terminal | Shelves | Skills | MCP
  - [x] Cream single chrome / no WKWebView
  - [x] Host `:8787` + pack
  - [x] Terminal tabs add/close/focus #
  - [x] Open/Clear/Tree/Prefs/Add ref wired
  - [x] Tree list + Open file + Copy Path/Abs + Reveal
  - [x] Preview Add to Terminal / Copy ref (`path:lines`)
  - [x] Shelves create/new shelf/save/open selected
  - [x] Skills create/save/open/link/unlink
  - [x] MCP copy prompt + JSON
  - [x] Preferences window (theme + clipboard + auto-resume)
  - [x] Updates: check → download DMG → open + restart snapshot
  - [x] Session save/restore + previous session
  - [x] Hook merge + Bind agent (`kind:sessionId`) + auto-resume inject
  - [x] Pane width adjusters (Tree± / Prev±) — drag splitters still optional polish
  - [x] Clickable tab pills (tag → focus)
  - [x] Install path: download DMG + open + `paiku-restart.json` (full deferred helper still optional)
- UX checks: [x] single chrome  [x] full panes box  [x] cream parity  [x] labels match
- Anti-regressions clear: [x] yes
- Gaps / follow-ups (non-P0):
  - True drag splitters (mouse-drag NSView)
  - Deferred install shell helper parity with Tauri updater
  - Publish native DMG from CI; switch install-paiku.sh default artifact
  - AGENTS.md / paiku-terminal.md update (needs user yes)
- Verdict: **PASS** for rewrite feature/UX P0 parity in `apps/paiku-native`

## Next tasks (release / polish)

1. Port deferred install helper from desktop updater  
2. Point GitHub Release artifacts at `bundle-paiku-native.sh` output  
3. Update `AGENTS.md` / `paiku-terminal.md` after user approval  
4. Optional: mouse-drag splitters  
