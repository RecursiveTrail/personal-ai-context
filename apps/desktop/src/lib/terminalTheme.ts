import type { ITheme } from "@xterm/xterm";
import type { TerminalTheme } from "./tauriApi";
import { THEME_PRESETS, getThemePreset } from "./themePresets";

/** Keep in sync with `preset_theme` in src-tauri/src/terminal_prefs.rs. */
export const DEFAULT_FONT_FAMILY =
  "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace";
export const MIN_FONT_SIZE = 10;
export const MAX_FONT_SIZE = 32;

export type PresetId = string;

/**
 * Terminal presets from the shared layered theme catalog.
 */
export const TERMINAL_PRESETS: { id: string; label: string; theme: TerminalTheme }[] =
  THEME_PRESETS.map((p) => ({
    id: p.id,
    label: p.label,
    theme: { ...p.terminal },
  }));

export function presetTheme(id: string): TerminalTheme | null {
  const found = getThemePreset(id);
  return found ? { ...found.terminal } : null;
}

export const DEFAULT_THEME: TerminalTheme = presetTheme("paiku-soft")!;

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

/** 16 ANSI colors (normal + bright) for the native grid, matching `toXtermTheme`. */
export function ansiPaletteHex(theme: TerminalTheme): string[] {
  const t = toXtermTheme(theme);
  const fallback = theme.foreground;
  return [
    t.black,
    t.red,
    t.green,
    t.yellow,
    t.blue,
    t.magenta,
    t.cyan,
    t.white,
    t.brightBlack,
    t.brightRed,
    t.brightGreen,
    t.brightYellow,
    t.brightBlue,
    t.brightMagenta,
    t.brightCyan,
    t.brightWhite,
  ].map((c) => c ?? fallback);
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
  const preset = theme.preset === "default" ? "paiku-soft" : theme.preset;
  switch (preset) {
    case "paiku-soft":
    case "quiet-light":
      // Catppuccin Latte / Quiet Light ANSI
      return {
        ...base,
        selectionBackground: "#acb0be",
        selectionForeground: theme.foreground,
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
    case "light-plus":
      return {
        ...base,
        selectionBackground: "#add6ff",
        selectionForeground: "#000000",
        black: "#000000",
        red: "#cd3131",
        green: "#00bc00",
        yellow: "#949800",
        blue: "#0451a5",
        magenta: "#bc05bc",
        cyan: "#0598bc",
        white: "#555555",
        brightBlack: "#666666",
        brightRed: "#cd3131",
        brightGreen: "#14ce14",
        brightYellow: "#b5ba00",
        brightBlue: "#0451a5",
        brightMagenta: "#bc05bc",
        brightCyan: "#0598bc",
        brightWhite: "#a5a5a5",
      };
    case "dark-plus":
      return {
        ...base,
        selectionBackground: "#264f78",
        black: "#000000",
        red: "#cd3131",
        green: "#0dbc79",
        yellow: "#e5e510",
        blue: "#2472c8",
        magenta: "#bc3fbc",
        cyan: "#11a8cd",
        white: "#e5e5e5",
        brightBlack: "#666666",
        brightRed: "#f14c4c",
        brightGreen: "#23d18b",
        brightYellow: "#f5f543",
        brightBlue: "#3b8eea",
        brightMagenta: "#d670d6",
        brightCyan: "#29b8db",
        brightWhite: "#e5e5e5",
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
