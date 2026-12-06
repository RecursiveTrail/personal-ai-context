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
  foreground: "#4c4f69",
  background: "#eff1f5",
  cursor: "#dc8a78",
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
      case "terminal_surface_paste":
        return undefined;
      case "terminal_surface_set_bounds":
        return false;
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
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("get_terminal_prefs"));
    expect(invoke.mock.calls.filter(([cmd]) => cmd === "terminal_list")).toHaveLength(0);
    expect(createCalls()).toHaveLength(0);

    rerender(<TerminalPage visible />);
    expect(await screen.findByRole("tab", { name: "Terminal 1" })).toBeTruthy();
    expect(createCalls()).toHaveLength(1);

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
    expect(createCalls()).toHaveLength(1);

    fireEvent.click(screen.getByRole("button", { name: "New terminal" }));
    expect(await screen.findByRole("tab", { name: "Terminal 2" })).toBeTruthy();
  });

  it("shows inline status when create fails", async () => {
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_terminal_prefs") return prefs;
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
    expect(screen.queryByRole("button", { name: "Clear" })).toBeNull();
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

  it("resizes file tree width via pane splitter drag", async () => {
    prefs = { workspaceCwd: "/tmp/ws", theme: defaultTheme, fileTreeOpen: true };
    render(<TerminalPage visible />);
    await screen.findByRole("complementary", { name: "Workspace files" });

    const workspace = document.querySelector(".terminalWorkspace") as HTMLElement;
    Object.defineProperty(workspace, "clientWidth", { configurable: true, value: 1200 });

    const column = document.querySelector(".fileTreeColumn") as HTMLElement;
    expect(column.style.width).toBe("220px");

    const handle = screen.getByRole("separator", { name: "Resize file tree and terminal" });
    fireEvent.pointerDown(handle, { clientX: 220, pointerId: 1 });
    fireEvent.pointerMove(window, { clientX: 280, pointerId: 1 });
    fireEvent.pointerUp(window, { pointerId: 1 });

    expect(column.style.width).toBe("280px");
  });

  it("writes the line ref to the active terminal when Add to Terminal is clicked", async () => {
    prefs = { workspaceCwd: "/tmp/ws", theme: defaultTheme, fileTreeOpen: true };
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
        case "get_terminal_prefs":
          return prefs;
        case "list_workspace_dir":
          return [
            { name: "main.rs", path: "main.rs", kind: "file" },
            { name: "src", path: "src", kind: "dir" },
          ];
        case "read_workspace_file":
          return { kind: "text", path: args.relativePath, content: "one\ntwo\nthree\n" };
        case "terminal_write":
          return undefined;
        default:
          return undefined;
      }
    });
    render(<TerminalPage visible />);
    await screen.findByRole("tab", { name: "Terminal 1" });
    fireEvent.click(await screen.findByRole("button", { name: "main.rs" }));
    await waitFor(() => expect(document.querySelector(".fileCodeView")).toBeTruthy());
    const root = document.querySelector(".fileCodeView") as HTMLElement;
    const texts = root.querySelectorAll(".fileCodeText");
    const sel = window.getSelection()!;
    sel.removeAllRanges();
    const range = document.createRange();
    range.setStart(texts[0].firstChild!, 0);
    range.setEnd(texts[1].firstChild!, (texts[1].firstChild!.textContent ?? "").length);
    sel.addRange(range);
    fireEvent.mouseUp(root);

    fireEvent.click(await screen.findByRole("button", { name: "Add to Terminal" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("terminal_write", {
        id: "term_1",
        data: "main.rs:1-2 ",
      }),
    );
  });

  it("opens Preferences from the menu event and saves theme edits", async () => {
    render(<TerminalPage visible />);
    await waitFor(() => expect(handlers.has("terminal://open-preferences")).toBe(true));
    act(() => handlers.get("terminal://open-preferences")!({ payload: null }));
    expect(await screen.findByRole("dialog", { name: /preferences/i })).toBeTruthy();
    const saves = () => invoke.mock.calls.filter(([cmd]) => cmd === "set_terminal_prefs");

    const terminalColors = screen.getByRole("region", { name: "Terminal colors" });
    fireEvent.change(terminalColors.querySelector("select")!, { target: { value: "monokai" } });
    fireEvent.change(screen.getByLabelText("Background"), { target: { value: "#112233" } });
    expect(saves()).toHaveLength(0);

    await waitFor(() => expect(saves()).toHaveLength(1), { timeout: 1500 });
    expect(saves()[0][1].prefs.theme).toMatchObject({
      preset: "custom",
      background: "#112233",
      foreground: "#f8f8f2",
    });
  });

  it("saves clipboard access from the Settings tab", async () => {
    render(<TerminalPage visible />);
    await waitFor(() => expect(handlers.has("terminal://open-preferences")).toBe(true));
    act(() => handlers.get("terminal://open-preferences")!({ payload: null }));
    fireEvent.click(await screen.findByRole("tab", { name: "Settings" }));
    expect(screen.getByLabelText("Clipboard")).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Clipboard"), { target: { value: "allow" } });
    const saves = () => invoke.mock.calls.filter(([cmd]) => cmd === "set_terminal_prefs");
    await waitFor(() => expect(saves().length).toBeGreaterThan(0), { timeout: 1500 });
    expect(saves().at(-1)?.[1].prefs.clipboardAccess).toBe("allow");
  });

  it("hides the native surface when a modal backdrop appears", async () => {
    render(<TerminalPage visible />);
    await screen.findByRole("tab", { name: "Terminal 1" });
    const boundsCalls = () =>
      invoke.mock.calls.filter(([cmd]) => cmd === "terminal_surface_set_bounds");
    await waitFor(() => expect(boundsCalls().length).toBeGreaterThan(0));
    const before = boundsCalls().length;

    const backdrop = document.createElement("div");
    backdrop.className = "modalBackdrop";
    act(() => {
      document.body.appendChild(backdrop);
    });
    try {
      await waitFor(() => {
        const later = boundsCalls().slice(before);
        expect(later.some(([, args]) => args?.bounds?.visible === false)).toBe(true);
      });
    } finally {
      backdrop.remove();
    }
  });

  it("hides the native surface when chromeObscured is set", async () => {
    const { rerender } = render(<TerminalPage visible />);
    await screen.findByRole("tab", { name: "Terminal 1" });
    const boundsCalls = () =>
      invoke.mock.calls.filter(([cmd]) => cmd === "terminal_surface_set_bounds");
    await waitFor(() => expect(boundsCalls().length).toBeGreaterThan(0));
    const before = boundsCalls().length;

    rerender(<TerminalPage visible chromeObscured />);
    await waitFor(() => {
      const later = boundsCalls().slice(before);
      expect(later.some(([, args]) => args?.bounds?.visible === false)).toBe(true);
    });
  });

  it("unmounts web xterm once native owns the grid and keeps a measure pane when obscured", async () => {
    const rect = {
      x: 10,
      y: 20,
      width: 400,
      height: 300,
      top: 20,
      left: 10,
      bottom: 320,
      right: 410,
      toJSON() {
        return this;
      },
    };
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue(rect as DOMRect);
    let boundsCalls = 0;
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "terminal_surface_set_bounds") {
        boundsCalls += 1;
        // Claim ownership on the first report; later hide calls return false.
        return boundsCalls === 1;
      }
      if (cmd === "get_terminal_prefs") {
        return {
          workspaceCwd: null,
          theme: {
            preset: "paiku-soft",
            fontFamily: "monospace",
            fontSize: 14,
            foreground: "#4c4f69",
            background: "#eff1f5",
            cursor: "#dc8a78",
          },
          clipboardAccess: "ask",
          workbenchThemeId: "paiku-soft",
          editorThemeId: "paiku-soft",
        };
      }
      if (cmd === "terminal_list") return [];
      if (cmd === "terminal_create") return { id: "s1", title: "Terminal 1", cwd: null };
      return undefined;
    });
    const { rerender } = render(<TerminalPage visible />);
    await screen.findByRole("tab", { name: "Terminal 1" });
    await waitFor(() => {
      expect(document.querySelector(".xtermPane.isNativeHost")).toBeTruthy();
      expect(document.querySelector(".xtermPane .xterm")).toBeNull();
    });
    rerender(<TerminalPage visible chromeObscured />);
    await waitFor(() => {
      const hideCalls = invoke.mock.calls.filter(
        ([cmd, args]) =>
          cmd === "terminal_surface_set_bounds" && args?.bounds?.visible === false,
      );
      expect(hideCalls.length).toBeGreaterThan(0);
    });
    expect(document.querySelector(".xtermPane.isNativeHost")).toBeTruthy();
    expect(document.querySelector(".xtermPane .xterm")).toBeNull();
  });

  it("sets --term-* CSS vars on the terminal column only", async () => {
    render(<TerminalPage visible />);
    const page = await screen.findByRole("region", { name: "Terminal" });
    const column = page.querySelector(".terminalMainColumn") as HTMLElement;
    await waitFor(() => {
      expect(column.style.getPropertyValue("--term-bg")).toBe("#eff1f5");
    });
    expect(column.style.getPropertyValue("--term-accent")).toBe("#dc8a78");
    expect(page.style.getPropertyValue("--term-bg")).toBe("");
    const header = page.querySelector(".terminalHeaderChrome") as HTMLElement;
    expect(header.style.getPropertyValue("--term-bg")).toBe("");
  });

  it("keeps terminal colors off the portaled header", async () => {
    const slot = document.createElement("div");
    document.body.appendChild(slot);
    try {
      render(<TerminalPage visible headerSlot={slot} />);
      await waitFor(() => {
        const chrome = slot.querySelector(".terminalHeaderChrome") as HTMLElement | null;
        expect(chrome).toBeTruthy();
      });
      const chrome = slot.querySelector(".terminalHeaderChrome") as HTMLElement;
      expect(chrome.style.getPropertyValue("--term-bg")).toBe("");
      expect(chrome.style.getPropertyValue("--term-accent")).toBe("");
      await waitFor(() => {
        const column = document.querySelector(".terminalMainColumn") as HTMLElement;
        expect(column.style.getPropertyValue("--term-bg")).toBe("#eff1f5");
      });
      expect(document.querySelector(".terminalPage .terminalHeaderChrome")).toBeNull();
    } finally {
      slot.remove();
    }
  });

  it("applies the workbench preset without changing the terminal column", async () => {
    render(<TerminalPage visible />);
    const page = await screen.findByRole("region", { name: "Terminal" });
    await waitFor(() => {
      expect(document.documentElement.style.getPropertyValue("--canvas")).toBe("#fff8f5");
    });
    const column = page.querySelector(".terminalMainColumn") as HTMLElement;
    expect(column.style.getPropertyValue("--term-bg")).toBe("#eff1f5");

    act(() => handlers.get("terminal://open-preferences")!({ payload: null }));
    const workbench = await screen.findByRole("region", { name: "Workbench theme" });
    fireEvent.change(workbench.querySelector("select")!, { target: { value: "monokai" } });

    await waitFor(() => {
      expect(document.documentElement.style.getPropertyValue("--canvas")).toBe("#272822");
      expect(document.documentElement.style.getPropertyValue("--ink")).toBe("#f8f8f2");
      expect(document.documentElement.style.getPropertyValue("color-scheme")).toBe("dark");
    });
    expect(column.style.getPropertyValue("--term-bg")).toBe("#eff1f5");
    expect(page.style.getPropertyValue("--term-bg")).toBe("");

    const terminalColors = screen.getByRole("region", { name: "Terminal colors" });
    fireEvent.change(terminalColors.querySelector("select")!, { target: { value: "dark-plus" } });
    await waitFor(() => {
      expect(column.style.getPropertyValue("--term-bg")).toBe("#1e1e1e");
    });
    expect(document.documentElement.style.getPropertyValue("--canvas")).toBe("#272822");
  });
});
