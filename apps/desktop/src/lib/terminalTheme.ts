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
 * Default = Catppuccin Latte — soft light for long agent transcripts,
 * matching the light Shelves / Skills chrome.
 */
export const TERMINAL_PRESETS: { id: PresetId; label: string; theme: TerminalTheme }[] = [
  {
    id: "default",
    label: "Soft (Catppuccin Latte)",
    theme: theme("default", "#4c4f69", "#eff1f5", "#dc8a78", 15),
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

const FALLBACK_CURSOR = "#dc8a78";

function sameColor(a: string, b: string): boolean {
  return a.trim().toLowerCase() === b.trim().toLowerCase();
}

/** Ensure block cursor stays visible against the terminal background. */
function contrastingCursor(theme: TerminalTheme): { cursor: string; cursorAccent: string } {
  let cursor = theme.cursor;
  if (sameColor(cursor, theme.background)) {
    cursor = sameColor(theme.foreground, theme.background)
      ? FALLBACK_CURSOR
      : theme.foreground;
  }
  const cursorAccent = sameColor(cursor, theme.background)
    ? theme.foreground
    : theme.background;
  return { cursor, cursorAccent };
}

/** Full xterm theme including ANSI colors matched to the preset (or fg/bg/cursor only). */
export function toXtermTheme(theme: TerminalTheme): ITheme {
  const { cursor, cursorAccent } = contrastingCursor(theme);
  const base: ITheme = {
    foreground: theme.foreground,
    background: theme.background,
    cursor,
    cursorAccent,
  };
  switch (theme.preset) {
    case "default":
      // Catppuccin Latte
      return {
        ...base,
        selectionBackground: "#acb0be",
        selectionForeground: "#4c4f69",
        black: "#5c5f77",
        red: "#d20f39",
        green: "#40a02b",
        yellow: "#df8e1d",
        blue: "#1e66f5",
        magenta: "#ea76cb",
        cyan: "#179299",
        white: "#acb0be",
        brightBlack: "#6c6f85",
        brightRed: "#d20f39",
        brightGreen: "#40a02b",
        brightYellow: "#df8e1d",
        brightBlue: "#1e66f5",
        brightMagenta: "#ea76cb",
        brightCyan: "#179299",
        brightWhite: "#bcc0cc",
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
