import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

import { App } from "./App";
import { resetRestartStateLatch } from "./lib/restartStateLatch";
import type { Note } from "./lib/tauriApi";

const note = (over: Partial<Note>): Note => ({
  id: "n1",
  title: "Morning routine",
  shelf: "routines",
  tags: ["daily"],
  created: "2026-01-01T00:00:00Z",
  updated: "2026-01-01T00:00:00Z",
  body: "Coffee first.",
  path: "routines/morning.md",
  ...over,
});

function renderApp(initialPath = "/shelves") {
  return render(
    <MemoryRouter initialEntries={[initialPath]}>
      <App />
    </MemoryRouter>,
  );
}

let notes: Note[];
let termCounter: number;

async function defaultInvoke(cmd: string, args: any) {
  switch (cmd) {
    case "list_shelves":
      return ["goals", "routines"];
    case "list_notes":
      return args.shelf ? notes.filter((n) => n.shelf === args.shelf) : notes;
    case "get_note":
      return notes.find((n) => n.id === args.idOrPath) ?? null;
    case "upsert_note": {
      const saved = note({ ...args.input, id: args.input.id ?? "n3", path: "x.md" });
      notes = [...notes.filter((n) => n.id !== saved.id), saved];
      return saved;
    }
    case "delete_note":
      notes = notes.filter((n) => n.id !== args.idOrPath);
      return true;
    case "list_skills":
      return [];
    case "get_skill":
      return null;
    case "mcp_connect_info":
      return {
        mcpBinary: "/bin/personal-os-mcp",
        packPath: "/Users/me/Paiku",
      };
    case "terminal_list":
      return [];
    case "terminal_create": {
      termCounter += 1;
      return { id: `term_${termCounter}`, title: `Terminal ${termCounter}` };
    }
    case "get_terminal_prefs":
    case "clear_workspace_folder":
      return {
        workspaceCwd: null,
        fileTreeOpen: true,
        theme: {
          preset: "default",
          fontFamily: "monospace",
          fontSize: 15,
          foreground: "#4c4f69",
          background: "#eff1f5",
          cursor: "#dc8a78",
        },
      };
    case "set_terminal_prefs":
      return args.prefs;
    case "pick_workspace_folder":
      return "/tmp/ws";
    case "terminal_write":
    case "terminal_cd":
    case "terminal_resize":
    case "terminal_close":
    case "terminal_surface_paste":
      return undefined;
    case "terminal_surface_set_bounds":
      return false;
    case "list_workspace_dir":
      return [];
    case "read_workspace_file":
      return { kind: "text", path: "", content: "" };
    case "check_for_updates":
      return { status: "upToDate", current: "0.1.6", latest: "0.1.6" };
    case "take_restart_state":
      return null;
    default:
      throw new Error(`unexpected ${cmd}`);
  }
}

beforeEach(() => {
  notes = [note({}), note({ id: "n2", title: "Goals 2026", shelf: "goals", path: "goals/g.md" })];
  termCounter = 0;
  resetRestartStateLatch();
  invoke.mockReset();
  invoke.mockImplementation(defaultInvoke);
});

afterEach(cleanup);

describe("launch update banner", () => {
  it("shows a banner when check_for_updates returns available", async () => {
    invoke.mockImplementation(async (cmd: string, args: any) => {
      if (cmd === "check_for_updates") {
        return {
          status: "available",
          current: "0.1.6",
          latest: "0.1.7",
          notes: null,
          assetName: "Paiku_0.1.7_aarch64.dmg",
          assetUrl: "https://example.com/a.dmg",
          assetDigest: null,
        };
      }
      return defaultInvoke(cmd, args);
    });
    renderApp();
    expect(await screen.findByRole("button", { name: "View" })).toBeTruthy();
    expect(screen.getByText(/Update available: 0\.1\.7/)).toBeTruthy();
  });

  it("opens the update dialog from View and dismisses for the session", async () => {
    invoke.mockImplementation(async (cmd: string, args: any) => {
      if (cmd === "check_for_updates") {
        return {
          status: "available",
          current: "0.1.6",
          latest: "0.1.7",
          notes: null,
          assetName: "Paiku_0.1.7_aarch64.dmg",
          assetUrl: "https://example.com/a.dmg",
          assetDigest: null,
        };
      }
      return defaultInvoke(cmd, args);
    });
    renderApp();
    fireEvent.click(await screen.findByRole("button", { name: "View" }));
    expect(await screen.findByRole("dialog", { name: /check for updates/i })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "View" })).toBeNull());
  });
});

