import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

type Handler = (event: { payload: unknown }) => void;
const handlers = new Map<string, Handler>();
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, cb: Handler) => {
    handlers.set(name, cb);
    return () => {
      handlers.delete(name);
    };
  }),
}));

import { TerminalPage } from "./TerminalPage";

let sessions: { id: string; title: string }[];
let counter: number;
let prefs: any;
let skills: any[];

const defaultTheme = {
  preset: "default",
  fontFamily: "monospace",
  fontSize: 14,
  foreground: "#f5f0eb",
  background: "#1e1b19",
  cursor: "#f5f0eb",
};
const defaultView = { showAppHeader: true, showTerminalHeader: true, showExplorerPanel: true };

beforeEach(() => {
  sessions = [];
  counter = 0;
  prefs = { workspaceCwd: null, theme: defaultTheme, view: defaultView };
  skills = [
    {
      id: "skill_a",
      title: "Writing guide",
      tags: ["writing"],
      created: "2026-11-29T00:00:00Z",
      updated: "2026-11-29T00:00:00Z",
      body: "Be brief.",
      path: "skills/writing-guide.md",
    },
    {
      id: "skill_b",
      title: "Code review",
      tags: ["dev"],
      created: "2026-11-29T00:00:00Z",
      updated: "2026-11-29T00:00:00Z",
      body: "Check tests.",
      path: "skills/code-review.md",
    },
  ];
  handlers.clear();
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: any) => {
    switch (cmd) {
      case "terminal_list":
        return sessions;
      case "terminal_create": {
        counter += 1;
        const s = { id: `term_${counter}`, title: `Terminal ${counter}` };
        sessions = [...sessions, s];
        return s;
      }
      case "terminal_close":
        sessions = sessions.filter((s) => s.id !== args.id);
        return undefined;
      case "get_terminal_prefs":
        return prefs;
      case "clear_workspace_folder":
        prefs = { ...prefs, workspaceCwd: null };
        return prefs;
      case "set_terminal_prefs":
        prefs = args.prefs;
        return prefs;
      case "pick_workspace_folder":
        return "/tmp/ws";
      case "list_skills":
        return skills;
      case "get_skill":
        return skills.find((k) => k.id === args.idOrPath) ?? null;
      case "upsert_skill": {
        const input = args.input;
        const existing = skills.find((k) => k.id === input.id);
        const saved = {
          created: "2026-11-29T00:00:00Z",
          updated: "2026-11-29T01:00:00Z",
          tags: [],
          ...existing,
          ...input,
          id: input.id ?? `skill_${skills.length + 1}`,
          path: existing?.path ?? `skills/${String(input.title).toLowerCase().replace(/\s+/g, "-")}.md`,
        };
        skills = existing ? skills.map((k) => (k.id === saved.id ? saved : k)) : [...skills, saved];
        return saved;
      }
      case "delete_skill":
        skills = skills.filter((k) => k.id !== args.idOrPath);
        return true;
      case "terminal_insert_text":
        return undefined;
      default:
        return undefined;
    }
  });
});

afterEach(cleanup);

const activePane = () =>
  screen.getAllByTestId("terminal-pane").find((el) => !(el as HTMLElement).hidden);

const createCalls = () => invoke.mock.calls.filter(([cmd]) => cmd === "terminal_create");

