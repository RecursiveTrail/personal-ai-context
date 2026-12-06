# Connect MCP Setup Prompt Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make Connect MCP prompt-first: a filled-in universal setup prompt with Copy, and Cursor JSON collapsed as a secondary fallback.

**Architecture:** Pure string helper `mcpSetupPrompt(info)` builds the prompt from existing `mcp_connect_info`. `ConnectMcp` shows the prompt as primary UI and keeps `cursorMcpSnippet` JSON inside a collapsed `<details>`. No Tauri or pack-format changes. Spec: `docs/superpowers/specs/2026-12-06-connect-mcp-setup-prompt-design.md`.

**Tech Stack:** React 19 + Vitest (`apps/desktop/src`); existing Tauri `mcp_connect_info`.

## Global Constraints

- One universal prompt (Claude / Cursor CLI / Antigravity); no per-tool branches.
- Prompt primary; Cursor MCP JSON secondary in collapsed `<details>`.
- Reuse `mcpBinary` / `packPath` from `mcp_connect_info`; no new Tauri commands.
- Separate **Copy prompt** and **Copy JSON** with independent “Copied” feedback.
- Do not write MCP config to disk; do not invent paths.
- Do not edit `AGENTS.md` / `docs/agent-kb/` until asked after the last task.
- Ignore `._*` AppleDouble files under `apps/desktop` if they appear on exFAT.

## File structure

| Path | Role |
| --- | --- |
| `apps/desktop/src/lib/mcpSetupPrompt.ts` | Build universal setup prompt from `McpConnectInfo` |
| `apps/desktop/src/lib/mcpSetupPrompt.test.ts` | Unit tests for the prompt helper |
| `apps/desktop/src/lib/cursorMcpSnippet.ts` | Unchanged JSON helper (still used by Connect UI) |
| `apps/desktop/src/components/ConnectMcp.tsx` | Prompt-first Connect page |
| `apps/desktop/src/components/ConnectMcp.test.tsx` | UI / clipboard tests |
| `apps/desktop/src/App.css` | Styles for prompt height + JSON details |
| `apps/desktop/README.md` | Connect / Cursor MCP docs |
| `CHANGELOG.md` | Unreleased note |

---

### Task 1: `mcpSetupPrompt` helper (TDD)

**Files:**
- Create: `apps/desktop/src/lib/mcpSetupPrompt.ts`
- Create: `apps/desktop/src/lib/mcpSetupPrompt.test.ts`

**Interfaces:**
- Consumes: `McpConnectInfo` from `./tauriApi` (`{ mcpBinary: string; packPath: string }`)
- Produces: `export function mcpSetupPrompt(info: McpConnectInfo): string`

- [ ] **Step 1: Write the failing test**

Create `apps/desktop/src/lib/mcpSetupPrompt.test.ts`:

```ts
import { describe, expect, it } from "vitest";
import { mcpSetupPrompt } from "./mcpSetupPrompt";

describe("mcpSetupPrompt", () => {
  it("includes binary, pack path, and personal-os server name", () => {
    const text = mcpSetupPrompt({
      mcpBinary: "/Apps/Paiku.app/Contents/MacOS/personal-os-mcp",
      packPath: "/Users/me/.personal-os/personal-os",
    });
    expect(text).toContain("personal-os");
    expect(text).toContain("/Apps/Paiku.app/Contents/MacOS/personal-os-mcp");
    expect(text).toContain("/Users/me/.personal-os/personal-os");
    expect(text).toContain('--pack');
    expect(text).toMatch(/Claude Code|Cursor CLI|Antigravity/);
    expect(text).not.toContain("mcpServers");
  });
});
```

- [ ] **Step 2: Run test to verify it fails**

```sh
npm test -w @personal-os/desktop -- --run src/lib/mcpSetupPrompt.test.ts
```

Expected: FAIL (module not found / `mcpSetupPrompt` not exported)

- [ ] **Step 3: Write minimal implementation**

Create `apps/desktop/src/lib/mcpSetupPrompt.ts`:

```ts
import type { McpConnectInfo } from "./tauriApi";

/** Universal agent prompt to configure Personal OS MCP without hand-editing JSON. */
export function mcpSetupPrompt(info: McpConnectInfo): string {
  return [
    "Configure Personal OS as a local MCP server for this machine.",
    "",
    'Add an MCP server named "personal-os" that runs:',
    `  command: ${info.mcpBinary}`,
    `  args: ["--pack", "${info.packPath}"]`,
    "",
    "Use whatever MCP config your tool expects (Claude Code, Cursor CLI, Antigravity, etc.). Prefer the tool’s normal MCP setup flow over asking me to edit JSON by hand. Confirm when the server is registered.",
  ].join("\n");
}
```

- [ ] **Step 4: Run test to verify it passes**

```sh
npm test -w @personal-os/desktop -- --run src/lib/mcpSetupPrompt.test.ts
```

Expected: PASS (1 test)

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src/lib/mcpSetupPrompt.ts apps/desktop/src/lib/mcpSetupPrompt.test.ts
git commit -m "$(cat <<'EOF'
Add mcpSetupPrompt helper for Connect MCP.

