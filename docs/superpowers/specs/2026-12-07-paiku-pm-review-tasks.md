# paiku-pm review — further tasks for implementer

**Date:** 2026-12-07  
**Reviewer:** paiku-pm (then implementer completed A–I in-session)

---

### paiku-pm parity gate
- Slice: A–I closeout + 0.4.0 native release artifacts
- Features touched: resize layout, single nav chrome, Ghostty wakeup/render, Shelves Desk, expandable tree, prefs themes, deferred install, native DMG/install preference
- Checklist items verified:
  - [x] Window resize → `layout_chrome` / `set_frame` (NSWindowDelegate)
  - [x] Nav = Terminal|Shelves|Skills|MCP only
  - [x] Ghostty `wakeup_cb` + `action_cb` + tick drain
  - [x] Shelves shelf/note lists + Delete + Save
  - [x] Expandable tree (▸/▾) + path/reveal actions
  - [x] Prefs workbench/editor/terminal + clipboard + auto-resume
  - [x] Deferred Install & Restart helper
  - [x] `Paiku_native_*.dmg` + install-paiku prefers native
  - [ ] Drag splitters (Tree±/Prev± remain as interim)
- UX checks: [x] single chrome  [x] cream  [x] no WKWebView  [x] resize wired  [x] labels match
- Anti-regressions clear: [x] yes
- Gaps / follow-ups: true drag splitters (F polish); manual Ghostty smoke; publish GitHub Release asset
- Verdict: **PASS** for P0 rewrite UX (A–E, G–I); F deferred to Tree± interim
