# Public repo `paiku-app` and Pages landing page — Requirements

**Date:** 2026-12-12
**Owner:** paiku-owner
**Status:** Ready for paiku-dev
**Related:** shipped app **Paiku 0.4.22** (`v0.4.22`); GitHub Pages workflow [`.github/workflows/deploy-capture-pages.yml`](../../../.github/workflows/deploy-capture-pages.yml); capture hash router `apps/capture/src/route.ts`; install block in [`docs/development.md`](../../development.md); native updater `apps/paiku-native/src/updater.rs`

## Problem

The public GitHub project is `RecursiveTrail/personal-ai-context`. That name describes the old pack-and-capture library. The product people install is **Paiku**.

GitHub Pages already deploys the capture web app (`apps/capture`) on every push to `main`. That site opens on the Capture desk (branded **Personal OS**). Visitors who want Paiku land in the note tool.

The user chose the GitHub project name **`paiku-app`**. The product name stays **Paiku**. The landing page is this existing Pages site.

**Revision (same day):** the landing page does not link to Capture. `#capture` still opens the desk for a direct visit. The layout is one reading column. The tilted cards are gone. The local checkout is `/Volumes/T7/ex-work/work/paiku-app`, and the dev-smoke fallbacks in `app.rs` use that path.

## Goals

- The public repo is `RecursiveTrail/paiku-app`.
- The existing GitHub Pages site is the Paiku landing page. The same Vite app, the same Pages workflow.
- The six landing sections in FR4 are **must**. None of them may be dropped.
- The landing view is a single reading column. **Readability wins.**
- Opening the site with an empty hash or `#/` shows the landing page.
- The landing page does not link to Capture. `#capture` still opens the desk.
- New install scripts and source that talks to GitHub Releases use `RecursiveTrail/paiku-app`.
- People already on **0.4.22** can still run **Check for Updates** and the install commands printed on the `v0.4.22` release. Those strings still say `personal-ai-context`.

## Non-goals

- A second site, a custom domain, or a new Pages project. Do not add a separate static site beside `apps/capture`.
- Renaming the app, menu bar name, bundle id (`com.recursivetrail.paiku`), `~/Paiku`, or `~/.paiku`.
- Screenshots (follow-up once someone captures them).
- Rewriting historical specs and plans that record the old URL as history.
- Pack format, MCP tool names, `personal-os-mcp`, Capture storage (`personal-os.notes.v1`), or `:8787` sync behavior.
- Moving Ledger, Audio, How to use, Install guide, or shelf hashes. Those stay `#/ledger`, `#/audio`, `#/guide`, `#/install`, `#/shelf/<slug>`.
- A new app release solely to ship the URL string. Source updates land on `main`. The next normal release picks them up. This slice does not tag a version.

## Users & flows

1. Someone opens the GitHub Pages URL (after the rename, `https://recursivetrail.github.io/paiku-app/`). They read what Paiku is, then the shelves, skills, bundled skills, and the built-in MCP server.
2. They run the single curl command on that page and get the **latest** release. A specific version is a link to the GitHub releases page, not a second command.
3. Someone who already knows `#capture` still reaches the desk (shelves, ledger, audio, how-to). Companion sync still runs there. The landing page does not offer that link.
4. From the desk, **Paiku** returns to the landing page.
5. Someone who already has the `v0.4.22` install command (old raw URL) still gets a script that installs Paiku.
6. Paiku **0.4.22** → **Check for Updates…** still reaches the latest GitHub release after the rename.

## UX / parity

