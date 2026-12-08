# Paiku 0.4.13 — Release Requirements

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.13** (tag `v0.4.13`)  
**User:** Explicitly approved release after click-crash finish  
**Prior:** `v0.4.12` already published — **do not retag**; ship **0.4.13**

## Problem

Local work since 0.4.12 (UX stabilize, preview/typing, MD preview, last-tab, click-crash clipboard abort) is verified but unpublished. User approved ship.

## Goals

- Bump native app to **0.4.13**, CHANGELOG, agent docs, commit, tag `v0.4.13`, push, `gh release` with `Paiku_native_aarch64.dmg`.
- Install/sign `/Applications/Paiku.app` from the release build (or equivalent) so the user runs the shipped binary.
- Light PM gate stamp on inventory (release lock lifted).

## Non-goals

- Force-push / rewrite `v0.4.12`.
- Pack format changes.
- Linux/Windows Tauri assets unless CI tag workflow already uploads them (native DMG is required).

## Changelog themes (include)

- Terminal typing after preview (always-forward keys / focus reclaim).
- Preview per-tab ×; MD preview-first; theme syntect.
- Last Terminal tab close recreates default tab.
- Ghostty clipboard callbacks (click/selection no longer aborts).
- Explorer resize / cream UX / icon / tab close polish landed locally since 0.4.12 if not already in 0.4.12 notes.

## Acceptance

- [x] Version `0.4.13` in `apps/paiku-native/Cargo.toml` (+ lock).
- [x] `CHANGELOG.md` section dated 2026-12-08.
- [x] `AGENTS.md` / `docs/agent-kb/` reflect shipped behavior; inventory release lock cleared.
- [x] Commit + tag `v0.4.13` + push.
- [x] `gh release create` with native DMG + install notes.
- [x] `/Applications/Paiku.app` updated + `codesign --force --deep --sign -` (+ `xattr -cr`).

## Handoff

- **paiku-pm** owns completion: drive version bump / docs / ship commands; use paiku-dev for bump+build if needed.
- Do not wait idle.