describe("restart state restore", () => {
  it("navigates to saved route and bootstraps terminal tabs", async () => {
    invoke.mockImplementation(async (cmd: string, args: any) => {
      if (cmd === "take_restart_state") {
        return {
          version: 1,
          route: "/terminal",
          terminals: [
            { title: "Build", cwd: "/tmp/a" },
            { title: "Logs", cwd: "/tmp/b" },
          ],
          activeIndex: 0,
          savedAt: "2026-12-06T06:00:00.000Z",
        };
      }
      return defaultInvoke(cmd, args);
    });
    renderApp("/");
    expect(await screen.findByRole("tab", { name: "Build" })).toBeTruthy();
    expect(screen.getByRole("tab", { name: "Logs" })).toBeTruthy();
    expect(screen.getByRole("region", { name: "Terminal" })).toBeTruthy();
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("terminal_cd", { id: "term_1", path: "/tmp/a" }),
    );
    expect(invoke).toHaveBeenCalledWith("terminal_cd", { id: "term_2", path: "/tmp/b" });
  });

  it("reuses the first take_restart_state across remount (StrictMode)", async () => {
    let takeCount = 0;
    invoke.mockImplementation(async (cmd: string, args: any) => {
      if (cmd === "take_restart_state") {
        takeCount += 1;
        if (takeCount === 1) {
          return {
            version: 1,
            route: "/terminal",
            terminals: [
              { title: "Build", cwd: "/tmp/a" },
              { title: "Logs", cwd: "/tmp/b" },
            ],
            activeIndex: 0,
            savedAt: "2026-12-06T06:00:00.000Z",
          };
        }
        return null;
      }
      return defaultInvoke(cmd, args);
    });

    const first = renderApp("/");
    expect(await screen.findByRole("tab", { name: "Build" })).toBeTruthy();
    first.unmount();

    renderApp("/");
    expect(await screen.findByRole("tab", { name: "Build" })).toBeTruthy();
    expect(screen.getByRole("tab", { name: "Logs" })).toBeTruthy();
    expect(takeCount).toBe(1);
  });
});