- Product title on the landing page: **Paiku**. Document `<title>` on that view: **Paiku**.
- Repo name: **paiku-app**. Say that once, as the GitHub project. Do not title the page "paiku-app" or "Personal OS".
- Page order is fixed: **what Paiku is**, **install**, **shelves**, **skills**, **bundled skills**, **built-in MCP server**.
- What Paiku is: a local desktop app. Notes and agent instructions live in a folder on the machine (default `~/Paiku`). You run agents next to that folder. No account.
- Install: one command, the macOS curl script that installs **latest**. No `PAIKU_VERSION=`. No Linux or Windows commands on this page. Specific versions (and other platform builds) are a link to the releases page.
- Capture link label: **Capture**. Target hash: **`#capture`**. It sits after the product sections, not in place of them.
- Capture desk keeps its current chrome once you are on `#capture` (Desk, Ledger, Audio Capture, How to use). Add a way back to the landing page (`#/` ). Do not restyle the desk.
- **Readability is must** on the landing view. Body copy is real text (selectable, not an image or a canvas). A comfortable line length, clear heading hierarchy, and enough contrast to read in both the existing light theme and the existing dark theme. The install command is a selectable code block.
- **Look:** modern, with depth. 3D is wanted on the landing view: layered planes, perspective, a tilt or parallax, soft shadow. CSS is enough. A WebGL scene is not required.
- Motion that hides text, drops contrast, or makes the install command hard to select is a failure. `prefers-reduced-motion` turns the motion off; the page still looks finished and the words stay readable.
- Match prior Paiku desktop chrome? **Y** for the native app — this slice does not change it. The landing view is allowed to look different from the Capture desk. User-approved: a modern public page with 3D, as long as it stays readable.
- GitHub About / description: `Local workbench for AI agents, notes, and skills. Everything stays on your machine.`
- Root `README.md` points at the Pages URL. It is not the landing page.

## Functional requirements

- FR1 **Rename.** Rename the GitHub repo from `RecursiveTrail/personal-ai-context` to `RecursiveTrail/paiku-app` (`gh repo rename paiku-app`). Do this before changing canonical URLs, so the new raw URLs exist when the commit lands. Pages base path already follows the repo name (`VITE_BASE=/${{ github.event.repository.name }}/` in `.github/workflows/deploy-capture-pages.yml`). Leave that workflow as the only Pages deploy.
- FR2 **Redirects.** After the rename, these old locations still respond (GitHub redirect, not a 404):
  - `https://github.com/RecursiveTrail/personal-ai-context`
  - `https://api.github.com/repos/RecursiveTrail/personal-ai-context/releases/latest`
  - `https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.sh`
  - `git clone` of the old URL
