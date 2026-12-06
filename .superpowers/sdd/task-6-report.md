# Task 6 Report: Docs, README install block, changelog

## Status

**Complete**

## Changes

- `README.md` — replaced macOS-only Install with macOS / Linux / Windows one-liners, version-pin note, and older-tag caveat
- `apps/desktop/README.md` — renamed Install heading; added Linux/Windows one-liners; pointer to root README; kept Chit→CLI note
- `docs/development.md` — release checklist updated for AppImage/NSIS CI assets and GitHub Release install block
- `CHANGELOG.md` — `[Unreleased]` Added entry for Linux/Windows installers + CI

## Commits

- `Document Paiku Linux and Windows one-command installers.`

## Test summary

Docs-only; no automated tests run.

## Concerns

None. Note: Linux/Windows assets only exist on tags after the desktop release workflow lands (called out in README).
