import { describe, expect, it } from "vitest";
import { mcpSetupPrompt } from "./mcpSetupPrompt";

describe("mcpSetupPrompt", () => {
  it("includes binary, pack path, and personal-os server name", () => {
    const text = mcpSetupPrompt({
      mcpBinary: "/Apps/Chit.app/Contents/MacOS/personal-os-mcp",
      packPath: "/Users/me/.personal-os/personal-os",
    });
    expect(text).toContain("personal-os");
    expect(text).toContain("/Apps/Chit.app/Contents/MacOS/personal-os-mcp");
    expect(text).toContain("/Users/me/.personal-os/personal-os");
    expect(text).toContain('--pack');
    expect(text).toMatch(/Claude Code|Cursor CLI|Antigravity/);
    expect(text).not.toContain("mcpServers");
  });
});
