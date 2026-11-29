import type { TerminalTheme } from "./tauriApi";

/** Keep in sync with `preset_theme` in src-tauri/src/terminal_prefs.rs. */
export const DEFAULT_FONT_FAMILY =
  "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace";
export const MIN_FONT_SIZE = 10;
export const MAX_FONT_SIZE = 32;

export type PresetId = "default" | "solarized-dark" | "monokai";

function theme(preset: PresetId, foreground: string, background: string, cursor: string): TerminalTheme {
  return { preset, fontFamily: DEFAULT_FONT_FAMILY, fontSize: 14, foreground, background, cursor };
}

export const TERMINAL_PRESETS: { id: PresetId; label: string; theme: TerminalTheme }[] = [
  { id: "default", label: "Default", theme: theme("default", "#f5f0eb", "#1e1b19", "#f5f0eb") },
  {
    id: "solarized-dark",
    label: "Solarized Dark",
    theme: theme("solarized-dark", "#839496", "#002b36", "#93a1a1"),
  },
  { id: "monokai", label: "Monokai", theme: theme("monokai", "#f8f8f2", "#272822", "#f8f8f0") },
];

export function presetTheme(id: string): TerminalTheme | null {
  const found = TERMINAL_PRESETS.find((p) => p.id === id);
  return found ? { ...found.theme } : null;
}

export const DEFAULT_THEME: TerminalTheme = presetTheme("default")!;