EOF
)"
```

---

### Task 2: Connect page UI (prompt primary, JSON secondary)

**Files:**
- Modify: `apps/desktop/src/components/ConnectMcp.tsx`
- Modify: `apps/desktop/src/components/ConnectMcp.test.tsx`
- Modify: `apps/desktop/src/App.css` (`.connect-snippet` max-height for prompt; `.connect-json` details styles)

**Interfaces:**
- Consumes: `mcpSetupPrompt(info)`, `cursorMcpSnippet(info)`, `mcpConnectInfo()`
- Produces: Connect page with **Copy prompt** / **Copy JSON**; lead copy updated per spec

- [ ] **Step 1: Rewrite failing ConnectMcp tests**

Replace `apps/desktop/src/components/ConnectMcp.test.tsx` with:

```ts
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
}));

import { ConnectMcp } from "./ConnectMcp";

beforeEach(() => {
  invoke.mockReset();
  Object.assign(navigator, {
    clipboard: { writeText: vi.fn().mockResolvedValue(undefined) },
  });
});
afterEach(() => cleanup());

describe("ConnectMcp", () => {
  it("shows setup prompt and Copy prompt; JSON is secondary", async () => {
    invoke.mockResolvedValue({
      mcpBinary: "/Apps/Paiku.app/Contents/MacOS/personal-os-mcp",
      packPath: "/Users/me/.personal-os/personal-os",
    });
    render(<ConnectMcp />);
    expect(
      await screen.findByText(/copy this prompt into claude, cursor cli, or antigravity/i),
    ).toBeTruthy();
    expect(screen.getByText(/Configure Personal OS as a local MCP server/i)).toBeTruthy();
    expect(screen.getByRole("button", { name: /copy prompt/i })).toBeTruthy();
    expect(screen.getByText(/cursor mcp json/i)).toBeTruthy();
    expect(screen.queryByText(/Approve/i)).toBeNull();
  });

  it("copies the setup prompt on Copy prompt", async () => {
    invoke.mockResolvedValue({
      mcpBinary: "/bin/personal-os-mcp",
      packPath: "/pack",
    });
    render(<ConnectMcp />);
    fireEvent.click(await screen.findByRole("button", { name: /copy prompt/i }));
    await waitFor(() => {
      expect(navigator.clipboard.writeText).toHaveBeenCalled();
      const arg = (navigator.clipboard.writeText as ReturnType<typeof vi.fn>).mock
        .calls[0][0] as string;
      expect(arg).toContain("Configure Personal OS");
      expect(arg).toContain("/bin/personal-os-mcp");
      expect(arg).toContain("/pack");
      expect(arg).not.toContain("mcpServers");
    });
  });

  it("copies JSON from the secondary details section", async () => {
    invoke.mockResolvedValue({
      mcpBinary: "/bin/personal-os-mcp",
      packPath: "/pack",
    });
    render(<ConnectMcp />);
    fireEvent.click(await screen.findByRole("button", { name: /copy json/i }));
    await waitFor(() => {
      const arg = (navigator.clipboard.writeText as ReturnType<typeof vi.fn>).mock
        .calls[0][0] as string;
      expect(arg).toContain("mcpServers");
      expect(arg).toContain("/bin/personal-os-mcp");
      expect(arg).toContain("/pack");
    });
  });

  it("shows error and no copy buttons when invoke fails", async () => {
    invoke.mockRejectedValue("personal-os-mcp not found at /x/personal-os-mcp");
    render(<ConnectMcp />);
    await waitFor(() => {
      expect(screen.getByRole("alert").textContent).toMatch(/not found/i);
    });
    expect(screen.queryByRole("button", { name: /copy prompt/i })).toBeNull();
    expect(screen.queryByRole("button", { name: /copy json/i })).toBeNull();
  });
});
```

- [ ] **Step 2: Run tests to verify they fail**

```sh
npm test -w @personal-os/desktop -- --run src/components/ConnectMcp.test.tsx
```

Expected: FAIL on new lead / Copy prompt / Copy JSON expectations

- [ ] **Step 3: Implement ConnectMcp + CSS**

Replace `apps/desktop/src/components/ConnectMcp.tsx` with:

```tsx
import { useEffect, useState } from "react";
import { cursorMcpSnippet } from "../lib/cursorMcpSnippet";
import { mcpSetupPrompt } from "../lib/mcpSetupPrompt";
import { mcpConnectInfo, type McpConnectInfo } from "../lib/tauriApi";

