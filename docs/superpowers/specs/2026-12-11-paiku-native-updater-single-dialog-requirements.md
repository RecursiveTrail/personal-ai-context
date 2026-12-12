# Paiku native — Check for Updates shows one dialog (requirements)

Status: **Shipped 0.4.22** (p-qa PASS 2026-12-11) — real menu-click HID pass still recommended · Owner: p-ceo · Date: 2026-12-11 · Size: small bugfix

## Problem

**Paiku → Check for Updates…** opens two popups. Root cause in `apps/paiku-native/src/app.rs` (`checkForUpdates:`):

1. The handler spawns the network check, then calls `show_alert("Checking for updates…")`, which is a blocking `NSAlert.runModal()`.
2. When the check finishes, `DispatchQueue::main().exec_async(... show_alert(result))` runs a **second** `runModal` on top of the first, because the main queue still drains during a modal session. The user sees two alerts stacked (a "Checking…" alert plus the result).
3. When an update exists, the flow stacks more alerts: "Update found… Downloading", then "Downloaded…".

Nothing stops a second click from starting a second check while one is still running.

## Goals

- At most **one** update dialog is on screen at any time.
- Each check ends in **one** clear result (up to date / update available / failed).
- A second click while a check is running does not start a parallel check.

## Non-goals

- No changes to the release, DMG or install-helper mechanics (`updater.rs` download/install stays as is).
- No background or automatic update checks.
- No in-app progress window or Sparkle-style UI.

## Functional requirements

- **FR1:** Remove the blocking "Checking for updates…" `runModal` alert. While the check runs, give non-modal feedback: the menu item reads **Checking for Updates…** and is disabled, and/or the Terminal status hint shows it (`show_hint`/`clear_hint`). There is no modal while the network check runs.
- **FR2:** Use an in-flight guard (e.g. an `AtomicBool`/`Cell<bool>` on the delegate). While a check or download is in flight, the menu item is disabled (`validateMenuItem`) and a repeat action is a no-op.
- **FR3:** **Up to date** → one alert: `Paiku X is up to date. (Latest release: Y)`.
- **FR4:** **Update available** → one alert with **Download & Install** (default) and **Later** buttons. Only **Download & Install** starts the download. The download runs without a modal, with feedback through the status hint. On success, show at most **one** final alert ("Paiku will quit and install") or none, then the existing `sync_hooks_from_disk` + `save_session` + `prepare_install_and_restart` path. On failure, show one alert and open the release page (keep current fallbacks).
- **FR5:** **No matching DMG / check failed** → one alert (keep the current text and the open-release-page fallback).
- **FR6:** Never present an alert while another Paiku update alert is up. All alerts run on the main thread, one after the other.
- **FR7:** Keep the `~/.paiku/paiku-update-check.log` logging.

## Acceptance criteria (p-qa)

- [x] Check for Updates while up to date → exactly **one** alert appears over the whole flow (evidence: screenshot or window count via `CGWindowListCopyWindowInfo` / an evidence log counting `show_alert` calls). — `/tmp/paiku-dev-evidence/updater-single-dialog/up-to-date/` and `real-network/` (live GitHub): `alerts_shown=1 max_alert_depth=1` in `SUMMARY.txt`, `update-events.log`.
- [x] Clicking Check for Updates twice quickly → one check runs (log shows one entry) and one alert appears. — every scenario fires the action twice: `check_actions=2 checks_started=1 checks_ignored_in_flight=1`, one result alert.
- [x] The menu item is disabled or shows "Checking…" while in flight, and re-enables afterwards (including on error). — `menu_enabled_before=true during=false after=true` in all six runs incl. `check-failed/`; title `Checking for Updates…` → `Check for Updates…` in `update-events.log`.
- [x] With a simulated newer version (test hook/env, e.g. `PAIKU_DEV_FAKE_REMOTE_VERSION`), one prompt with Download & Install / Later appears. **Later** → no download, no further alerts. — `/tmp/paiku-dev-evidence/updater-single-dialog/available-later/`: one prompt `["Download & Install", "Later"]`, Later → `downloads_started=0 alerts_shown=1`; `available-install/`: prompt → download → one failure alert (simulated download), depth 1.
- [x] With a simulated network failure, one "Check failed" alert appears. — `/tmp/paiku-dev-evidence/updater-single-dialog/check-failed/`: one `Check failed: …` alert. No-DMG: `/tmp/paiku-dev-evidence/updater-single-dialog/no-dmg/` one alert.
- [x] `cargo test` (paiku-host lib + paiku-native bin) passes, `cargo check` is clean, and no existing updater tests regress. — paiku-native 57 pass (incl. `update_flow::tests::*`), paiku-host 136 pass; `cargo check` warning set identical to HEAD (no new warnings).

## Test plan sketch

Unit-test a pure state machine (`UpdateFlow`: Idle → Checking → Prompt/Result → Downloading → Done) that has no AppKit in it. Add a dev env var to fake the remote version or a failure, for QA. Run a manual HID pass in the built app.

## Handoff

p-pm → p-dev with this path → p-qa with the same acceptance list. Update `AGENTS.md` / `docs/agent-kb/paiku-terminal.md` (updater line) in the same turn.
