import { act, cleanup, render } from "@testing-library/react";
import { Terminal } from "@xterm/xterm";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const listen = vi.fn();
vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listen(...args),
}));

import { XtermPane } from "./XtermPane";
import { DEFAULT_THEME, presetTheme } from "../lib/terminalTheme";

beforeEach(() => {
  invoke.mockReset();
  invoke.mockResolvedValue(undefined);
  listen.mockReset();
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("XtermPane", () => {
  it("wires onData and awaits terminal://data listener before sending initial terminal_resize", async () => {
    const onDataSpy = vi.spyOn(Terminal.prototype, "onData");
    const unlisten = vi.fn();
    let resolveListen!: (fn: () => void) => void;
    listen.mockImplementation(
      () =>
        new Promise<() => void>((resolve) => {
          resolveListen = resolve;
        }),
    );

    render(<XtermPane sessionId="s1" active={true} theme={DEFAULT_THEME} />);

    expect(onDataSpy).toHaveBeenCalledTimes(1);
    expect(listen).toHaveBeenCalledTimes(1);
    expect(listen).toHaveBeenCalledWith("terminal://data", expect.any(Function));
    // Must not resize before the data listener has resolved, even when active=true on mount.
    expect(invoke).not.toHaveBeenCalled();

    await act(async () => {
      resolveListen(unlisten);
    });

    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith("terminal_resize", { id: "s1", cols: 80, rows: 24 });
    expect(unlisten).not.toHaveBeenCalled();
  });

  it("unlistens without sending terminal_resize if unmounted before listener resolves", async () => {
    const unlisten = vi.fn();
    let resolveListen!: (fn: () => void) => void;
    listen.mockImplementation(
      () =>
        new Promise<() => void>((resolve) => {
          resolveListen = resolve;
        }),
    );

    const { unmount } = render(<XtermPane sessionId="s2" active={true} theme={DEFAULT_THEME} />);
    unmount();

    await act(async () => {
      resolveListen(unlisten);
    });

    expect(unlisten).toHaveBeenCalledTimes(1);
    expect(invoke).not.toHaveBeenCalled();
  });

  it("applies the theme on mount and updates term.options when it changes", async () => {
    const onDataSpy = vi.spyOn(Terminal.prototype, "onData");
    listen.mockResolvedValue(() => {});
    const { rerender } = render(<XtermPane sessionId="s3" active={true} theme={DEFAULT_THEME} />);
    const term = onDataSpy.mock.contexts[0] as Terminal;
    expect(term.options.theme).toMatchObject({
      background: "#eff1f5",
      foreground: "#4c4f69",
      cursor: "#dc8a78",
      green: "#40a02b",
      blue: "#1e66f5",
    });
    expect(term.options.fontSize).toBe(15);
    expect(term.options.cursorStyle).toBe("block");
    expect(term.options.cursorBlink).toBe(true);

    const next = { ...presetTheme("monokai")!, fontFamily: "Fira Code", fontSize: 20 };
    await act(async () => {
      rerender(<XtermPane sessionId="s3" active={true} theme={next} />);
    });
    expect(term.options.fontFamily).toBe("Fira Code");
    expect(term.options.fontSize).toBe(20);
    expect(term.options.cursorStyle).toBe("block");
    expect(term.options.cursorBlink).toBe(true);
    expect(term.options.theme).toMatchObject({ background: "#272822", foreground: "#f8f8f2", cursor: "#f8f8f0" });
  });
});
