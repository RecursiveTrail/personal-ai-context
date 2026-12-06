import type { TerminalTheme } from "./tauriApi";

const DEFAULT_FONT_FAMILY =
  "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace";

export type ThemePresetId =
  | "paiku-soft"
  | "light-plus"
  | "quiet-light"
  | "dark-plus"
  | "solarized-dark"
  | "monokai";

export type WorkbenchTokens = {
  canvas: string;
  surface: string;
  surfaceLow: string;
  surfaceElevated: string;
  ink: string;
  inkMuted: string;
  outline: string;
  outlineVariant: string;
  line: string;
  primary: string;
  primaryHover: string;
  onPrimary: string;
  danger: string;
  onDanger: string;
  dangerHover: string;
  colorScheme: "light" | "dark";
};

export type EditorTokens = {
  background: string;
  foreground: string;
  gutter: string;
  lineHighlight: string;
  border: string;
  selection: string;
  tabBar: string;
  muted: string;
};

export type ThemePreset = {
  id: ThemePresetId;
  label: string;
  workbench: WorkbenchTokens;
  editor: EditorTokens;
  terminal: TerminalTheme;
};

function term(
  preset: string,
  foreground: string,
  background: string,
  cursor: string,
  fontSize = 14,
): TerminalTheme {
  return {
    preset,
    fontFamily: DEFAULT_FONT_FAMILY,
    fontSize,
    foreground,
    background,
    cursor,
  };
}

/** Built-in themes inspired by VS Code defaults + current Paiku Soft. */
export const THEME_PRESETS: ThemePreset[] = [
  {
    id: "paiku-soft",
    label: "Paiku Soft",
    workbench: {
      canvas: "#fff8f5",
      surface: "#ffffff",
      surfaceLow: "#faf2ee",
      surfaceElevated: "#f4ece8",
      ink: "#1e1b19",
      inkMuted: "#3e4948",
      outline: "#6e7979",
      outlineVariant: "#bec9c8",
      line: "#e7e2da",
      primary: "#0f6e6e",
      primaryHover: "#005454",
      onPrimary: "#ffffff",
      danger: "#8f2d2d",
      onDanger: "#ffffff",
      dangerHover: "#772424",
      colorScheme: "light",
    },
    editor: {
      background: "#eff1f5",
      foreground: "#4c4f69",
      gutter: "#6c6f85",
      lineHighlight: "#e6e9ef",
      border: "#ccd0da",
      selection: "#acb0be",
      tabBar: "#e6e9ef",
      muted: "#6c6f85",
    },
    terminal: term("paiku-soft", "#4c4f69", "#eff1f5", "#dc8a78", 15),
  },
  {
    id: "light-plus",
    label: "Light+",
    workbench: {
      canvas: "#f3f3f3",
      surface: "#ffffff",
      surfaceLow: "#f8f8f8",
      surfaceElevated: "#e8e8e8",
      ink: "#333333",
      inkMuted: "#6c6c6c",
      outline: "#717171",
      outlineVariant: "#c8c8c8",
      line: "#e5e5e5",
      primary: "#005fb8",
      primaryHover: "#004578",
      onPrimary: "#ffffff",
      danger: "#c72e0f",
      onDanger: "#ffffff",
      dangerHover: "#a3260c",
      colorScheme: "light",
    },
    editor: {
      background: "#ffffff",
      foreground: "#000000",
      gutter: "#237893",
      lineHighlight: "#f0f0f0",
      border: "#e5e5e5",
      selection: "#add6ff",
      tabBar: "#f3f3f3",
      muted: "#6c6c6c",
    },
    terminal: term("light-plus", "#333333", "#ffffff", "#005fb8", 14),
  },
  {
    id: "quiet-light",
    label: "Quiet Light",
    workbench: {
      canvas: "#f5f2e9",
      surface: "#f5f2e9",
      surfaceLow: "#efe9db",
      surfaceElevated: "#e4dcc8",
      ink: "#333333",
      inkMuted: "#6a6a6a",
      outline: "#7a7a7a",
      outlineVariant: "#c9c2b2",
      line: "#ddd6c4",
      primary: "#4b69c6",
      primaryHover: "#3a54a0",
      onPrimary: "#ffffff",
      danger: "#aa3731",
      onDanger: "#ffffff",
      dangerHover: "#8c2d28",
      colorScheme: "light",
    },
    editor: {
      background: "#f5f2e9",
      foreground: "#333333",
      gutter: "#6a6a6a",
      lineHighlight: "#efe9db",
      border: "#ddd6c4",
      selection: "#c9d0d9",
      tabBar: "#efe9db",
      muted: "#6a6a6a",
    },
    terminal: term("quiet-light", "#333333", "#f5f2e9", "#4b69c6", 14),
  },
  {
    id: "dark-plus",
    label: "Dark+",
    workbench: {
      canvas: "#1e1e1e",
      surface: "#252526",
      surfaceLow: "#2d2d2d",
      surfaceElevated: "#333333",
      ink: "#cccccc",
      inkMuted: "#9d9d9d",
      outline: "#858585",
      outlineVariant: "#3c3c3c",
      line: "#3c3c3c",
      primary: "#0e639c",
      primaryHover: "#1177bb",
      onPrimary: "#ffffff",
      danger: "#f14c4c",
      onDanger: "#ffffff",
      dangerHover: "#d63a3a",
      colorScheme: "dark",
    },
    editor: {
      background: "#1e1e1e",
      foreground: "#d4d4d4",
      gutter: "#858585",
      lineHighlight: "#2a2a2a",
      border: "#3c3c3c",
      selection: "#264f78",
      tabBar: "#252526",
      muted: "#858585",
    },
    terminal: term("dark-plus", "#cccccc", "#1e1e1e", "#ffffff", 14),
  },
  {
    id: "solarized-dark",
    label: "Solarized Dark",
    workbench: {
      canvas: "#002b36",
      surface: "#073642",
      surfaceLow: "#003847",
      surfaceElevated: "#094352",
      ink: "#839496",
      inkMuted: "#657b83",
      outline: "#586e75",
      outlineVariant: "#094352",
      line: "#094352",
      primary: "#268bd2",
      primaryHover: "#2aa1f0",
      onPrimary: "#002b36",
      danger: "#dc322f",
      onDanger: "#fdf6e3",
      dangerHover: "#cb4b16",
      colorScheme: "dark",
    },
    editor: {
      background: "#002b36",
      foreground: "#839496",
      gutter: "#586e75",
      lineHighlight: "#073642",
      border: "#094352",
      selection: "#073642",
      tabBar: "#073642",
      muted: "#657b83",
    },
    terminal: term("solarized-dark", "#839496", "#002b36", "#93a1a1", 14),
  },
  {
    id: "monokai",
    label: "Monokai",
    workbench: {
      canvas: "#272822",
      surface: "#1e1f1c",
      surfaceLow: "#2e2f29",
      surfaceElevated: "#3e3d32",
      ink: "#f8f8f2",
      inkMuted: "#a6a69a",
      outline: "#75715e",
      outlineVariant: "#49483e",
      line: "#49483e",
      primary: "#a6e22e",
      primaryHover: "#b8f03e",
      onPrimary: "#272822",
      danger: "#f92672",
      onDanger: "#f8f8f2",
      dangerHover: "#e01b62",
      colorScheme: "dark",
    },
    editor: {
      background: "#272822",
      foreground: "#f8f8f2",
      gutter: "#75715e",
      lineHighlight: "#3e3d32",
      border: "#49483e",
      selection: "#49483e",
      tabBar: "#1e1f1c",
      muted: "#75715e",
    },
    terminal: term("monokai", "#f8f8f2", "#272822", "#f8f8f0", 14),
  },
];

