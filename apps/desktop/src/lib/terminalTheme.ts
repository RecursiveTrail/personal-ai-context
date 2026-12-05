import type { ITheme } from "@xterm/xterm";
import type { TerminalTheme } from "./tauriApi";

/** Keep in sync with `preset_theme` in src-tauri/src/terminal_prefs.rs. */
export const DEFAULT_FONT_FAMILY =
  "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace";
export const MIN_FONT_SIZE = 10;
export const MAX_FONT_SIZE = 32;

export type PresetId = "default" | "solarized-dark" | "monokai";

function theme(
  preset: PresetId,
  foreground: string,
  background: string,
  cursor: string,
  fontSize = 15,
): TerminalTheme {
  return { preset, fontFamily: DEFAULT_FONT_FAMILY, fontSize, foreground, background, cursor };
}

/**
 * Default = Catppuccin Mocha — soft contrast, easy on long agent transcripts
 * (Claude / Codex / shell tools), with a clear ANSI palette for diffs and status.
 */
export const TERMINAL_PRESETS: { id: PresetId; label: string; theme: TerminalTheme }[] = [
  {
    id: "default",
    label: "Agent (Catppuccin)",
    theme: theme("default", "#cdd6f4", "#1e1e2e", "#f5e0dc", 15),
  },
  {
    id: "solarized-dark",
    label: "Solarized Dark",
    theme: theme("solarized-dark", "#839496", "#002b36", "#93a1a1", 14),
  },
  {
    id: "monokai",
    label: "Monokai",
    theme: theme("monokai", "#f8f8f2", "#272822", "#f8f8f0", 14),
  },
];

export function presetTheme(id: string): TerminalTheme | null {
  const found = TERMINAL_PRESETS.find((p) => p.id === id);
  return found ? { ...found.theme } : null;
}

export const DEFAULT_THEME: TerminalTheme = presetTheme("default")!;

/** Full xterm theme including ANSI colors matched to the preset (or fg/bg/cursor only). */
export function toXtermTheme(theme: TerminalTheme): ITheme {
  const base: ITheme = {
    foreground: theme.foreground,
    background: theme.background,
    cursor: theme.cursor,
    cursorAccent: theme.background,
  };
  switch (theme.preset) {
    case "default":
      // Catppuccin Mocha
      return {
        ...base,
        selectionBackground: "#585b70",
        selectionForeground: "#cdd6f4",
        black: "#45475a",
        red: "#f38ba8",
        green: "#a6e3a1",
        yellow: "#f9e2af",
        blue: "#89b4fa",
        magenta: "#f5c2e7",
        cyan: "#94e2d5",
        white: "#bac2de",
        brightBlack: "#585b70",
        brightRed: "#f38ba8",
        brightGreen: "#a6e3a1",
        brightYellow: "#f9e2af",
        brightBlue: "#89b4fa",
        brightMagenta: "#f5c2e7",
        brightCyan: "#94e2d5",
        brightWhite: "#a6adc8",
      };
    case "solarized-dark":
      return {
        ...base,
        selectionBackground: "#073642",
        black: "#073642",
        red: "#dc322f",
        green: "#859900",
        yellow: "#b58900",
        blue: "#268bd2",
        magenta: "#d33682",
        cyan: "#2aa198",
        white: "#eee8d5",
        brightBlack: "#002b36",
        brightRed: "#cb4b16",
        brightGreen: "#586e75",
        brightYellow: "#657b83",
        brightBlue: "#839496",
        brightMagenta: "#6c71c4",
        brightCyan: "#93a1a1",
        brightWhite: "#fdf6e3",
      };
    case "monokai":
      return {
        ...base,
        selectionBackground: "#49483e",
        black: "#272822",
        red: "#f92672",
        green: "#a6e22e",
        yellow: "#f4bf75",
        blue: "#66d9ef",
        magenta: "#ae81ff",
        cyan: "#a1efe4",
        white: "#f8f8f2",
        brightBlack: "#75715e",
        brightRed: "#f92672",
        brightGreen: "#a6e22e",
        brightYellow: "#f4bf75",
        brightBlue: "#66d9ef",
        brightMagenta: "#ae81ff",
        brightCyan: "#a1efe4",
        brightWhite: "#f9f8f5",
      };
    default:
      return base;
  }
}
