import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
}));

const listen = vi.fn();
vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listen(...args),
}));

import { UpdateDialog } from "./UpdateDialog";
import type { RestartState } from "../lib/tauriApi";

const restartState: RestartState = {
  version: 1,
  route: "/terminal",
  terminals: [],
  activeIndex: 0,
  savedAt: "2026-12-06T06:00:00.000Z",
};

function renderDialog(
  props: Partial<{ open: boolean; onClose: () => void; getRestartState: () => RestartState }> = {},
) {
  const onClose = props.onClose ?? vi.fn();
  const getRestartState = props.getRestartState ?? (() => restartState);
  return {
    onClose,
    getRestartState,
    ...render(
      <UpdateDialog
        open={props.open ?? true}
        onClose={onClose}
        getRestartState={getRestartState}
      />,
    ),
  };
}

beforeEach(() => {
  invoke.mockReset();
  listen.mockReset();
  listen.mockResolvedValue(() => {});
});

afterEach(() => cleanup());

describe("UpdateDialog", () => {
  it("shows Checking while check_for_updates is in flight", async () => {
    let resolveCheck!: (value: unknown) => void;
    invoke.mockImplementation(
      (cmd: string) =>
        new Promise((resolve) => {
          if (cmd === "check_for_updates") resolveCheck = resolve;
          else resolve(undefined);
        }),
    );
    renderDialog();
    expect(await screen.findByRole("dialog", { name: /check for updates/i })).toBeTruthy();
    expect(screen.getByText(/checking/i)).toBeTruthy();
    resolveCheck({ status: "upToDate", current: "0.1.6", latest: "0.1.6" });
    await waitFor(() => expect(screen.getByText(/up to date/i)).toBeTruthy());
  });

  it("shows You’re up to date with the current version", async () => {
    invoke.mockResolvedValue({ status: "upToDate", current: "0.1.6", latest: "0.1.6" });
    renderDialog();
    expect(await screen.findByText(/you.?re up to date/i)).toBeTruthy();
    expect(screen.getByText(/0\.1\.6/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /download/i })).toBeNull();
  });

  it("shows Update available and downloads then installs with restart state", async () => {
    invoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      switch (cmd) {
        case "check_for_updates":
          return {
            status: "available",
            current: "0.1.6",
            latest: "0.1.7",
            notes: "Bug fixes",
            assetName: "Paiku_0.1.7_aarch64.dmg",
            assetUrl: "https://example.com/Paiku.dmg",
            assetDigest: "sha256:abc",
          };
        case "download_update":
          expect(args).toEqual({
            assetUrl: "https://example.com/Paiku.dmg",
            assetDigest: "sha256:abc",
          });
          return { path: "/tmp/paiku-update.dmg" };
        case "install_and_restart":
          expect(args).toEqual({
            dmgPath: "/tmp/paiku-update.dmg",
            restart: restartState,
          });
          return undefined;
        default:
          throw new Error(`unexpected invoke: ${cmd}`);
      }
    });

    const getRestartState = vi.fn(() => restartState);
    renderDialog({ getRestartState });

    expect(await screen.findByText(/update available/i)).toBeTruthy();
    expect(screen.getByText(/0\.1\.7/)).toBeTruthy();
    expect(screen.getByText(/Bug fixes/)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /download/i }));
    expect(await screen.findByText(/downloading/i)).toBeTruthy();

    expect(await screen.findByRole("button", { name: /install & restart/i })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /install & restart/i }));

    await waitFor(() => {
      expect(getRestartState).toHaveBeenCalled();
      expect(invoke).toHaveBeenCalledWith("install_and_restart", {
        dmgPath: "/tmp/paiku-update.dmg",
        restart: restartState,
      });
    });
  });

  it("shows Error message when check fails", async () => {
    invoke.mockResolvedValue({ status: "error", message: "GitHub Releases request failed" });
    renderDialog();
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(screen.getByText(/GitHub Releases request failed/)).toBeTruthy();
  });

  it("shows Open release page for unsupported platforms", async () => {
    invoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "check_for_updates") {
        return {
          status: "unsupported",
          current: "0.1.6",
          latest: "0.1.7",
          releaseUrl: "https://github.com/RecursiveTrail/personal-ai-context/releases/latest",
        };
      }
      if (cmd === "open_release_page") {
        expect(args).toEqual({
          url: "https://github.com/RecursiveTrail/personal-ai-context/releases/latest",
        });
        return undefined;
      }
      throw new Error(`unexpected invoke: ${cmd}`);
    });

    renderDialog();
    expect(await screen.findByText(/not available for this platform|open the release page/i)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /open release page/i }));
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("open_release_page", {
        url: "https://github.com/RecursiveTrail/personal-ai-context/releases/latest",
      });
    });
  });

  it("does not check when closed", () => {
    invoke.mockResolvedValue({ status: "upToDate", current: "0.1.6", latest: "0.1.6" });
    renderDialog({ open: false });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(invoke).not.toHaveBeenCalled();
  });

  it("closes on Cancel / backdrop dismiss after up to date", async () => {
    invoke.mockResolvedValue({ status: "upToDate", current: "0.1.6", latest: "0.1.6" });
    const { onClose } = renderDialog();
    await screen.findByText(/up to date/i);
    fireEvent.click(screen.getByRole("button", { name: /close/i }));
    expect(onClose).toHaveBeenCalled();
  });

  it("listens for download progress while downloading", async () => {
    let progressHandler: ((event: { payload: { received: number; total: number | null } }) => void) | null =
      null;
    listen.mockImplementation(async (event: string, cb: typeof progressHandler) => {
      if (event === "updater://download-progress") progressHandler = cb;
      return () => {};
    });

    let resolveDownload!: (value: unknown) => void;
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "check_for_updates") {
        return {
          status: "available",
          current: "0.1.6",
          latest: "0.1.7",
          notes: null,
          assetName: "Paiku.dmg",
          assetUrl: "https://example.com/Paiku.dmg",
          assetDigest: null,
        };
      }
      if (cmd === "download_update") {
        return new Promise((resolve) => {
          resolveDownload = resolve;
        });
      }
      return undefined;
    });

    renderDialog();
    await screen.findByText(/update available/i);
    fireEvent.click(screen.getByRole("button", { name: /download/i }));
    await screen.findByText(/downloading/i);

    await waitFor(() => expect(progressHandler).toBeTruthy());
    progressHandler!({ payload: { received: 50, total: 100 } });
    expect(await screen.findByText(/50/)).toBeTruthy();

    resolveDownload({ path: "/tmp/done.dmg" });
    expect(await screen.findByRole("button", { name: /install & restart/i })).toBeTruthy();
  });

  it("cancels an in-flight download, aborts Rust download, and closes", async () => {
    let resolveDownload!: (value: unknown) => void;
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "check_for_updates") {
        return {
          status: "available",
          current: "0.1.6",
          latest: "0.1.7",
          notes: null,
          assetName: "Paiku.dmg",
          assetUrl: "https://example.com/Paiku.dmg",
          assetDigest: null,
        };
      }
      if (cmd === "download_update") {
        return new Promise((resolve) => {
          resolveDownload = resolve;
        });
      }
      if (cmd === "cancel_download") return undefined;
      return undefined;
    });

    const { onClose } = renderDialog();
    await screen.findByText(/update available/i);
    fireEvent.click(screen.getByRole("button", { name: /download/i }));
    await screen.findByText(/downloading/i);

    fireEvent.click(screen.getByRole("button", { name: /^cancel$/i }));
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("cancel_download");
      expect(onClose).toHaveBeenCalled();
    });

    resolveDownload({ path: "/tmp/late.dmg" });
    await waitFor(() => {
      expect(screen.queryByRole("button", { name: /install & restart/i })).toBeNull();
    });
  });

  it("treats Escape during download as cancel", async () => {
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "check_for_updates") {
        return {
          status: "available",
          current: "0.1.6",
          latest: "0.1.7",
          notes: null,
          assetName: "Paiku.dmg",
          assetUrl: "https://example.com/Paiku.dmg",
          assetDigest: null,
        };
      }
      if (cmd === "download_update") {
        return new Promise(() => {});
      }
      if (cmd === "cancel_download") return undefined;
      return undefined;
    });

    const { onClose } = renderDialog();
    await screen.findByText(/update available/i);
    fireEvent.click(screen.getByRole("button", { name: /download/i }));
    await screen.findByText(/downloading/i);

    fireEvent.keyDown(document, { key: "Escape" });
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("cancel_download");
      expect(onClose).toHaveBeenCalled();
    });
  });

  it("does not apply Ready after dismiss/reopen starts a new Checking session", async () => {
    let resolveDownload!: (value: unknown) => void;
    let resolveCheck!: (value: unknown) => void;
    let checkCount = 0;
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "check_for_updates") {
        checkCount += 1;
        if (checkCount === 1) {
          return {
            status: "available",
            current: "0.1.6",
            latest: "0.1.7",
            notes: null,
            assetName: "Paiku.dmg",
            assetUrl: "https://example.com/Paiku.dmg",
            assetDigest: null,
          };
        }
        return new Promise((resolve) => {
          resolveCheck = resolve;
        });
      }
      if (cmd === "download_update") {
        return new Promise((resolve) => {
          resolveDownload = resolve;
        });
      }
      if (cmd === "cancel_download") return undefined;
      return undefined;
    });

    const view = renderDialog();
    await screen.findByText(/update available/i);
    fireEvent.click(screen.getByRole("button", { name: /download/i }));
    await screen.findByText(/downloading/i);

    view.rerender(
      <UpdateDialog open={false} onClose={view.onClose} getRestartState={view.getRestartState} />,
    );
    view.rerender(
      <UpdateDialog open={true} onClose={view.onClose} getRestartState={view.getRestartState} />,
    );
    expect(await screen.findByText(/checking/i)).toBeTruthy();

    resolveDownload({ path: "/tmp/stale.dmg" });
    await waitFor(() => expect(screen.getByText(/checking/i)).toBeTruthy());
    expect(screen.queryByRole("button", { name: /install & restart/i })).toBeNull();

    resolveCheck({ status: "upToDate", current: "0.1.6", latest: "0.1.6" });
    expect(await screen.findByText(/up to date/i)).toBeTruthy();
  });

  it("keeps Ready with dmgPath after install failure so Install can be retried", async () => {
    let installCalls = 0;
    invoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "check_for_updates":
          return {
            status: "available",
            current: "0.1.6",
            latest: "0.1.7",
            notes: null,
            assetName: "Paiku.dmg",
            assetUrl: "https://example.com/Paiku.dmg",
            assetDigest: null,
          };
        case "download_update":
          return { path: "/tmp/paiku-update.dmg" };
        case "install_and_restart":
          installCalls += 1;
          if (installCalls === 1) throw new Error("install helper failed");
          return undefined;
        default:
          throw new Error(`unexpected invoke: ${cmd}`);
      }
    });

    renderDialog();
    await screen.findByText(/update available/i);
    fireEvent.click(screen.getByRole("button", { name: /download/i }));
    expect(await screen.findByRole("button", { name: /install & restart/i })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /install & restart/i }));
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(screen.getByText(/install helper failed/)).toBeTruthy();
    expect(screen.getByRole("button", { name: /install & restart/i })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /retry download/i })).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: /install & restart/i }));
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("install_and_restart", {
        dmgPath: "/tmp/paiku-update.dmg",
        restart: restartState,
      });
      expect(installCalls).toBe(2);
    });
  });
});
