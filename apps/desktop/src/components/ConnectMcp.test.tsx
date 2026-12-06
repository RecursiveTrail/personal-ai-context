import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
}));

import { ConnectMcp } from "./ConnectMcp";

beforeEach(() => {
  invoke.mockReset();
  Object.assign(navigator, {
    clipboard: { writeText: vi.fn().mockResolvedValue(undefined) },
  });
});
afterEach(() => cleanup());

describe("ConnectMcp", () => {
  it("shows setup prompt and Copy prompt; JSON is secondary", async () => {
    invoke.mockResolvedValue({
      mcpBinary: "/Apps/Chit.app/Contents/MacOS/personal-os-mcp",
      packPath: "/Users/me/.personal-os/personal-os",
    });
    render(<ConnectMcp />);
    expect(
      await screen.findByText(/copy this prompt into claude, cursor cli, or antigravity/i),
    ).toBeTruthy();
    expect(screen.getByText(/Configure Personal OS as a local MCP server/i)).toBeTruthy();
    expect(screen.getByRole("button", { name: /copy prompt/i })).toBeTruthy();
    expect(screen.getByText(/cursor mcp json/i)).toBeTruthy();
    expect(screen.queryByText(/Approve/i)).toBeNull();
  });

  it("copies the setup prompt on Copy prompt", async () => {
    invoke.mockResolvedValue({
      mcpBinary: "/bin/personal-os-mcp",
      packPath: "/pack",
    });
    render(<ConnectMcp />);
    fireEvent.click(await screen.findByRole("button", { name: /copy prompt/i }));
    await waitFor(() => {
      expect(navigator.clipboard.writeText).toHaveBeenCalled();
      const arg = (navigator.clipboard.writeText as ReturnType<typeof vi.fn>).mock
        .calls[0][0] as string;
      expect(arg).toContain("Configure Personal OS");
      expect(arg).toContain("/bin/personal-os-mcp");
      expect(arg).toContain("/pack");
      expect(arg).not.toContain("mcpServers");
    });
  });

  it("copies JSON from the secondary details section", async () => {
    invoke.mockResolvedValue({
      mcpBinary: "/bin/personal-os-mcp",
      packPath: "/pack",
    });
    render(<ConnectMcp />);
    fireEvent.click(await screen.findByRole("button", { name: /copy json/i }));
    await waitFor(() => {
      const arg = (navigator.clipboard.writeText as ReturnType<typeof vi.fn>).mock
        .calls[0][0] as string;
      expect(arg).toContain("mcpServers");
      expect(arg).toContain("/bin/personal-os-mcp");
      expect(arg).toContain("/pack");
    });
  });

  it("shows error and no copy buttons when invoke fails", async () => {
    invoke.mockRejectedValue("personal-os-mcp not found at /x/personal-os-mcp");
    render(<ConnectMcp />);
    await waitFor(() => {
      expect(screen.getByRole("alert").textContent).toMatch(/not found/i);
    });
    expect(screen.queryByRole("button", { name: /copy prompt/i })).toBeNull();
    expect(screen.queryByRole("button", { name: /copy json/i })).toBeNull();
  });
});
