# Agent knowledge base

Agent-facing guidance for Personal Context OS. Start from root [`AGENTS.md`](../../AGENTS.md), then open the file that matches the task.

| File | Open when you need… |
|------|---------------------|
| [`overview.md`](overview.md) | Product shape, package responsibilities, Paiku native vs Tauri, V1 boundaries |
| [`workflows.md`](workflows.md) | Capture → pack → MCP, Capture ↔ Paiku sync, contract changes, shelves, MCP ops |
| [`paiku-terminal.md`](paiku-terminal.md) | **Required before Terminal/Ghostty/chrome work** — native + Tauri invariants, Open ANR rules, build commands |
| [`paiku-native-feature-inventory.md`](paiku-native-feature-inventory.md) | **QA/PM acceptance source of truth** — native usable feature inventory vs prior Paiku (PASS/FAIL/UNKNOWN) |
| [`paiku-claude-sessions.md`](paiku-claude-sessions.md) | Maintenance notes: Claude session registry, ⌘⇧O picker, Claude hook, subagent badge; how to add Codex |
| [`paiku-design-tokens.md`](paiku-design-tokens.md) | Cream/ink/accent/term + spacing/type tokens for native chrome |
| [`conventions.md`](conventions.md) | Commands, entry points, tests, fixtures, changelog habits |
| [`keeping-docs-current.md`](keeping-docs-current.md) | When and how to update agent docs |

Pipeline skills (Cursor): `.cursor/skills/paiku-owner`, `paiku-dev`, `paiku-qa`, `paiku-pm`.

Canonical product docs live under [`docs/`](../). Prefer editing those for architecture, pack format, MCP/API, and development procedures; keep this folder short and agent-oriented.
