# Native Paiku.app icon restore — Requirements

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Ready for paiku-pm  
**Related:** UX parity; `scripts/bundle-paiku-native.sh`; Tauri icon at `apps/desktop/src-tauri/icons/icon.icns`; post-0.4.12

## Problem

Native `Paiku.app` (0.4.x) shows the **generic macOS executable** glyph in Finder, Dock, and About — not the Paiku brand icon. The icon asset still exists on the Tauri desktop path, but the native bundle script never copies it into `Contents/Resources` and never sets `CFBundleIconFile` / `CFBundleIconName` in `Info.plist`. Users perceive the product as “broken” or unsigned junk.

## Goals

- Ship the same Paiku brand icon as prior desktop Paiku on native `.app` / DMG installs.
- Bundle + codesign remain valid after icon add.
- Ship as **0.4.13** after QA (+ PM if packaging/docs touched).

## Non-goals

- Redesigning the icon artwork.
- New iconography for in-window chrome.
- Linux/Windows icon work this slice.
- Pack format / MCP changes.

## Users & flows

1. Install or open `/Applications/Paiku.app` → Finder/Dock show Paiku icon (not generic).
2. **Paiku → About Paiku** shows the same icon when AppKit uses the bundle icon.
3. Fresh DMG from `scripts/bundle-paiku-native.sh` includes the icon.

## UX / parity

- Match prior Paiku? **Y** — reuse existing `apps/desktop/src-tauri/icons/icon.icns` (and source PNG if regeneration needed). No new art unless asset missing/corrupt.
- Cream chrome / Terminal routes unchanged.

## Functional requirements

### FR1 — Bundle icon into native app (P0)

- `scripts/bundle-paiku-native.sh` copies `icon.icns` into `$OUT/Contents/Resources/` (canonical name e.g. `AppIcon.icns` or `icon.icns`).
- `Info.plist` sets `CFBundleIconFile` to that basename **without** `.icns` (macOS convention).
- Prefer a stable path under the repo (reuse desktop `icons/icon.icns`; optionally mirror a copy under `apps/paiku-native/resources/` if cleaner — either OK if documented in script comments).

### FR2 — Install / codesign

- After bundle, ad-hoc `codesign --force --deep --sign -` still succeeds.
- Replacing `/Applications/Paiku.app` shows the icon (may need Dock relaunch / `touch` / logout for icon cache — document for QA).

### FR3 — No runtime regressions

- App still launches; `:8787` health when running; Terminal panes fill (Ghostty or TermView fallback).

## Performance requirements

- PR1 Icon copy is build-time only; no launch path cost.

## Reliability / anti-regressions

- No WKWebView UI; no dual chrome; no half-pane
- Fail the bundle script clearly if the source `.icns` is missing (do not silently ship generic)
- Capture `:8787` unchanged

## Technical constraints

- Touch: `scripts/bundle-paiku-native.sh`; optionally `apps/paiku-native/resources/`; tiny README/agent-kb note via PM
- Pack format / MCP: **none**
- Platforms: macOS native first
- Source of truth art: `apps/desktop/src-tauri/icons/icon.icns` (from `app-icon-source.png`)

## Acceptance criteria (for paiku-qa)

- [x] AC1 `dist/Paiku.app/Contents/Resources/` contains the `.icns`; `Info.plist` has `CFBundleIconFile`.
- [x] AC2 Finder/`mdls` or `defaults`/icon inspection shows a non-generic icon for the bundled app (screenshot or `file`/`ls` + plist evidence).
- [x] AC3 App launches ALIVE; `:8787` health OK when running.
- [x] AC4 Bundle script fails loudly if icon source missing (quick negative check or code review + dry assertion).

## Test plan sketch (for paiku-qa)

- Manual: rebuild via `bundle-paiku-native.sh`, inspect Resources + plist, open app, screenshot Dock/Finder if possible.
- Automated: none required beyond script smoke; optional `PlistBuddy` assert in evidence log.

## Out of scope follow-ups

- Refreshing icon art / squircle marketing variants
- Multi-arch CI attaching icons on every arch DMG (follow existing single-arch ship)

## Handoff

- Next: **paiku-pm** light gate (packaging / About / brand) + agent-doc note if install/bundle instructions change
- Owner ships **0.4.13** after PM PASS (version left at **0.4.12** until owner ships)
- Do **not** ship from QA

### paiku-dev implementation note

- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-app-icon-requirements.md`
- Changed:
  - `scripts/bundle-paiku-native.sh` — copy `apps/desktop/src-tauri/icons/icon.icns` → `Contents/Resources/icon.icns`; set `CFBundleIconFile=icon`; abort if source missing; strip `._*` + `xattr -cr` before ad-hoc codesign (no silent swallow)
- Version: left at **0.4.12** (owner ships **0.4.13**)
- Tests run:
  - `bash scripts/bundle-paiku-native.sh` → `dist/Paiku.app` + DMG
  - `codesign --verify --deep --strict dist/Paiku.app` → OK; sealed Resources include `icon.icns`
  - Negative: missing `icon.icns` → exit 1 with loud error
  - Launch smoke: dist `Paiku` process ALIVE; `:8787` health `{"ok":true}` (pre-existing `/Applications/Paiku.app` held port; dist instance quit after smoke)
- Evidence: `/tmp/paiku-dev-evidence/app-icon/`
- Known gaps vs acceptance: none for FR1–FR3; Finder/Dock visual screenshot left for QA after `/Applications` replace (icon cache tip documented)
- Ready for: **paiku-qa**
- Status: Ready for paiku-qa

### paiku-qa report

- Build under test: `dist/Paiku.app` **0.4.12** (commit `15aad4a`); DMG `dist/Paiku_native_aarch64.dmg`
- Requirements: `docs/superpowers/specs/2026-12-08-paiku-native-app-icon-requirements.md`
- Acceptance criteria: **4 passed / 4 total**
  - **AC1 PASS** — `Contents/Resources/icon.icns` present (~1.0M, Mac OS X icon); `CFBundleIconFile` = `icon` (no `.icns` suffix)
  - **AC2 PASS** — `file`/`sips`: real `com.apple.icns` 1024×1024; `cmp` matches `apps/desktop/src-tauri/icons/icon.icns`; `codesign --verify --deep --strict` OK with sealed Resources; Dock/Finder screenshot not required given `file`/`ls` + plist evidence (icon-cache tip still applies after `/Applications` replace)
  - **AC3 PASS** — one dist `Paiku` process ALIVE; main thread in `NSApplication`/`CFRunLoop` (sample hit `_os_unfair_lock_lock_slow` is a **false positive**, not parking-lot `lock_slow` hang); `curl http://127.0.0.1:8787/health` → `{"notes":1,"ok":true}`; quit after smoke
  - **AC4 PASS** — script `exit 1` + loud stderr when source `.icns` missing (code review of `scripts/bundle-paiku-native.sh` + dry assertion exit 1); matches `/tmp/paiku-dev-evidence/app-icon/ac4-missing-icon.txt`
- Launch smoke: **PASS**
- Automated: `codesign --verify --deep --strict dist/Paiku.app` OK; icon byte-match YES; AC4 guard exit 1
- Manual checks: Resources + plist inspected; single-process launch; health OK; no new crash-log entries for this smoke
- Regressions found: none for this slice
- paiku-pm parity needed?: **yes** — light packaging/About/brand gate + agent-doc note if bundle/install docs change; gate: **pending**
- Verdict: **PASS**
- Next: hand to **paiku-pm** to finish gate (do not ship from QA; owner ships **0.4.13** after PM PASS)
- Ready for paiku-pm: **yes**