export function ConnectMcp() {
  const [info, setInfo] = useState<McpConnectInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copiedPrompt, setCopiedPrompt] = useState(false);
  const [copiedJson, setCopiedJson] = useState(false);

  useEffect(() => {
    let cancelled = false;
    void mcpConnectInfo()
      .then((value) => {
        if (!cancelled) {
          setInfo(value);
          setError(null);
        }
      })
      .catch((e) => {
        if (!cancelled) {
          setInfo(null);
          setError(String(e));
        }
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const prompt = info ? mcpSetupPrompt(info) : "";
  const snippet = info ? cursorMcpSnippet(info) : "";

  const copyPrompt = async () => {
    if (!prompt) return;
    await navigator.clipboard.writeText(prompt);
    setCopiedPrompt(true);
    window.setTimeout(() => setCopiedPrompt(false), 1500);
  };

  const copyJson = async () => {
    if (!snippet) return;
    await navigator.clipboard.writeText(snippet);
    setCopiedJson(true);
    window.setTimeout(() => setCopiedJson(false), 1500);
  };

  return (
    <section className="connect-page" aria-label="Connect MCP">
      <p className="connect-lead">
        Copy this prompt into Claude, Cursor CLI, or Antigravity to wire up Personal OS MCP.
      </p>
      {error ? (
        <p role="alert" className="error">
          {error}
        </p>
      ) : null}
      {info ? (
        <>
          <pre className="connect-snippet connect-prompt">{prompt}</pre>
          <div className="connect-actions">
            <button type="button" onClick={() => void copyPrompt()}>
              {copiedPrompt ? "Copied" : "Copy prompt"}
            </button>
          </div>
          <details className="connect-json">
            <summary>Cursor MCP JSON</summary>
            <pre className="connect-snippet">{snippet}</pre>
            <div className="connect-actions">
              <button type="button" onClick={() => void copyJson()}>
                {copiedJson ? "Copied" : "Copy JSON"}
              </button>
            </div>
          </details>
        </>
      ) : null}
    </section>
  );
}
```

In `apps/desktop/src/App.css`, keep existing `.connect-*` rules and add/adjust:

```css
.connect-snippet.connect-prompt {
  max-height: 18rem;
  white-space: pre-wrap;
}
.connect-json {
  margin-top: 8px;
  border-top: 1px solid var(--line);
  padding-top: 12px;
}
.connect-json summary {
  cursor: pointer;
  color: var(--ink-muted);
  font-size: 0.95rem;
  margin-bottom: 8px;
}
.connect-json .connect-snippet {
  max-height: 12rem;
}
.connect-json .connect-actions {
  margin-top: 8px;
}
```

- [ ] **Step 4: Run Connect + App tests**

```sh
npm test -w @personal-os/desktop -- --run src/components/ConnectMcp.test.tsx src/App.test.tsx
```

Expected: all PASS. If `App.test.tsx` still asserts old Connect lead (`/point cursor at this pack/i`), update that assertion to the new lead (or to `/wire up personal os mcp/i`).

- [ ] **Step 5: Commit**

```bash
git add apps/desktop/src/components/ConnectMcp.tsx apps/desktop/src/components/ConnectMcp.test.tsx apps/desktop/src/App.css apps/desktop/src/App.test.tsx
git commit -m "$(cat <<'EOF'
Show Connect MCP setup prompt with JSON fallback.

EOF
)"
```

---

### Task 3: README + changelog

**Files:**
- Modify: `apps/desktop/README.md` (route table, Connect bullet, `## Cursor MCP` section)
- Modify: `CHANGELOG.md` (`## [Unreleased]` → `### Added` or `### Changed`)

**Interfaces:**
- Consumes: shipped Connect UI behavior from Task 2
- Produces: docs that describe prompt-first Connect; JSON secondary

- [ ] **Step 1: Update README Connect mentions**

In the routes table, set `#/connect` description to mention the setup prompt (JSON secondary).

Update the **Connect MCP** bullet to: full page with a copyable setup prompt for Claude / Cursor CLI / Antigravity; Cursor `mcpServers` JSON remains under a collapsed section.

Under `## Cursor MCP`, add one sentence before the JSON example: Connect leads with a copyable agent prompt; the JSON below is the Cursor settings fallback (paths filled in-app).

- [ ] **Step 2: Changelog Unreleased**

Under `## [Unreleased]` → `### Added` (create the heading if missing next to existing Fixed/Added):

```markdown
- Paiku **Connect MCP**: copyable setup prompt for Claude / Cursor CLI / Antigravity; Cursor `mcpServers` JSON moved to a collapsed secondary section.
```

- [ ] **Step 3: Run full desktop test suite**

```sh
npm test -w @personal-os/desktop -- --run
```

Expected: all existing desktop tests PASS (including `mcpSetupPrompt` + Connect).

- [ ] **Step 4: Commit**

```bash
git add apps/desktop/README.md CHANGELOG.md
git commit -m "$(cat <<'EOF'
Document Connect MCP setup prompt.

EOF
)"
```

- [ ] **Step 5: Stop and ask about agent docs**

Ask whether to update `AGENTS.md` and/or `docs/agent-kb/` (short note that Connect is prompt-first). Do not edit those files unless the user says yes.

---

## Spec coverage checklist

| Spec requirement | Task |
| --- | --- |
| Universal prompt template with paths | Task 1 |
| Prompt primary + Copy prompt | Task 2 |
| JSON in collapsed details + Copy JSON | Task 2 |
| Independent copied feedback | Task 2 |
| Error path unchanged | Task 2 |
| No new Tauri commands | (all tasks — frontend only) |
| README + changelog | Task 3 |