describe("TerminalPage", () => {
  it("does not list or create sessions until first visible", async () => {
    const { rerender } = render(<TerminalPage visible={false} />);
    await new Promise((r) => setTimeout(r, 20));
    expect(invoke.mock.calls.filter(([cmd]) => cmd === "terminal_list")).toHaveLength(0);
    expect(createCalls()).toHaveLength(0);

    rerender(<TerminalPage visible />);
    expect(await screen.findByRole("tab", { name: "Terminal 1" })).toBeTruthy();
    expect(createCalls()).toHaveLength(1);

    // Hiding and re-showing keeps the session and does not create another.
    rerender(<TerminalPage visible={false} />);
    rerender(<TerminalPage visible />);
    await new Promise((r) => setTimeout(r, 20));
    expect(createCalls()).toHaveLength(1);
    expect(screen.getAllByRole("tab")).toHaveLength(1);
  });

  it("auto-creates a session when list is empty", async () => {
    render(<TerminalPage visible />);
    expect(await screen.findByRole("tab", { name: "Terminal 1" })).toBeTruthy();
    expect(invoke).toHaveBeenCalledWith("terminal_create", { cols: 80, rows: 24 });
    expect(createCalls()).toHaveLength(1);
    expect(activePane()?.getAttribute("data-session")).toBe("term_1");
  });

  it("restores existing sessions without creating one", async () => {
    sessions = [
      { id: "a", title: "Terminal 1" },
      { id: "b", title: "Terminal 2" },
    ];
    render(<TerminalPage visible />);
    expect(await screen.findByRole("tab", { name: "Terminal 2" })).toBeTruthy();
    expect(createCalls()).toHaveLength(0);
  });

  it("creates and closes tabs", async () => {
    render(<TerminalPage visible />);
    await screen.findByRole("tab", { name: "Terminal 1" });

    fireEvent.click(screen.getByRole("button", { name: "New terminal" }));
    expect(await screen.findByRole("tab", { name: "Terminal 2" })).toBeTruthy();
    expect(activePane()?.getAttribute("data-session")).toBe("term_2");
    // Background tabs stay mounted (hidden) so they keep receiving data.
    expect(screen.getAllByTestId("terminal-pane")).toHaveLength(2);

    fireEvent.click(screen.getByRole("tab", { name: "Terminal 1" }));
    expect(activePane()?.getAttribute("data-session")).toBe("term_1");

    fireEvent.click(screen.getByRole("button", { name: "Close Terminal 1" }));
    await waitFor(() => expect(screen.queryByRole("tab", { name: "Terminal 1" })).toBeNull());
    expect(invoke).toHaveBeenCalledWith("terminal_close", { id: "term_1" });
    expect(activePane()?.getAttribute("data-session")).toBe("term_2");
  });

  it("shows empty state when all tabs closed", async () => {
    render(<TerminalPage visible />);
    await screen.findByRole("tab", { name: "Terminal 1" });
    fireEvent.click(screen.getByRole("button", { name: "Close Terminal 1" }));
    expect(await screen.findByText("No sessions")).toBeTruthy();
    expect(screen.queryByTestId("terminal-pane")).toBeNull();
    // Closing everything must not trigger another auto-create.
    expect(createCalls()).toHaveLength(1);

    fireEvent.click(screen.getByRole("button", { name: "New terminal" }));
    expect(await screen.findByRole("tab", { name: "Terminal 2" })).toBeTruthy();
  });

  it("shows inline status when create fails", async () => {
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "terminal_list") return [];
      if (cmd === "terminal_create") throw new Error("pty unavailable");
      return undefined;
    });
    render(<TerminalPage visible />);
    expect((await screen.findByRole("alert")).textContent).toContain("pty unavailable");
    expect(screen.getByText("No sessions")).toBeTruthy();
  });

  it("removes a tab and reports when the session exits", async () => {
    render(<TerminalPage visible />);
    await screen.findByRole("tab", { name: "Terminal 1" });
    await waitFor(() => expect(handlers.has("terminal://exit")).toBe(true));

    act(() => handlers.get("terminal://exit")!({ payload: { id: "term_1", code: 0 } }));
    await waitFor(() => expect(screen.queryByRole("tab", { name: "Terminal 1" })).toBeNull());
    expect(screen.getByText("Session exited")).toBeTruthy();
  });

  it("tolerates exit events for sessions already closed", async () => {
    render(<TerminalPage visible />);
    await screen.findByRole("tab", { name: "Terminal 1" });
    await waitFor(() => expect(handlers.has("terminal://exit")).toBe(true));

    fireEvent.click(screen.getByRole("button", { name: "Close Terminal 1" }));
    await screen.findByText("No sessions");
    act(() => handlers.get("terminal://exit")!({ payload: { id: "term_1", code: null } }));
    expect(screen.getByText("No sessions")).toBeTruthy();
    expect(screen.queryByText("Session exited")).toBeNull();
  });

  it("shows Home, then the workspace path after prefs load", async () => {
    const { unmount } = render(<TerminalPage visible />);
    expect((await screen.findByTestId("terminal-cwd")).textContent).toBe("Home");
    expect(screen.queryByRole("button", { name: "Clear workspace" })).toBeNull();
    unmount();

    prefs = { workspaceCwd: "/Users/me/proj", theme: defaultTheme, view: defaultView };
    render(<TerminalPage visible />);
    await waitFor(() =>
      expect(screen.getByTestId("terminal-cwd").textContent).toBe("/Users/me/proj"),
    );
    expect(screen.getByRole("button", { name: "Clear workspace" })).toBeTruthy();
  });

  it("updates the path from terminal://prefs events", async () => {
    render(<TerminalPage visible />);
    await waitFor(() => expect(handlers.has("terminal://prefs")).toBe(true));
    act(() =>
      handlers.get("terminal://prefs")!({
        payload: { workspaceCwd: "/tmp/ws", theme: defaultTheme, view: defaultView },
      }),
    );
    await waitFor(() => expect(screen.getByTestId("terminal-cwd").textContent).toBe("/tmp/ws"));
  });

  it("Clear workspace calls clear_workspace_folder and shows Home", async () => {
    prefs = { workspaceCwd: "/Users/me/proj", theme: defaultTheme, view: defaultView };
    render(<TerminalPage visible />);
    const clear = await screen.findByRole("button", { name: "Clear workspace" });
    fireEvent.click(clear);
    await waitFor(() => expect(screen.getByTestId("terminal-cwd").textContent).toBe("Home"));
    expect(invoke).toHaveBeenCalledWith("clear_workspace_folder");
    expect(screen.queryByRole("button", { name: "Clear workspace" })).toBeNull();
  });

  it("Theme panel edits apply live and save once after a 300ms debounce", async () => {
    render(<TerminalPage visible />);
    fireEvent.click(await screen.findByRole("button", { name: "Theme" }));
    const bg = await screen.findByLabelText("Background");
    const saves = () => invoke.mock.calls.filter(([cmd]) => cmd === "set_terminal_prefs");

    fireEvent.change(screen.getByLabelText("Preset"), { target: { value: "monokai" } });
    fireEvent.change(bg, { target: { value: "#112233" } });
    expect((screen.getByLabelText("Preset") as HTMLSelectElement).value).toBe("custom");
    expect(saves()).toHaveLength(0);

    await waitFor(() => expect(saves()).toHaveLength(1), { timeout: 1500 });
    expect(saves()[0][1].prefs.theme).toMatchObject({ preset: "custom", background: "#112233", foreground: "#f8f8f2" });
    expect(saves()[0][1].prefs.workspaceCwd).toBeNull();
  });

  it("shows the terminal strip and explorer by default", async () => {
    render(<TerminalPage visible />);
    await screen.findByRole("tab", { name: "Terminal 1" });
    expect(await screen.findByTestId("terminal-cwd")).toBeTruthy();
    expect(screen.getByRole("complementary", { name: "Explorer" })).toBeTruthy();
  });

  it("hides the terminal strip when showTerminalHeader is false", async () => {
    prefs = { ...prefs, view: { ...defaultView, showTerminalHeader: false } };
    render(<TerminalPage visible />);
    await screen.findByRole("tab", { name: "Terminal 1" });
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("get_terminal_prefs"));
    await waitFor(() => expect(screen.queryByTestId("terminal-cwd")).toBeNull());
    expect(screen.queryByRole("button", { name: "Theme" })).toBeNull();
    // Tabs and explorer are unaffected.
    expect(screen.getByRole("complementary", { name: "Explorer" })).toBeTruthy();
  });

  it("hides the explorer when showExplorerPanel is false", async () => {
    prefs = { ...prefs, view: { ...defaultView, showExplorerPanel: false } };
    render(<TerminalPage visible />);
    await screen.findByRole("tab", { name: "Terminal 1" });
    await waitFor(() => expect(screen.queryByRole("complementary", { name: "Explorer" })).toBeNull());
    expect(screen.getByTestId("terminal-cwd")).toBeTruthy();
  });

  it("applies terminal://view-prefs events live", async () => {
    render(<TerminalPage visible />);
    await screen.findByTestId("terminal-cwd");
    await waitFor(() => expect(handlers.has("terminal://view-prefs")).toBe(true));
    act(() =>
      handlers.get("terminal://view-prefs")!({
        payload: { showAppHeader: true, showTerminalHeader: false, showExplorerPanel: false },
      }),
    );
    await waitFor(() => expect(screen.queryByTestId("terminal-cwd")).toBeNull());
    expect(screen.queryByRole("complementary", { name: "Explorer" })).toBeNull();
    act(() => handlers.get("terminal://view-prefs")!({ payload: defaultView }));
    expect(await screen.findByTestId("terminal-cwd")).toBeTruthy();
    expect(screen.getByRole("complementary", { name: "Explorer" })).toBeTruthy();
  });

  it("explorer switches between Skills and a Files placeholder", async () => {
    render(<TerminalPage visible />);
    const skillsTab = await screen.findByRole("button", { name: "Skills" });
    const filesTab = screen.getByRole("button", { name: "Files" });
    expect(skillsTab.getAttribute("aria-pressed")).toBe("true");
    expect(screen.queryByText(/file browsing is coming soon/i)).toBeNull();

    fireEvent.click(filesTab);
    expect(filesTab.getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByText(/file browsing is coming soon/i)).toBeTruthy();

    fireEvent.click(skillsTab);
    expect(screen.queryByText(/file browsing is coming soon/i)).toBeNull();
  });

  describe("Skills panel", () => {
    const insertCalls = () => invoke.mock.calls.filter(([cmd]) => cmd === "terminal_insert_text");

    it("lists and filters skills", async () => {
      render(<TerminalPage visible />);
      expect(await screen.findByRole("button", { name: "Writing guide" })).toBeTruthy();
      expect(screen.getByRole("button", { name: "Code review" })).toBeTruthy();

      fireEvent.change(screen.getByLabelText("Filter skills"), { target: { value: "dev" } });
      expect(screen.queryByRole("button", { name: "Writing guide" })).toBeNull();
      expect(screen.getByRole("button", { name: "Code review" })).toBeTruthy();

      fireEvent.change(screen.getByLabelText("Filter skills"), { target: { value: "zzz" } });
      expect(screen.getByText("No matching skills.")).toBeTruthy();
    });

    it("creates a skill through upsert_skill and refreshes the list", async () => {
      render(<TerminalPage visible />);
      fireEvent.click(await screen.findByRole("button", { name: "New skill" }));
      fireEvent.change(screen.getByLabelText("Title"), { target: { value: "Plan first" } });
      fireEvent.change(screen.getByLabelText("Tags"), { target: { value: "plan, dev ," } });
      fireEvent.change(screen.getByLabelText("Body"), { target: { value: "Write a plan." } });
      fireEvent.click(screen.getByRole("button", { name: "Save" }));

      expect(await screen.findByRole("button", { name: "Plan first" })).toBeTruthy();
      expect(invoke).toHaveBeenCalledWith("upsert_skill", {
        input: { title: "Plan first", body: "Write a plan.", tags: ["plan", "dev"] },
      });
    });

    it("requires a title before saving", async () => {
      render(<TerminalPage visible />);
      fireEvent.click(await screen.findByRole("button", { name: "New skill" }));
      fireEvent.click(screen.getByRole("button", { name: "Save" }));
      expect((await screen.findByRole("alert")).textContent).toContain("Title is required");
      expect(invoke.mock.calls.filter(([cmd]) => cmd === "upsert_skill")).toHaveLength(0);
    });

    it("reads a skill with get_skill and updates it by id", async () => {
      render(<TerminalPage visible />);
      fireEvent.click(await screen.findByRole("button", { name: "Edit Writing guide" }));
      const body = (await screen.findByLabelText("Body")) as HTMLTextAreaElement;
      expect(invoke).toHaveBeenCalledWith("get_skill", { idOrPath: "skill_a" });
      expect(body.value).toBe("Be brief.");
      expect((screen.getByLabelText("Title") as HTMLInputElement).value).toBe("Writing guide");
      expect((screen.getByLabelText("Tags") as HTMLInputElement).value).toBe("writing");

      fireEvent.change(body, { target: { value: "Be very brief." } });
      fireEvent.click(screen.getByRole("button", { name: "Save" }));
      await screen.findByRole("button", { name: "Writing guide" });
      expect(invoke).toHaveBeenCalledWith("upsert_skill", {
        input: { id: "skill_a", title: "Writing guide", body: "Be very brief.", tags: ["writing"] },
      });
      expect(skills.find((k) => k.id === "skill_a").body).toBe("Be very brief.");
    });

    it("deletes a skill after confirmation", async () => {
      render(<TerminalPage visible />);
      fireEvent.click(await screen.findByRole("button", { name: "Delete Code review" }));
      expect(invoke.mock.calls.filter(([cmd]) => cmd === "delete_skill")).toHaveLength(0);
      fireEvent.click(screen.getByRole("button", { name: "Confirm delete Code review" }));
      await waitFor(() => expect(screen.queryByRole("button", { name: "Code review" })).toBeNull());
      expect(invoke).toHaveBeenCalledWith("delete_skill", { idOrPath: "skill_b" });
      expect(screen.getByRole("button", { name: "Writing guide" })).toBeTruthy();
    });

    it("inserts /skill <slug> into the active session", async () => {
      render(<TerminalPage visible />);
      await screen.findByRole("tab", { name: "Terminal 1" });
      fireEvent.click(await screen.findByRole("button", { name: "Code review" }));
      await waitFor(() => expect(insertCalls()).toHaveLength(1));
      expect(insertCalls()[0][1]).toEqual({ id: "term_1", text: "/skill code-review\n" });
      expect(screen.queryByRole("alert")).toBeNull();
    });

    it("targets the currently active tab", async () => {
      render(<TerminalPage visible />);
      await screen.findByRole("tab", { name: "Terminal 1" });
      fireEvent.click(screen.getByRole("button", { name: "New terminal" }));
      await screen.findByRole("tab", { name: "Terminal 2" });
      fireEvent.click(await screen.findByRole("button", { name: "Writing guide" }));
      await waitFor(() => expect(insertCalls()).toHaveLength(1));
      expect(insertCalls()[0][1]).toEqual({ id: "term_2", text: "/skill writing-guide\n" });
    });

    it("shows an inline error and does not insert when there is no active session", async () => {
      render(<TerminalPage visible />);
      await screen.findByRole("tab", { name: "Terminal 1" });
      fireEvent.click(screen.getByRole("button", { name: "Close Terminal 1" }));
      await screen.findByText("No sessions");

      fireEvent.click(await screen.findByRole("button", { name: "Code review" }));
      expect((await screen.findByRole("alert")).textContent).toContain("No active terminal session");
      expect(insertCalls()).toHaveLength(0);
    });

    it("shows an inline error when insertion fails", async () => {
      const base = invoke.getMockImplementation()!;
      invoke.mockImplementation(async (cmd: string, args: any) => {
        if (cmd === "terminal_insert_text") throw new Error("write failed");
        return base(cmd, args);
      });
      render(<TerminalPage visible />);
      await screen.findByRole("tab", { name: "Terminal 1" });
      fireEvent.click(await screen.findByRole("button", { name: "Code review" }));
      expect((await screen.findByRole("alert")).textContent).toContain("write failed");
    });
  });
});
