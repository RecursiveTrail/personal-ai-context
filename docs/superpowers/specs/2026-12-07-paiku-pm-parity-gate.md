# paiku-pm parity gate — native rewrite

- Slice: Terminal chrome + usable basics
- Date: 2026-12-07 (CEO rejection — revoke conditional PASS)

### paiku-pm parity gate
- Slice: P0 usable Terminal / UX parity
- Features touched: app chrome, Terminal toolbar/tabs/footer, Open workspace
- Checklist items verified:
  - [ ] Cream Paiku chrome (not raw stacked NSButtons)
  - [ ] Feels like today’s Paiku (deskNav + soft header) — **FAIL**
  - [ ] Open… / Clear reliable — **FAIL / flaky**
  - [ ] No junk footer strip — **FAIL** (Open/Copy Path/Copy Abs row)
  - [x] Nav labels Terminal | Shelves | Skills | MCP (labels only)
- UX checks: [x] single chrome  [ ] no half-pane  [ ] cream parity  [ ] labels match **as product**
- Anti-regressions clear: [x] no WKWebView — **but novelty chrome is present**
- Gaps / follow-ups (P0 — block done):
  1. **Rebuild chrome to match today’s Paiku** — text nav links, soft cream bar, workspace name + tabs in header; not three rows of system pill buttons
  2. Remove tree action footer strip; use context menu / in-tree actions like current FileTree
  3. Make Open… apply workspace every time (no session fight with old desktop builds)
  4. One running Paiku only during QA
- Verdict: **FAIL**

Prior “CONDITIONAL PASS” is **revoked**. Product is not shippable / not “usable for once” by CEO standard.