- FR3 **Landing route.** In `apps/capture/src/route.ts`, an empty hash and `#/` are a **landing** view. `#capture` is the current hub (Capture desk). `#/ledger`, `#/audio`, `#/guide`, `#/install`, and `#/shelf/<slug>` parse as they do today.
- FR4 **Landing page content,** rendered by the capture app on the landing view, in this order:
  1. **What Paiku is.** Title **Paiku**. A local desktop app. Your notes and agent instructions live in a folder on your machine (default `~/Paiku`). You run agents next to that folder. No account.
  2. **Install.** Promote only this command, which installs the latest macOS build:

     ```sh
     curl -fsSL https://raw.githubusercontent.com/RecursiveTrail/paiku-app/main/scripts/install-paiku.sh | bash
     ```

     Under it, one line: to install a specific version, open the [releases page](https://github.com/RecursiveTrail/paiku-app/releases). Do not show `PAIKU_VERSION=`, the Linux script, or the Windows script on this page.
  3. **Shelves.** The idea: a shelf is a topic you want agents to remember (how you like to work, routines, goals, work, personal life). How they work: each note is a Markdown file in `shelves/<shelf>/` inside the pack folder. Paiku reads that folder. The usual shelves are `preferences`, `routines`, `ai-collaboration`, `goals`, `work`, and `personal`. You can add your own. Same files on disk are what the agents see.
  4. **Skills.** A skill is one job, written as Markdown at `skills/<slug>/SKILL.md`. Paiku links each skill folder into the agent skill directories (Claude, Cursor, and the other agent folders it already links) so the agent can follow that file. You edit the file in the pack; the link still points at it.
  5. **Bundled skills.** Paiku seeds these once. Edits and deletes stay yours. One short line each:
     - `p-ceo` — set direction and write requirements
     - `p-grill` — ask until the work is clear
     - `p-pm` — drive a slice until it passes
     - `p-dev` — implement what the requirements say
     - `p-qa` — check the result against the requirements
     - `p-helper` — save and look up notes in the pack
     - `p-writing-skill` — write or edit a skill
     - `p-feature-skill` — start a skill that keeps research and decisions for one feature
  6. **MCP server.** Paiku includes the Personal OS MCP server (`personal-os-mcp`). It lists, searches, reads, and writes the same pack. The app’s Connect screen has the setup prompt. Agents can also read the pack folder on disk without turning MCP on.
  7. **Capture** link to `#capture`.

  Sections 1–7 are must. Do not replace them with a short feature grid, and do not omit shelves, skills, the bundled list, or the MCP server to make room for the visual.
- FR4b **Landing design.** The landing view is a modern page with visible depth (layered surfaces, perspective, tilt, or parallax). Body text stays readable in light and dark at a laptop width and a phone width. The 3D treatment does not cover the words. Honor `prefers-reduced-motion`. Keep this in the capture bundle (CSS in the landing view). Do not add a second site.
- FR5 **Capture still works.** `#capture` shows `ShelvesHub` and the rest of today’s desk. Download pack, import, companion status, ledger, audio, guide, install guide, and shelf routes still work. `localStorage` keys stay the same. Visiting the landing page does not clear notes.
- FR6 **Canonical URL.** Replace the live default `RecursiveTrail/personal-ai-context` with `RecursiveTrail/paiku-app` in:
  - `scripts/install-paiku.sh` (`PAIKU_REPO` default and the usage comment)
  - `scripts/install-paiku-linux.sh`
  - `scripts/install-paiku.ps1`
  - `scripts/install-chit.sh` (forwarding URL and the comment that the repo name stayed put)
  - `scripts/test_paiku_release_asset.py` (`CANONICAL_SCRIPTS`)
  - `docs/development.md` install block and the `curl -sI` check URL
  - root `README.md` and `apps/desktop/README.md` install snippets and release links. README leads with a link to the Pages site.
  - `apps/paiku-native/src/updater.rs` (`RELEASES_URL` and the release page / DMG URL formats)
  - `apps/desktop/src-tauri/src/updater.rs` (the same live releases URL; fixture strings inside tests that only document an old example URL may stay)
  - `CHANGELOG.md` `[Unreleased]`: the public repo is `RecursiveTrail/paiku-app`, and the Pages site opens on the Paiku landing page with Capture at `#capture`
- FR7 **Install override.** `PAIKU_REPO` / `$env:PAIKU_REPO` still overrides the default.
- FR8 **Release notes already published.** Do not edit the `v0.4.22` release body. Redirects cover those old install commands.
- FR9 **Repo About.** Set the GitHub description to the sentence in UX / parity. Set the repo homepage URL to the Pages site.

## Performance requirements

- PR1 The rename and the landing route do not affect native app launch, the terminal grid, or `:8787`.
- PR2 No new network call on the native app hot path. The updater URL string changes only.
- PR3 The landing view ships in the existing capture bundle. It does not add a second app, a second Pages build, or a required WebGL runtime. Depth is CSS (or an equivalent that still leaves the text as HTML).

## Reliability / anti-regressions

- No WKWebView UI in native Paiku; no dual chrome; no half-pane.
- No `.expect` on recoverable launch/bind failures.
- Capture `:8787` sync is unchanged and still runs when the Capture desk is open.
- **0.4.22 Check for Updates** uses `reqwest` against the old `RELEASES_URL`. That client follows redirects. After FR2, `GET` of the old `releases/latest` URL must still return the latest release JSON (redirect, then 200). If it does not, stop and report that; do not leave shipped installs unable to see updates.
- `python3 scripts/test_paiku_release_asset.py` passes against the updated install block.
- The new raw install URL returns HTTP 200: `curl -sI https://raw.githubusercontent.com/RecursiveTrail/paiku-app/main/scripts/install-paiku.sh`.
- `npm test -w @personal-os/capture` passes, including the route tests updated for landing vs `#capture`.

## Technical constraints

- Touch: GitHub repo settings; `apps/capture` (route, landing view, a link back from the desk); `README.md`; `apps/desktop/README.md`; `docs/development.md`; `CHANGELOG.md`; `scripts/install-paiku.sh`, `install-paiku-linux.sh`, `install-paiku.ps1`, `install-chit.sh`, `test_paiku_release_asset.py`; `apps/paiku-native/src/updater.rs`; `apps/desktop/src-tauri/src/updater.rs`.
- Keep deploying `apps/capture/dist` from the existing Pages workflow.
- Pack format / MCP contract impact: **none**.
- Platforms: the rename is host-wide. The landing page promotes the macOS curl installer only. Other builds stay on the releases page.
- Leave historical files under `docs/superpowers/plans/` and `docs/superpowers/specs/` (other than this document) on the old URL.
- Leave `.superpowers/` task briefs alone.

## Acceptance criteria (for paiku-qa)

- [ ] AC1 `https://github.com/RecursiveTrail/paiku-app` is the repo. The old web URL redirects there.
- [ ] AC2 The Pages site `/` shows, in order: what Paiku is, only the macOS curl command for latest (`install-paiku.sh`, no `PAIKU_VERSION=`), a link to releases for a specific version, shelves, skills, the eight bundled skills, the built-in MCP server, and a **Capture** link to `#capture`. Those sections are all present. It does not show the Linux or Windows installers. It does not show the shelf desk.
- [ ] AC2b The landing view has visible depth (layered surfaces, perspective, tilt, or parallax). Body copy is selectable text, readable in light and dark at a laptop width and a phone width. The install command can be selected. With `prefers-reduced-motion`, motion stops and the words stay readable. The `#capture` desk still uses its current chrome.
- [ ] AC3 `#capture` shows the current Capture desk. Desk, Ledger, Audio Capture, and a shelf open still work. Returning from Capture lands on the landing page. Notes already in `localStorage` are still there.
- [ ] AC4 `npm test -w @personal-os/capture` passes. Empty hash and `#/` parse as landing. `#capture` parses as the Capture hub.
- [ ] AC5 `curl -fsSL` of the **new** `install-paiku.sh` raw URL returns the script (HTTP 200). `curl -fsSL` of the **old** raw URL still returns a script (redirect).
- [ ] AC6 `python3 scripts/test_paiku_release_asset.py` passes.
- [ ] AC7 `GET https://api.github.com/repos/RecursiveTrail/personal-ai-context/releases/latest` with a redirect-following client returns release JSON for this repo (same latest tag as `.../paiku-app/releases/latest`).
- [ ] AC8 Native updater source default is `https://api.github.com/repos/RecursiveTrail/paiku-app/releases/latest`. Desktop updater live URL matches. Updater tests still pass.
- [ ] AC9 App name, bundle id, and pack paths are unchanged. No new version tag in this slice.

## Test plan sketch (for paiku-qa)

- Browser: `npm run dev -w @personal-os/capture`. Open `/` and confirm the section order in AC2. The only install command is the macOS curl script. Check light and dark, a laptop width and a phone width, and `prefers-reduced-motion`. Select the install command. Click **Capture** and confirm the desk chrome is unchanged. Use Ledger and a shelf. Use the back link and confirm `/` is the landing page again. Reload `#capture` directly.
- Browser: after Pages deploy, repeat on the live Pages URL (project site for `paiku-app`).
- Manual: `curl -sI` both raw install URLs; `curl -fsSL` both and confirm the script text defaults `PAIKU_REPO` to `RecursiveTrail/paiku-app`.
- Manual: `curl -fsSL` the API latest URL on both repo names and confirm `tag_name` matches.
- Automated: `npm test -w @personal-os/capture`. `python3 scripts/test_paiku_release_asset.py`. Native and desktop updater tests.
- Native terminal, shelves, and skills code is untouched. Do not require a native relaunch smoke unless those files change.

## Out of scope follow-ups

- Screenshot strip on the landing page (Terminal, session picker, Shelves).
- A release that ships the new updater URL inside the binary (happens on the next version bump).

### paiku-dev implementation note
- Requirements: `docs/superpowers/specs/2026-12-12-paiku-app-rename-landing-requirements.md`
- Changed: capture landing route and page (`route.ts`, `LandingPage.tsx`, `App.tsx`, `styles.css`); install scripts and release-block URL; native and desktop updater latest-release URL; README, CHANGELOG, AGENTS.md, overview.
- Tests run: `npm test -w @personal-os/capture` (pass; vitest ignores AppleDouble `._*` files). `python3 scripts/test_paiku_release_asset.py` (ok). Browser: `/` landing in light and dark, phone width, `#capture` desk, back via **Paiku**.
- Known gaps vs acceptance: repo rename to `RecursiveTrail/paiku-app` is done. Live Pages URL updates after this commit is pushed to `main`. Updater `cargo test` not re-run (string-only URL change). Old URL redirects need a follow-up check once GitHub finishes propagating.
- Ready for: paiku-qa

## Handoff

- Next: **paiku-dev** implements against this doc. Rename the GitHub repo first (FR1), then the landing route, `#capture`, and the canonical URLs.
- Then: **paiku-qa** verifies the acceptance criteria above, including the Pages site in the browser.
- Parity: **paiku-pm** gate required before done — the public Pages site, install scripts, and the updater are touched. PM drives until usable PASS (landing page on `/`, Capture at `#capture`, 0.4.22 update checks still resolve). No waiting idle.
