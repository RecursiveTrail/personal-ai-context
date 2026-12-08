# Paiku 0.4.14 — Release Requirements

**Date:** 2026-12-08  
**Owner:** paiku-owner  
**Status:** Shipped **0.4.14** (tag `v0.4.14`)  
**Prior:** Typing-crash QA **PASS** on `/tmp/PaikuUx.app` hotfix; `v0.4.13` already published — **do not retag**

## Goals

Ship **0.4.14** with typing-crash hotfix (full key monitor KeyDown|KeyUp|FlagsChanged; one path; clipboard hot-path no modal; CString lifetime / serialized completes).

## Do

1. Bump `apps/paiku-native` → **0.4.14** (+ lock).
2. CHANGELOG `[0.4.14]` Fixed: Terminal typing abort (key monitor + clipboard OSC safety).
3. AGENTS.md / agent-kb deltas as needed (PM same-turn rule).
4. Commit, tag `v0.4.14`, push, `gh release` + `Paiku_native_aarch64.dmg`.
5. Install/sign `/Applications/Paiku.app` @ 0.4.14.

## Acceptance

- [x] Release URL live with DMG
- [x] Applications = 0.4.14 codesigned
- [x] Gate PASS
