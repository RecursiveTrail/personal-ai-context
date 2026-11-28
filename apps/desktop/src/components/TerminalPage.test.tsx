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

beforeEach(() => {
  sessions = [];
  counter = 0;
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
});
