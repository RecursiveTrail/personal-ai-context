import { act, cleanup, fireEvent, render } from "@testing-library/react";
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

  it("Cmd/Ctrl+C with selection copies and does not terminalWrite \\x03", async () => {
    const attachSpy = vi.spyOn(Terminal.prototype, "attachCustomKeyEventHandler");
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText, readText: vi.fn() },
    });
    listen.mockResolvedValue(() => {});

    render(<XtermPane sessionId="s-copy" active={true} theme={DEFAULT_THEME} />);

    expect(attachSpy).toHaveBeenCalledTimes(1);
    const handler = attachSpy.mock.calls[0]![0] as (ev: KeyboardEvent) => boolean;
    const term = attachSpy.mock.contexts[0] as Terminal;
    vi.spyOn(term, "hasSelection").mockReturnValue(true);
    vi.spyOn(term, "getSelection").mockReturnValue("selected text");

    const ev = new KeyboardEvent("keydown", { key: "c", metaKey: true, cancelable: true });
    const preventDefault = vi.spyOn(ev, "preventDefault");
    const result = handler(ev);

    expect(result).toBe(false);
    expect(preventDefault).toHaveBeenCalled();
    expect(writeText).toHaveBeenCalledWith("selected text");
    expect(invoke).not.toHaveBeenCalledWith("terminal_write", { id: "s-copy", data: "\u0003" });
  });

  it("Cmd/Ctrl+C without selection allows default (returns true / does not prevent)", async () => {
    const attachSpy = vi.spyOn(Terminal.prototype, "attachCustomKeyEventHandler");
    listen.mockResolvedValue(() => {});

    render(<XtermPane sessionId="s-copy-none" active={true} theme={DEFAULT_THEME} />);

    const handler = attachSpy.mock.calls[0]![0] as (ev: KeyboardEvent) => boolean;
    const term = attachSpy.mock.contexts[0] as Terminal;
    vi.spyOn(term, "hasSelection").mockReturnValue(false);

    const ev = new KeyboardEvent("keydown", { key: "c", ctrlKey: true, cancelable: true });
    const preventDefault = vi.spyOn(ev, "preventDefault");
    const result = handler(ev);

    expect(result).toBe(true);
    expect(preventDefault).not.toHaveBeenCalled();
  });

  it("Cmd/Ctrl+V pastes clipboard via terminalWrite", async () => {
    const attachSpy = vi.spyOn(Terminal.prototype, "attachCustomKeyEventHandler");
    const readText = vi.fn().mockResolvedValue("hello");
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText: vi.fn(), readText },
    });
    listen.mockResolvedValue(() => {});

    render(<XtermPane sessionId="s-paste" active={true} theme={DEFAULT_THEME} />);

    const handler = attachSpy.mock.calls[0]![0] as (ev: KeyboardEvent) => boolean;
    const ev = new KeyboardEvent("keydown", { key: "v", metaKey: true, cancelable: true });
    const preventDefault = vi.spyOn(ev, "preventDefault");
    const result = handler(ev);

    expect(result).toBe(false);
    expect(preventDefault).toHaveBeenCalled();
    await act(async () => {
      await Promise.resolve();
    });
    expect(invoke).toHaveBeenCalledWith("terminal_write", { id: "s-paste", data: "hello" });
  });

  it("focuses the terminal on pointer down when active", async () => {
    const focusSpy = vi.spyOn(Terminal.prototype, "focus");
    listen.mockResolvedValue(() => {});

    const { getByTestId } = render(
      <XtermPane sessionId="s-focus" active={true} theme={DEFAULT_THEME} />,
    );
    focusSpy.mockClear();

    fireEvent.pointerDown(getByTestId("terminal-pane"));

    expect(focusSpy).toHaveBeenCalled();
  });
});
