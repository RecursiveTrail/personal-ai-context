# Paiku GitHub Releases updater

Date: 2026-12-06  
Status: approved for planning (decisions locked for implementation)  
Scope: `apps/desktop` (Paiku) + release docs checklist

## Goal

Installed Paiku users can discover a newer GitHub Release, download the matching build, install it, and relaunch into the same UI route with terminal tabs recreated at their prior working directories — without a separate gist or hosted version file.

## Locked decisions

| Topic | Decision |
|--------|----------|
| Version source | GitHub Releases **latest** API on this repo — **not** a gist |
| Repo | `RecursiveTrail/personal-ai-context` (configurable constants in Rust; same as today) |
| Version compare | App `tauri.conf.json` / Cargo version vs release `tag_name` (strip optional leading `v`); semver precedence |
| Triggers | **File → Check for Updates…**; plus one quiet check on launch (never auto-install) |
| Install policy | User must confirm **Install & Restart** after download |
| Mechanism (v1) | Custom Rust updater using existing `reqwest` against public Releases API + DMG install on macOS |
| Not in v1 | `tauri-plugin-updater` / signed updater artifacts (keeps current DMG-only release pipeline) |
| Platforms | **macOS first** (download + replace `.app` + relaunch). Other OS: “update available” + open release page in browser |
| Terminal restore | Recreate tabs (title + cwd); **do not** restore PTY scrollback or running processes |
| Auth | Unauthenticated public API; sensible `User-Agent`; no GitHub token in the app |

## Why not gist / Tauri updater plugin (v1)

- Releases already publish versioned tags and `Paiku_*_*.dmg` assets — duplicating a gist is unnecessary.
- Tauri’s official updater wants signed update bundles and a different publish shape; adopting it is a follow-up once signing keys and CI artifacts exist. V1 ships value on the pipeline we already have.

## UX

### File → Check for Updates…

1. Menu item on the File submenu (near Preferences).
2. Opens an in-app dialog (same pattern as Preferences / confirm dialogs — no system modal required).
3. States:
   - Checking…
   - **You’re up to date** (shows current version)
   - **Update available** — latest version, short release name/body excerpt if present, **Download**, then **Install & Restart**
   - **Error** — network / parse / no matching asset (actionable message)
4. While downloading: progress (bytes or indeterminate if Content-Length missing). Cancel aborts the request and deletes the partial file.

### Launch check

1. After window show, once per process: background `check_for_updates`.
2. If newer: emit `updater://available` with `{ current, latest, notes? }`.
3. Frontend shows a compact non-blocking banner (top of shell or Terminal host) with **View** → opens the same update dialog. Dismissible for the session.
4. If up to date or offline: silent (no toast).

### Install & Restart (macOS)

1. Validate the running `.app` and downloaded DMG, then spawn a detached post-exit helper.
2. Persist restart state immediately before `app.exit(0)` (never earlier — a failed spawn must not leave sticky state).
3. Helper waits for this PID to exit, mounts the DMG, `ditto`s `Paiku.app` over the bundle, strips quarantine, relaunches with `open -n`, and always `rm -f`s the temp DMG. Logs to `~/.personal-os/chit-update-helper.log`; on failure shows an `osascript` alert and relaunches the previous bundle if still present.
4. On next launch, consume restart state once, then delete the file (corrupt/unsupported versions are cleared and ignored).

## Version & asset matching

1. `GET https://api.github.com/repos/RecursiveTrail/personal-ai-context/releases/latest` with `Accept: application/vnd.github+json` and a Paiku User-Agent.
2. Parse `tag_name`, `name`, `body`, `assets[]`.
3. Newer if `semver(latest) > semver(current)`.
4. Pick asset:
   - Prefer `.dmg` whose name contains the host arch (`aarch64` / `x86_64`), else `universal` if present.
   - Fail clearly if none match (“No macOS build for this architecture in release X”).
5. Optional: if GitHub asset `digest` (`sha256:…`) is present, verify after download; on mismatch delete file and error.

## Install mechanics (macOS)

