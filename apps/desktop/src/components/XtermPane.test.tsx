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

    render(<XtermPane sessionId="s1" active={true} />);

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

    const { unmount } = render(<XtermPane sessionId="s2" active={true} />);
    unmount();

    await act(async () => {
      resolveListen(unlisten);
    });

    expect(unlisten).toHaveBeenCalledTimes(1);
    expect(invoke).not.toHaveBeenCalled();
  });
});
