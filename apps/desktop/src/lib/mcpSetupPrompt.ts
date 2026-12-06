import type { McpConnectInfo } from "./tauriApi";

/** Universal agent prompt to configure Personal OS MCP without hand-editing JSON. */
export function mcpSetupPrompt(info: McpConnectInfo): string {
  return [
    "Configure Personal OS as a local MCP server for this machine.",
    "",
    'Add an MCP server named "personal-os" that runs:',
    `  command: ${info.mcpBinary}`,
    `  args: ["--pack", "${info.packPath}"]`,
    "",
    "Use whatever MCP config your tool expects (Claude Code, Cursor CLI, Antigravity, etc.). Prefer the tool’s normal MCP setup flow over asking me to edit JSON by hand. Confirm when the server is registered.",
  ].join("\n");
}