1. Download to a temp path under the system temp dir (unique name). Only `https://github.com/…` and GitHub release asset CDN hosts (`objects.githubusercontent.com`, `*.githubusercontent.com`) are accepted.
2. Resolve the running bundle: walk up from `current_exe()` to `*.app` (refuse install outside a `.app`, e.g. `tauri dev` — offer “Open release page” only).
3. Spawn post-exit helper, save restart state, exit current process.
4. Helper: `hdiutil attach -nobrowse -readonly -mountpoint <temp>`, find `Paiku.app`, `ditto` into the destination bundle, strip quarantine, `open -n`, detach, delete DMG.

Dev / unpackaged builds never self-replace; Check for Updates may still report versions.

## Restart state & terminal restore

File: `~/.personal-os/chit-restart.json` (alongside `chit-terminal.json`; outside the pack).

```ts
type ChitRestartState = {
  version: 1;
  route: string;           // e.g. "/terminal", "/shelves"
  terminals: { title: string; cwd: string | null }[];
  activeIndex: number;
  savedAt: string;         // ISO-8601
};
```

Behavior:

- Workspace folder, theme, and file-tree open flag already live in `chit-terminal.json` — do not duplicate.
- On cold start, if restart file exists and `version === 1`:
  - Frontend navigates to `route`.
  - Terminal host creates N sessions, `cd`s each to `cwd` when set, focuses `activeIndex`.
  - Delete the restart file after successful apply (even if some `cd`s fail).
- **Out of scope:** scrollback, env vars beyond login shell, unsaved note editor buffers (desk editor is ephemeral unless saved).

## API surface (Tauri)

```ts
type UpdateCheckResult =
  | { status: "upToDate"; current: string; latest: string }
  | {
      status: "available";
      current: string;
      latest: string;
      notes: string | null;
      assetName: string;
      assetUrl: string;
      assetDigest: string | null;
    }
  | { status: "unsupported"; current: string; latest: string; releaseUrl: string }
  | { status: "error"; message: string };

// Commands
check_for_updates(): Promise<UpdateCheckResult>
download_update(assetUrl: string, assetDigest: string | null): Promise<{ path: string }>
// progress via event updater://download-progress { received, total }
install_and_restart(dmgPath: string): Promise<void>  // writes restart state, replaces app, relaunches
save_restart_state(state: ChitRestartState): Promise<void>  // or folded into install_and_restart from frontend-provided state
open_release_page(url: string): Promise<void>
```

Frontend owns composing `ChitRestartState` from router + live terminal tab list before calling install.

Events:

- `updater://available` — launch check found a newer release
- `updater://download-progress` — `{ received: number, total: number | null }`

## Release process additions

When cutting a desktop release:

1. Tag semver matching `apps/desktop` version (`0.1.7` or `v0.1.7` both OK).
2. Attach arch-named DMGs (`Paiku_<ver>_aarch64.dmg`, etc.).
3. Prefer publishing digests (GitHub may attach `digest` automatically).
4. Document in `docs/development.md` release checklist and `apps/desktop/README.md`.

## Non-goals (v1)

- Auto-download or silent install
- Windows/Linux in-app replace
- Gist or separate `latest.json` channel
- Restoring terminal scrollback / running jobs
- Delta updates, sparkle-style background agents
- Private-repo authenticated downloads

## Follow-ups (explicitly later)

- Migrate to `tauri-plugin-updater` with signed artifacts when CI can sign.
- Windows MSI/NSIS install path.
- Optional “remind me tomorrow” dismissal persistence.

## Testing

- Rust: semver compare; tag normalize; asset pick by arch; digest verify; restart-state round-trip; refuse install when not inside `.app`.
- React: dialog states; Copy/download/install button enablement; launch banner on `updater://available`; restart-state apply creates tabs (mocked invoke).
- Manual: Check for Updates against a real older build → download → Install & Restart → lands on prior route with tabs at prior cwds.

## Docs touch

- `apps/desktop/README.md` — Check for Updates + restore behavior caveat
- `docs/development.md` — release asset naming for updater
- `CHANGELOG.md` Unreleased when shipping
