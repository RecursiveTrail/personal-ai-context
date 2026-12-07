# Paiku native 0.4.3 release — Requirements

**Date:** 2026-12-07  
**Owner:** paiku-owner  
**Status:** Shipped — https://github.com/RecursiveTrail/personal-ai-context/releases/tag/v0.4.3  
**Related:** [`2026-12-07-paiku-native-shelves-skills-usable-preview-requirements.md`](2026-12-07-paiku-native-shelves-skills-usable-preview-requirements.md); [`docs/development.md` release checklist](../../development.md#release-checklist); current native version `0.4.2`

## Problem

We have meaningful native UX work (themes apply, splitters, header trim, Quit, MCP feedback, etc.) ready to ship, but **Shelves empty education** and **Skills click→preview** are still not usable. Releasing before that reopens a false “done” claim and ships a broken first impression of Shelves/Skills.

## Goals

- Ship a **GitHub Release** for native Paiku **0.4.3** (semver bump from 0.4.2) only after the shelves/skills usable slice + **paiku-pm** gate PASS.
- Attach macOS native DMG(s) from `npm run build:paiku-native`.
- Changelog `[Unreleased]` → `0.4.3` with user-visible notes; version strings match tag.
- Install block in release body (see development.md).

## Non-goals

- Releasing without shelves/skills AC PASS.
- Full multi-arch CI for every platform in this cut (ship aarch64 native DMG at minimum; other arches if already produced).
- Cloud sync / accounts.

## Users & flows

1. Maintainer: confirm shelves/skills gate PASS → bump versions → tests/build → tag → GitHub Release with DMG + notes.
2. User: install via `install-paiku.sh` or DMG; Shelves empty state and Skills preview work on first open.

## UX / parity

- Release notes must not claim Shelves/Skills complete unless AC1–AC7 of the usable-preview requirements passed.
- Match prior Paiku install UX (script + DMG).

## Functional requirements

### FR1 — Release gate (hard block)

Do **not** cut 0.4.3 until **all** are true:

1. [`shelves-skills-usable-preview`](2026-12-07-paiku-native-shelves-skills-usable-preview-requirements.md) AC1–AC7 **PASS** (`paiku-qa`).
2. **paiku-pm** parity gate **PASS** for that slice (usable S3 + K2).
3. Launch smoke on release candidate `dist/Paiku.app`: ALIVE, no `lock_slow`, `:8787` health (or documented fallback).
4. Themes Save still visibly applies chrome/preview (spot-check); splitters still drag.

### FR2 — Version + changelog

- Bump `apps/paiku-native` (and any shared display version used by updater/Info.plist via bundle script) to **0.4.3**.
- Move `[Unreleased]` entries into `## [0.4.3] - YYYY-MM-DD` in `CHANGELOG.md`, including at least:
  - Shelves empty-state education + suggested shelves
  - Skills click → preview
  - Header trim (Prefs/Open/Clear → menus); draggable panes; theme apply (if not already in 0.4.2 notes)
- Pack format: **no change** (record explicitly).

### FR3 — Build artifacts

- `npm test` (workspace) pass.
- `npm run build:paiku-native` → `dist/Paiku.app` + `dist/Paiku_native_*.dmg`.
- Codesign note in release body for local overwrite installs if needed.
- Tag `v0.4.3` (or `0.4.3` consistent with prior tags) and attach DMG(s).

### FR4 — Release body

Include the Install block from [`docs/development.md`](../../development.md#release-checklist) and a short Summary of native UX fixes.

## Performance / reliability

- No known P0 launch/ANR regressions on the RC binary.
- Capture `:8787` preferred with graceful fallback.

## Acceptance criteria (for paiku-qa / release cutter)

- [x] AC-R1 Shelves/skills usable-preview QA + PM PASS attached or linked.
- [x] AC-R2 Version **0.4.3** in Cargo.toml / bundled Info.plist.
- [x] AC-R3 CHANGELOG has 0.4.3 section; Unreleased cleared or only post-cut items.
- [x] AC-R4 `npm test` + native build DMG exist; RC launch smoke PASS.
- [x] AC-R5 GitHub Release published with DMG + install instructions.
- [x] AC-R6 Agent docs already current from the shelves/skills ship (no stale “pending” empty-state claims).

## Test plan sketch

- Re-run shelves/skills manual AC matrix on the **release-candidate** binary (not only debug).
- `npm test`; host `cargo test --lib`; native theme unit tests if present.
- Fresh install path: open DMG / script once if feasible.

## Out of scope follow-ups

- Agent-restore deep reliability pass; dead hidden toolbar button cleanup; universal binary CI for all arches.

## Handoff

**Now:** finish shelves/skills usable preview first — invoke **paiku-dev** on that requirements path; **paiku-qa** + **paiku-pm** until PASS.

**Only after that PASS:** invoke release cut against **this** doc (version bump, changelog, build, tag, GitHub Release). **paiku-pm** confirms inventory S3/K2 before the tag. Owner does **not** authorize release while Shelves empty state or Skills preview remain unusable.
