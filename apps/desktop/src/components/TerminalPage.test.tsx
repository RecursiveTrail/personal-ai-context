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

const defaultTheme = {
  preset: "default",
  fontFamily: "monospace",
  fontSize: 15,
  foreground: "#cdd6f4",
  background: "#1e1e2e",
  cursor: "#f5e0dc",
};

beforeEach(() => {
  sessions = [];
  counter = 0;
  prefs = { workspaceCwd: null, theme: defaultTheme };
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
      case "terminal_cd":
        return undefined;
      case "list_workspace_dir":
        return args?.relativePath === "src"
          ? [{ name: "main.rs", path: "src/main.rs", kind: "file" }]
          : [
              { name: "readme.md", path: "readme.md", kind: "file" },
              { name: "src", path: "src", kind: "dir" },
            ];
      case "read_workspace_file":
        return {
          kind: "text",
          path: args.relativePath,
          content: args.relativePath.endsWith(".md") ? "# Hello\n" : "fn main() {}\n",
        };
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

  it("bootstraps multiple restart terminals with titles, cds, and activeIndex", async () => {
    const onRestartSnapshot = vi.fn();
    render(
      <TerminalPage
        visible
        restartBootstrap={{
          terminals: [
            { title: "Build", cwd: "/tmp/a" },
            { title: "Logs", cwd: "/tmp/b" },
          ],
          activeIndex: 1,
        }}
        onRestartSnapshot={onRestartSnapshot}
      />,
    );

    expect(await screen.findByRole("tab", { name: "Build" })).toBeTruthy();
    expect(screen.getByRole("tab", { name: "Logs" })).toBeTruthy();
    expect(createCalls()).toHaveLength(2);
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("terminal_cd", { id: "term_1", path: "/tmp/a" }),
    );
    expect(invoke).toHaveBeenCalledWith("terminal_cd", { id: "term_2", path: "/tmp/b" });
    expect(activePane()?.getAttribute("data-session")).toBe("term_2");
    await waitFor(() =>
      expect(onRestartSnapshot).toHaveBeenCalledWith({
        terminals: [
          { title: "Build", cwd: "/tmp/a" },
          { title: "Logs", cwd: "/tmp/b" },
        ],
        activeIndex: 1,
      }),
    );
  });

  it("waits for allowBootstrap before creating a default tab", async () => {
    const { rerender } = render(<TerminalPage visible allowBootstrap={false} />);
    await new Promise((r) => setTimeout(r, 20));
    expect(createCalls()).toHaveLength(0);
    expect(invoke.mock.calls.filter(([cmd]) => cmd === "terminal_list")).toHaveLength(0);

    rerender(<TerminalPage visible allowBootstrap />);
    expect(await screen.findByRole("tab", { name: "Terminal 1" })).toBeTruthy();
    expect(createCalls()).toHaveLength(1);
  });

  it("reports live title+cwd snapshot for Install & Restart", async () => {
    const onRestartSnapshot = vi.fn();
    prefs = { workspaceCwd: "/tmp/ws", theme: defaultTheme };
    render(<TerminalPage visible onRestartSnapshot={onRestartSnapshot} />);
    await screen.findByRole("tab", { name: "Terminal 1" });
    await waitFor(() =>
      expect(onRestartSnapshot).toHaveBeenCalledWith({
        terminals: [{ title: "Terminal 1", cwd: "/tmp/ws" }],
        activeIndex: 0,
      }),
    );

    fireEvent.click(screen.getByRole("button", { name: "New terminal" }));
    await screen.findByRole("tab", { name: "Terminal 2" });
    await waitFor(() =>
      expect(onRestartSnapshot).toHaveBeenCalledWith({
        terminals: [
          { title: "Terminal 1", cwd: "/tmp/ws" },
          { title: "Terminal 2", cwd: "/tmp/ws" },
        ],
        activeIndex: 1,
      }),
    );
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

  it("shows Home, then the folder basename after prefs load", async () => {
    const { unmount } = render(<TerminalPage visible />);
    expect((await screen.findByTestId("terminal-cwd")).textContent).toBe("Home");
    expect(screen.queryByRole("button", { name: "Clear" })).toBeNull();
    unmount();

    prefs = { workspaceCwd: "/Users/me/proj", theme: defaultTheme };
    render(<TerminalPage visible />);
    await waitFor(() => expect(screen.getByTestId("terminal-cwd").textContent).toBe("proj"));
    expect(screen.getByRole("button", { name: "Clear" })).toBeTruthy();
  });

  it("updates the path from terminal://prefs events", async () => {
    render(<TerminalPage visible />);
    await waitFor(() => expect(handlers.has("terminal://prefs")).toBe(true));
    act(() =>
      handlers.get("terminal://prefs")!({
        payload: { workspaceCwd: "/tmp/ws", theme: defaultTheme },
      }),
    );
    await waitFor(() => expect(screen.getByTestId("terminal-cwd").textContent).toBe("ws"));
  });

  it("cds only the active tab when workspace folder changes via prefs", async () => {
    render(<TerminalPage visible />);
    await screen.findByRole("tab", { name: "Terminal 1" });
    fireEvent.click(screen.getByRole("button", { name: "New terminal" }));
    await screen.findByRole("tab", { name: "Terminal 2" });
    // Active is Terminal 2; switch back so Terminal 1 is active.
    fireEvent.click(screen.getByRole("tab", { name: "Terminal 1" }));
    await waitFor(() => expect(handlers.has("terminal://prefs")).toBe(true));

    act(() =>
      handlers.get("terminal://prefs")!({
        payload: { workspaceCwd: "/tmp/ws", theme: defaultTheme },
      }),
    );
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("terminal_cd", { id: "term_1", path: "/tmp/ws" }),
    );
    const cds = invoke.mock.calls.filter(([cmd]) => cmd === "terminal_cd");
    expect(cds).toHaveLength(1);
  });

  it("cds active tab to home when Clear is clicked", async () => {
    prefs = { workspaceCwd: "/Users/me/proj", theme: defaultTheme };
    render(<TerminalPage visible />);
    await screen.findByRole("tab", { name: "Terminal 1" });
    const clear = await screen.findByRole("button", { name: "Clear" });
    fireEvent.click(clear);
    await waitFor(() => expect(screen.getByTestId("terminal-cwd").textContent).toBe("Home"));
    expect(invoke).toHaveBeenCalledWith("clear_workspace_folder");
    expect(invoke).toHaveBeenCalledWith("terminal_cd", { id: "term_1", path: null });
    expect(screen.queryByRole("button", { name: "Clear" })).toBeNull();
  });

  it("Clear calls clear_workspace_folder and shows Home", async () => {
    prefs = { workspaceCwd: "/Users/me/proj", theme: defaultTheme };
    render(<TerminalPage visible />);
    const clear = await screen.findByRole("button", { name: "Clear" });
    fireEvent.click(clear);
    await waitFor(() => expect(screen.getByTestId("terminal-cwd").textContent).toBe("Home"));
    expect(invoke).toHaveBeenCalledWith("clear_workspace_folder");
    expect(screen.queryByRole("button", { name: "Clear" })).toBeNull();
  });

  it("shows a file tree for the workspace and opens a markdown preview", async () => {
    prefs = { workspaceCwd: "/tmp/ws", theme: defaultTheme, fileTreeOpen: true };
    render(<TerminalPage visible />);
    await screen.findByRole("complementary", { name: "Workspace files" });
    fireEvent.click(await screen.findByRole("button", { name: "readme.md" }));
    expect(await screen.findByRole("region", { name: "File preview" })).toBeTruthy();
    expect(await screen.findByRole("heading", { level: 1, name: "Hello" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Close readme.md" }));
    await waitFor(() => expect(screen.queryByRole("region", { name: "File preview" })).toBeNull());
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
});
