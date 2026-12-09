# Paiku 0.4.15 — Release Requirements

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Shipping / shipped **0.4.15**  
**User:** Pre-approved ship **after terminal scroll is fixed** (2026-12-08). Prior false “done” was not approval.  
**Prior:** `v0.4.14` published — ship **0.4.15** (do not retag)  
**Gate before ship:** scroll requirements QA AC1–AC4 PASS (`2026-12-08-paiku-native-vt-terminal-scroll-requirements.md`) + existing libghostty-vt engine

## Goals

Ship product Terminal = **PtyHub + libghostty-vt + AppKit** with **working scrollback wheel/trackpad** (Metal surface opt-in `PAIKU_GHOSTTY=1` only).

## Do

1. Confirm scroll QA PASS on `/tmp/PaikuVt.app`.
2. Bump `apps/paiku-native` → **0.4.15** (+ lock).
3. CHANGELOG `[0.4.15]`: libghostty-vt default; Metal not default; terminal scroll/scrollback; no Chromium.
4. AGENTS.md / `docs/agent-kb/paiku-terminal.md` + inventory: libghostty-vt product default + scroll; clear P0-RELEASE.
5. Commit, tag `v0.4.15`, push, `gh release` + `Paiku_native_aarch64.dmg`.
6. Install/sign `/Applications/Paiku.app` @ 0.4.15.

## Acceptance

- [ ] Release URL + DMG
- [ ] Applications = 0.4.15
- [ ] Gate PASS / ship lock lifted
