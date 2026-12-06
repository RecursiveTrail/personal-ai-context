# Task 5 Report: GitHub Actions release workflow

## Status
**Complete**

## What was done
- Created `.github/workflows/paiku-desktop-release.yml` from the task brief YAML.
- Workflow triggers on version tags (`N.N.N` / `vN.N.N`) and `workflow_dispatch` (optional tag).
- Jobs: `version` → parallel `linux` (AppImage) and `windows` (NSIS); uploads `Paiku_<ver>_amd64.AppImage` and `Paiku_<ver>_x64-setup.exe` via `softprops/action-gh-release@v2`.

## Commits
- `22223b9` — Add CI workflow to publish Paiku Linux AppImage and Windows NSIS.

## Test summary
- YAML sanity check: `ok` (`amd64.AppImage` present, file exists).

## Concerns
- None for this task. End-to-end release build/upload not exercised here (requires a real tag push or dispatch with secrets/permissions).