describe("desk", () => {
  it("lists shelves and notes, and filters by shelf", async () => {
    renderApp();
    expect(await screen.findByText("Morning routine")).toBeTruthy();
    expect(screen.getByText("Goals 2026")).toBeTruthy();
    const shelvesNav = screen.getByRole("navigation", { name: "Shelves" });
    expect(shelvesNav.querySelector('button[aria-pressed]')?.textContent).toBeTruthy();
    const goalsShelf = Array.from(shelvesNav.querySelectorAll("button")).find(
      (b) => b.textContent === "goals",
    );
    expect(goalsShelf).toBeTruthy();

    fireEvent.click(goalsShelf!);
    await waitFor(() => expect(screen.queryByText("Morning routine")).toBeNull());
    expect(invoke).toHaveBeenCalledWith("list_notes", { shelf: "goals" });
  });

  it("opens a note in the editor and saves edits via upsert_note", async () => {
    renderApp();
    fireEvent.click(await screen.findByText("Morning routine"));
    const body = (await screen.findByLabelText("Body")) as HTMLTextAreaElement;
    expect(body.value).toBe("Coffee first.");

    fireEvent.change(body, { target: { value: "Tea first." } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("upsert_note", {
        input: { id: "n1", title: "Morning routine", shelf: "routines", body: "Tea first.", tags: ["daily"] },
      }),
    );
  });

  it("creates a new note without an id", async () => {
    renderApp();
    fireEvent.click(await screen.findByRole("button", { name: "New note" }));
    fireEvent.change(await screen.findByLabelText("Title"), { target: { value: "Fresh" } });
    fireEvent.change(screen.getByLabelText("Shelf"), { target: { value: "ideas" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("upsert_note", {
        input: { id: undefined, title: "Fresh", shelf: "ideas", body: "", tags: [] },
      }),
    );
  });

  it("deletes a note after confirmation", async () => {
    renderApp();
    fireEvent.click(await screen.findByText("Morning routine"));
    fireEvent.click(await screen.findByRole("button", { name: "Delete" }));
    expect(await screen.findByRole("dialog", { name: /delete note/i })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Confirm delete" }));

    await waitFor(() => expect(invoke).toHaveBeenCalledWith("delete_note", { idOrPath: "n1" }));
    await waitFor(() => expect(screen.queryByText("Morning routine")).toBeNull());
  });

  it("shows backend errors", async () => {
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "mcp_connect_info") {
        return {
          mcpBinary: "/bin/personal-os-mcp",
          packPath: "/Users/me/Paiku",
        };
      }
      if (cmd === "get_terminal_prefs") {
        return {
          workspaceCwd: null,
          fileTreeOpen: true,
          theme: {
            preset: "default",
            fontFamily: "monospace",
            fontSize: 15,
            foreground: "#4c4f69",
            background: "#eff1f5",
            cursor: "#dc8a78",
          },
        };
      }
      throw new Error("pack unavailable");
    });
    renderApp();
    expect((await screen.findByRole("alert")).textContent).toContain("pack unavailable");
  });

  it("does not show pending approval UI", async () => {
    renderApp();
    await screen.findByText("Morning routine");
    expect(screen.queryByLabelText(/pending approvals/i)).toBeNull();
    expect(screen.queryByText(/pending approval/i)).toBeNull();
  });

  it("navigates to MCP and Shelves", async () => {
    renderApp("/shelves");
    await screen.findByText("Morning routine");
    fireEvent.click(screen.getByRole("link", { name: "MCP" }));
    expect(await screen.findByRole("region", { name: "MCP" })).toBeTruthy();
    expect(screen.getByText(/wire up personal os mcp/i)).toBeTruthy();
    expect(screen.queryByText("Morning routine")).toBeNull();
    fireEvent.click(screen.getByRole("link", { name: "Shelves" }));
    expect(await screen.findByText("Morning routine")).toBeTruthy();
  });

  it("navigates to Skills", async () => {
    renderApp("/shelves");
    await screen.findByText("Morning routine");
    fireEvent.click(screen.getByRole("link", { name: "Skills" }));
    expect(await screen.findByRole("region", { name: "Skills" })).toBeTruthy();
    expect(screen.getByText(/select a skill or create a new one/i)).toBeTruthy();
  });

  it("launches on Terminal by default", async () => {
    renderApp("/");
    expect(await screen.findByRole("region", { name: "Terminal" })).toBeTruthy();
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("terminal_create", { cols: 80, rows: 24 }));
  });

  it("does not create a terminal session until Terminal is first visited", async () => {
    renderApp("/shelves");
    await screen.findByText("Morning routine");
    await new Promise((r) => setTimeout(r, 20));
    const cmds = () => invoke.mock.calls.map(([cmd]) => cmd);
    expect(cmds()).not.toContain("terminal_create");
    expect(cmds()).not.toContain("terminal_list");
    fireEvent.click(screen.getByRole("link", { name: "Terminal" }));
    await waitFor(() => expect(cmds()).toContain("terminal_create"));
  });

  it("keeps Terminal mounted when leaving the page", async () => {
    renderApp("/terminal");
    await screen.findByRole("region", { name: "Terminal" });
    fireEvent.click(screen.getByRole("link", { name: "Shelves" }));
    await screen.findByText("Morning routine");
    expect(screen.getByRole("region", { name: "Terminal", hidden: true })).toBeTruthy();
  });

  it("nav Shelves returns to the desk", async () => {
    renderApp("/connect");
    fireEvent.click(screen.getByRole("link", { name: "Shelves" }));
    expect(await screen.findByText("Morning routine")).toBeTruthy();
  });

  it("shows workspace folder and terminal tabs in the topbar on Terminal", async () => {
    renderApp("/terminal");
    expect(await screen.findByRole("tab", { name: "Terminal 1" })).toBeTruthy();
    expect(screen.getByTestId("terminal-cwd")).toBeTruthy();
    expect(screen.queryByRole("heading", { name: "Paiku" })).toBeNull();
    expect(screen.queryByText(/local consciousness layer/i)).toBeNull();
  });
});