export const DEFAULT_THEME_PRESET_ID: ThemePresetId = "paiku-soft";

export function getThemePreset(id: string): ThemePreset | null {
  const normalized = id === "default" ? "paiku-soft" : id;
  return THEME_PRESETS.find((p) => p.id === normalized) ?? null;
}

export function workbenchCssVars(tokens: WorkbenchTokens): Record<string, string> {
  return {
    "--canvas": tokens.canvas,
    "--surface": tokens.surface,
    "--surface-low": tokens.surfaceLow,
    "--surface-container": tokens.surfaceElevated,
    "--ink": tokens.ink,
    "--ink-muted": tokens.inkMuted,
    "--outline": tokens.outline,
    "--outline-variant": tokens.outlineVariant,
    "--line": tokens.line,
    "--primary": tokens.primary,
    "--primary-hover": tokens.primaryHover,
    "--on-primary": tokens.onPrimary,
    "--danger": tokens.danger,
    "--on-danger": tokens.onDanger,
    "--danger-hover": tokens.dangerHover,
    "color-scheme": tokens.colorScheme,
  };
}

export function editorCssVars(tokens: EditorTokens): Record<string, string> {
  return {
    "--editor-bg": tokens.background,
    "--editor-fg": tokens.foreground,
    "--editor-gutter": tokens.gutter,
    "--editor-line-highlight": tokens.lineHighlight,
    "--editor-border": tokens.border,
    "--editor-selection": tokens.selection,
    "--editor-tab-bar": tokens.tabBar,
    "--editor-muted": tokens.muted,
  };
}
