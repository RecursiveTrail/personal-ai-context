import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
const listen = vi.fn(async (_event: string, _cb: (e: { payload: unknown }) => void) => () => {});
vi.mock("@tauri-apps/api/event", () => ({
  listen: (event: string, cb: (e: { payload: unknown }) => void) => listen(event, cb),
}));

import { App } from "./App";
import { listenTerminalViewPrefs } from "./lib/terminalEvents";
import {
  deleteSkill,
  getSkill,
  listSkills,
  terminalInsertText,
  upsertSkill,
  type Note,
  type Skill,
  type ViewPrefs,
} from "./lib/tauriApi";

const skill = (over: Partial<Skill> = {}): Skill => ({
  id: "skill_1",
  title: "Code review",
  tags: ["review"],
  created: "2026-01-01T00:00:00Z",
  updated: "2026-01-01T00:00:00Z",
  body: "Review carefully.",
  path: "skills/code-review.md",
  ...over,
});

const defaultView: ViewPrefs = {
  showAppHeader: true,
  showTerminalHeader: true,
  showExplorerPanel: true,
};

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

function renderApp(initialPath = "/") {
  return render(
    <MemoryRouter initialEntries={[initialPath]}>
      <App />
    </MemoryRouter>,
  );
}

let notes: Note[];
let skills: Skill[];
let viewPrefs: ViewPrefs;

beforeEach(() => {
  notes = [note({}), note({ id: "n2", title: "Goals 2026", shelf: "goals", path: "goals/g.md" })];
  skills = [skill()];
  viewPrefs = defaultView;
  listen.mockClear();
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: any) => {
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
      case "mcp_connect_info":
        return {
          mcpBinary: "/bin/personal-os-mcp",
          packPath: "/Users/me/.personal-os/personal-os",
        };
      case "terminal_list":
        return [];
      case "terminal_create":
        return { id: "term_abc", title: "Terminal 1" };
      case "get_terminal_prefs":
      case "clear_workspace_folder":
        return {
          workspaceCwd: null,
          theme: {
            preset: "default",
            fontFamily: "monospace",
            fontSize: 14,
            foreground: "#f5f0eb",
            background: "#1e1b19",
            cursor: "#f5f0eb",
          },
          view: viewPrefs,
        };
      case "set_terminal_prefs":
        return args.prefs;
      case "pick_workspace_folder":
        return "/tmp/ws";
      case "terminal_write":
      case "terminal_resize":
      case "terminal_close":
      case "terminal_insert_text":
        return undefined;
      case "list_skills":
        return skills;
      case "get_skill":
        return skills.find((k) => k.id === args.idOrPath || k.path === args.idOrPath) ?? null;
      case "upsert_skill": {
        const saved = skill({ ...args.input, id: args.input.id ?? "skill_2", path: "skills/x.md" });
        skills = [...skills.filter((k) => k.id !== saved.id), saved];
        return saved;
      }
      case "delete_skill":
        skills = skills.filter((k) => k.id !== args.idOrPath);
        return true;
      default:
        throw new Error(`unexpected ${cmd}`);
    }
  });
});

afterEach(cleanup);

