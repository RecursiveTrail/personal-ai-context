import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const listWorkspaceDir = vi.fn();
const resolveWorkspacePath = vi.fn();
const revealWorkspacePath = vi.fn();

vi.mock("../lib/tauriApi", () => ({
  listWorkspaceDir: (...args: unknown[]) => listWorkspaceDir(...args),
  resolveWorkspacePath: (...args: unknown[]) => resolveWorkspacePath(...args),
  revealWorkspacePath: (...args: unknown[]) => revealWorkspacePath(...args),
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

  it("copies absolute path via resolveWorkspacePath", async () => {
    await openContextMenuOnFile();
    fireEvent.click(await screen.findByRole("menuitem", { name: "Copy Absolute Path" }));
    await waitFor(() => {
      expect(resolveWorkspacePath).toHaveBeenCalledWith("src/a.ts");
      expect(navigator.clipboard.writeText).toHaveBeenCalledWith("/tmp/ws/src/a.ts");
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
