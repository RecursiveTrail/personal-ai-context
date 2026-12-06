# Connect MCP setup prompt

Date: 2026-12-06  
Status: approved for planning  
Scope: desktop app (`apps/desktop`) Connect page only

## Goal

Connect MCP leads with a **copyable setup prompt** so users can paste into Claude, Cursor CLI, or Antigravity and have the agent configure Personal OS MCP without hand-editing JSON. The existing Cursor JSON snippet remains available as a secondary, collapsed fallback.

## Decisions

| Choice | Decision |
|--------|----------|
| Prompt shape | One universal prompt (not per-tool variants) |
| Page layout | Prompt primary; Cursor MCP JSON in collapsed `<details>` |
| Paths | Same `mcp_connect_info` as today (`mcpBinary`, `packPath`); no new Tauri commands |
| Copy actions | Separate **Copy prompt** and **Copy JSON**, each with independent short “Copied” feedback |
| Out of scope | Writing config to disk, tool-specific prompt branches, Claude/Codex JSON templates, pack-path editing |

## UI

1. Lead: short line that users can copy the prompt into Claude, Cursor CLI, or Antigravity to wire up Personal OS MCP.
2. Primary block: filled-in setup prompt in a `<pre>`, plus **Copy prompt**.
3. Secondary: `<details>` summary **Cursor MCP JSON** containing today’s `mcpServers` snippet and **Copy JSON**.
4. Error path unchanged: failed `mcp_connect_info` shows an alert; hide copy UI until resolved.

Visual style matches the existing Connect page (reuse `.connect-snippet` / `.connect-actions`; light CSS for the details secondary block).

## Prompt template

Pure frontend helper (e.g. `mcpSetupPrompt(info)` next to `cursorMcpSnippet`) fills absolute paths:

```text
Configure Personal OS as a local MCP server for this machine.

Add an MCP server named "personal-os" that runs:
  command: <mcpBinary>
  args: ["--pack", "<packPath>"]

Use whatever MCP config your tool expects (Claude Code, Cursor CLI, Antigravity, etc.). Prefer the tool’s normal MCP setup flow over asking me to edit JSON by hand. Confirm when the server is registered.
```

JSON continues to come from `cursorMcpSnippet(info)`.

## Data / API

No backend changes. Reuse:

```ts
type McpConnectInfo = {
  mcpBinary: string;
  packPath: string;
};
```

## Tests

- Unit: `mcpSetupPrompt` includes binary path, pack path, and server name `personal-os`.
- React (`ConnectMcp.test.tsx`):
  - Prompt text and **Copy prompt** visible after load.
  - Copy prompt writes the prompt string (not JSON) to the clipboard.
  - JSON still copyable from the details section.
  - Error path: no copy buttons when invoke fails.

## Docs touch

- Update `apps/desktop/README.md` Connect section: prompt-first, JSON secondary.
- Changelog Unreleased note when shipping.

## Non-goals

- Auto-detecting or writing Claude / Cursor / Antigravity config files.
- Per-client tabs or separate prompt variants.
- Pack-format or MCP server protocol changes.
