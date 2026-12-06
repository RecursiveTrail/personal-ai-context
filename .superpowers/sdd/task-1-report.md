# Task 1 Report: Shared release asset picker + tests

**Status:** DONE  
**Worktree:** `/Volumes/T7/ex-work/work/personal-ai-context/.worktrees/paiku-linux-windows-installers`  
**Branch:** `feature/paiku-linux-windows-installers`

## Summary

Implemented a shared Python GitHub release asset picker for Paiku installers via TDD. Created fixture JSON, CLI-driven tests, and `pick_asset()` / CLI that selects assets by substring + suffix and prints `tag\tname\turl`.

## Files created

| Path | Role |
|------|------|
| `scripts/paiku_release_asset.py` | Shared picker + CLI |
| `scripts/fixtures/github-release-paiku.json` | Sample release JSON (tag `0.2.2`, dmg/AppImage/exe) |
| `scripts/test_paiku_release_asset.py` | Subprocess tests for AppImage, NSIS `.exe`, missing asset |

## TDD evidence

1. **Failing test first:** `python3 scripts/test_paiku_release_asset.py` → `AssertionError` / `No such file or directory` for `paiku_release_asset.py` (exit 1).
2. **Implement:** Added picker from brief verbatim.
3. **Passing test:** `python3 scripts/test_paiku_release_asset.py` → `ok` (exit 0). Covers:
   - picks `Paiku_0.2.2_amd64.AppImage` for `--want amd64 --suffix .AppImage`
   - picks `Paiku_0.2.2_x64-setup.exe` for `--want x64-setup --suffix .exe`
   - non-zero exit when no match (`arm64` + `.AppImage`)

## Commit

- **SHA:** `df9a84b05a6ba7e790444007fafec91d353360b2`
- **Subject:** `Add shared Paiku GitHub release asset picker for installers.`

## Interfaces delivered

- `pick_asset(release: dict, *, want_substr: str, suffix: str) -> tuple[str, str, str]` → `(tag, name, url)`; raises `LookupError` on miss (CLI maps to stderr + exit 2 / `SystemExit`).
- CLI: `python3 scripts/paiku_release_asset.py <release.json> --want amd64 --suffix .AppImage` prints `tag\tname\turl`.

## Concerns

None.

## Notes

- Untracked `.superpowers/sdd/progress.md` was left uncommitted (not part of this task).
- Content matches task brief verbatim; this report overwrites any prior stale Task 1 content.
