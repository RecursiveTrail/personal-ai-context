# Task 6 report — Launch banner + apply restart state

**Status:** DONE

**Commit:** `e03406c` Restore route and terminal tabs after update restart.

## Changes

- `UpdateBanner.tsx` (+ test): compact launch banner with View / Dismiss
- `App.tsx`: on mount `check_for_updates` (banner for available/unsupported); on mount `take_restart_state` → navigate + pass bootstrap; `getRestartState` reads live terminal snapshot via ref
- `TerminalPage.tsx`: `allowBootstrap` gate; `restartBootstrap` creates N titled tabs + `terminal_cd`; `onRestartSnapshot` reports title+cwd+activeIndex; tracks per-tab cwd
- `App.css`: banner styles
- Tests: banner, dismiss, restart multi-tab restore, snapshot callback, allowBootstrap wait

## Verification

- `npm test -w @personal-os/desktop -- --run` → 8 files, 59 tests passed

## Concerns

- Per-tab cwd is frontend-tracked (create/workspace prefs + explicit `terminal_cd`); shell `cd` typed by the user is not observed.
- Empty restart `terminals: []` falls through to normal list/create (only non-empty bootstrap lists are honored).

## Review fix — StrictMode remount latch

**Finding:** React 19 StrictMode remounts `App`; `take_restart_state` is load+clear, so a second take returns `null` and wiped `restartBootstrap`.

**Fix:** Module-level shared promise in `apps/desktop/src/lib/restartStateLatch.ts` (`takeRestartStateOnce` / `resetRestartStateLatch`). Remount reuses the first result; null/error paths do not clear bootstrap if already applied on that mount.

**Test:** `App.test.tsx` remounts after a one-shot take mock; expects tabs restored and `takeCount === 1`.

**Verification:** `npm test -w @personal-os/desktop -- --run` → 8 files, 60 tests passed.