describe("desk", () => {
  it("lists shelves and notes, and filters by shelf", async () => {
    renderApp();
    expect(await screen.findByText("Morning routine")).toBeTruthy();
    expect(screen.getByText("Goals 2026")).toBeTruthy();
    expect(screen.getByRole("button", { name: "goals" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "goals" }));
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
    vi.spyOn(window, "confirm").mockReturnValue(true);
    renderApp();
    fireEvent.click(await screen.findByText("Morning routine"));
    fireEvent.click(await screen.findByRole("button", { name: "Delete" }));

    await waitFor(() => expect(invoke).toHaveBeenCalledWith("delete_note", { idOrPath: "n1" }));
    await waitFor(() => expect(screen.queryByText("Morning routine")).toBeNull());
  });

  it("shows backend errors", async () => {
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "mcp_connect_info") {
        return {
          mcpBinary: "/bin/personal-os-mcp",
          packPath: "/Users/me/.personal-os/personal-os",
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

  it("navigates to Connect MCP and Home", async () => {
    renderApp("/");
    await screen.findByText("Morning routine");
    fireEvent.click(screen.getByRole("link", { name: "Connect MCP" }));
    expect(await screen.findByRole("region", { name: "Connect MCP" })).toBeTruthy();
    expect(screen.getByText(/point cursor at this pack/i)).toBeTruthy();
    expect(document.querySelector("details")).toBeNull();
    expect(screen.queryByText("Morning routine")).toBeNull();
    fireEvent.click(screen.getByRole("link", { name: "Home" }));
    expect(await screen.findByText("Morning routine")).toBeTruthy();
  });

  it("does not create a terminal session until Terminal is first visited", async () => {
    renderApp("/");
    await screen.findByText("Morning routine");
    await new Promise((r) => setTimeout(r, 20));
    const cmds = () => invoke.mock.calls.map(([cmd]) => cmd);
    expect(cmds()).not.toContain("terminal_create");
    expect(cmds()).not.toContain("terminal_list");
    fireEvent.click(screen.getByRole("link", { name: "Terminal" }));
    await waitFor(() => expect(cmds()).toContain("terminal_create"));
  });

  it("navigates to Terminal", async () => {
    renderApp("/");
    await screen.findByText("Morning routine");
    fireEvent.click(screen.getByRole("link", { name: "Terminal" }));
    expect(await screen.findByRole("region", { name: "Terminal" })).toBeTruthy();
  });

  it("keeps Terminal mounted when leaving the page", async () => {
    renderApp("/terminal");
    await screen.findByRole("region", { name: "Terminal" });
    fireEvent.click(screen.getByRole("link", { name: "Home" }));
    await screen.findByText("Morning routine");
    expect(screen.getByRole("region", { name: "Terminal", hidden: true })).toBeTruthy();
  });

  it("has no branding block in the top header", async () => {
    renderApp("/");
    await screen.findByText("Morning routine");
    expect(screen.queryByRole("heading", { name: "Chit" })).toBeNull();
    expect(screen.queryByText(/local consciousness layer/i)).toBeNull();
    expect(screen.getByRole("navigation", { name: "Desk" })).toBeTruthy();
  });

  it("hides the app header when showAppHeader is false", async () => {
    viewPrefs = { ...defaultView, showAppHeader: false };
    renderApp("/");
    await screen.findByText("Morning routine");
    await waitFor(() => expect(screen.queryByRole("navigation", { name: "Desk" })).toBeNull());
  });

  it("toggles the app header from terminal://view-prefs events", async () => {
    renderApp("/");
    await screen.findByText("Morning routine");
    await waitFor(() => expect(listen.mock.calls.some(([n]) => n === "terminal://view-prefs")).toBe(true));
    const handler = listen.mock.calls.filter(([n]) => n === "terminal://view-prefs").at(-1)![1];
    act(() => handler({ payload: { ...defaultView, showAppHeader: false } }));
    await waitFor(() => expect(screen.queryByRole("navigation", { name: "Desk" })).toBeNull());
    act(() => handler({ payload: defaultView }));
    expect(await screen.findByRole("navigation", { name: "Desk" })).toBeTruthy();
  });
});

describe("skills and view prefs bindings", () => {
  it("invokes the skills commands with the expected arguments", async () => {
    expect(await listSkills()).toEqual([skill()]);
    expect(invoke).toHaveBeenCalledWith("list_skills");

    expect((await getSkill("skill_1"))?.title).toBe("Code review");
    expect(invoke).toHaveBeenCalledWith("get_skill", { idOrPath: "skill_1" });
    expect(await getSkill("missing")).toBeNull();

    const saved = await upsertSkill({ title: "New", body: "b", tags: ["t"] });
    expect(saved.id).toBe("skill_2");
    expect(invoke).toHaveBeenCalledWith("upsert_skill", {
      input: { title: "New", body: "b", tags: ["t"] },
    });

    expect(await deleteSkill("skill_2")).toBe(true);
    expect(invoke).toHaveBeenCalledWith("delete_skill", { idOrPath: "skill_2" });
  });

  it("invokes terminal_insert_text with id and text", async () => {
    await terminalInsertText("term_abc", "echo hi");
    expect(invoke).toHaveBeenCalledWith("terminal_insert_text", { id: "term_abc", text: "echo hi" });
  });

  it("listens on terminal://view-prefs and forwards the payload", async () => {
    const cb = vi.fn();
    await listenTerminalViewPrefs(cb);
    expect(listen).toHaveBeenCalledWith("terminal://view-prefs", expect.any(Function));
    const handler = listen.mock.calls.find(([name]) => name === "terminal://view-prefs")![1];
    const next = { ...defaultView, showExplorerPanel: false };
    handler({ payload: next });
    expect(cb).toHaveBeenCalledWith(next);
  });
});
