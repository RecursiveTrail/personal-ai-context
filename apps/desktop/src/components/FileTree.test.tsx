import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const listWorkspaceDir = vi.fn();
const resolveWorkspacePath = vi.fn();
const revealWorkspacePath = vi.fn();
const writeClipboardText = vi.fn();

vi.mock("../lib/tauriApi", () => ({
  listWorkspaceDir: (...args: unknown[]) => listWorkspaceDir(...args),
  resolveWorkspacePath: (...args: unknown[]) => resolveWorkspacePath(...args),
  revealWorkspacePath: (...args: unknown[]) => revealWorkspacePath(...args),
  writeClipboardText: (...args: unknown[]) => writeClipboardText(...args),
}));

vi.mock("../lib/revealLabel", async () => {
  const actual = await vi.importActual<typeof import("../lib/revealLabel")>("../lib/revealLabel");
  return {
    ...actual,
    detectOs: () => "macos" as const,
  };
});

import { FileTree } from "./FileTree";

beforeEach(() => {
  listWorkspaceDir.mockReset();
  resolveWorkspacePath.mockReset();
  revealWorkspacePath.mockReset();
  writeClipboardText.mockReset();
  writeClipboardText.mockResolvedValue(undefined);
  listWorkspaceDir.mockResolvedValue([{ name: "a.ts", path: "src/a.ts", kind: "file" }]);
  resolveWorkspacePath.mockResolvedValue("/tmp/ws/src/a.ts");
  revealWorkspacePath.mockResolvedValue(undefined);
  Object.assign(navigator, {
    clipboard: { writeText: vi.fn().mockResolvedValue(undefined) },
  });
});

afterEach(cleanup);

async function openContextMenuOnFile() {
  render(
    <FileTree
      workspaceCwd="/tmp/ws"
      open
      onToggleOpen={() => {}}
      selectedPath={null}
      onSelectFile={() => {}}
    />,
  );
  const fileBtn = await screen.findByRole("button", { name: /a\.ts/ });
  fireEvent.contextMenu(fileBtn);
  return fileBtn;
}

describe("FileTree context menu", () => {
  it("shows Copy Path, Copy Absolute Path, and platform reveal on right-click", async () => {
    await openContextMenuOnFile();

    const menu = await screen.findByRole("menu");
    expect(menu).toBeTruthy();
    expect(screen.getByRole("menuitem", { name: "Copy Path" })).toBeTruthy();
    expect(screen.getByRole("menuitem", { name: "Copy Absolute Path" })).toBeTruthy();
    expect(screen.getByRole("menuitem", { name: "Reveal in Finder" })).toBeTruthy();
  });

  it("copies relative path to clipboard", async () => {
    await openContextMenuOnFile();
    fireEvent.click(await screen.findByRole("menuitem", { name: "Copy Path" }));
    await waitFor(() => {
      expect(navigator.clipboard.writeText).toHaveBeenCalledWith("src/a.ts");
    });
  });

  it("copies absolute path during the click, before resolve finishes", async () => {
    let resolvePath!: (value: string) => void;
    resolveWorkspacePath.mockReturnValue(
      new Promise<string>((resolve) => {
        resolvePath = resolve;
      }),
    );
    await openContextMenuOnFile();
    fireEvent.click(await screen.findByRole("menuitem", { name: "Copy Absolute Path" }));
    expect(navigator.clipboard.writeText).toHaveBeenCalledWith("/tmp/ws/src/a.ts");
    expect(writeClipboardText).not.toHaveBeenCalled();
    resolvePath("/private/tmp/ws/src/a.ts");
    await waitFor(() => {
      expect(writeClipboardText).toHaveBeenCalledWith("/private/tmp/ws/src/a.ts");
    });
  });

  it("writes the absolute path through the OS clipboard when the web clipboard rejects", async () => {
    (navigator.clipboard.writeText as ReturnType<typeof vi.fn>).mockRejectedValue(
      new Error("NotAllowedError"),
    );
    await openContextMenuOnFile();
    fireEvent.click(await screen.findByRole("menuitem", { name: "Copy Absolute Path" }));
    await waitFor(() => {
      expect(writeClipboardText).toHaveBeenCalledWith("/tmp/ws/src/a.ts");
    });
  });

  it("reveals via revealWorkspacePath", async () => {
    await openContextMenuOnFile();
    fireEvent.click(await screen.findByRole("menuitem", { name: "Reveal in Finder" }));
    await waitFor(() => {
      expect(revealWorkspacePath).toHaveBeenCalledWith("src/a.ts");
    });
  });
});
