import type { TerminalTheme } from "./tauriApi";

export type TerminalChromeTokens = {
  background: string;
  surface: string;
  surfaceElevated: string;
  border: string;
  foreground: string;
  muted: string;
  accent: string;
  selection: string;
  danger: string;
};

const SOFT_PACK: TerminalChromeTokens = {
  background: "#eff1f5",
  surface: "#e6e9ef",
  surfaceElevated: "#dce0e8",
  border: "#ccd0da",
  foreground: "#4c4f69",
  muted: "#6c6f85",
  accent: "#dc8a78",
  selection: "#acb0be",
  danger: "#d20f39",
};

const SOLARIZED_DARK_PACK: TerminalChromeTokens = {
  background: "#002b36",
  surface: "#073642",
  surfaceElevated: "#094352",
  border: "#586e75",
  foreground: "#839496",
  muted: "#657b83",
  accent: "#93a1a1",
  selection: "#073642",
  danger: "#dc322f",
};

const MONOKAI_PACK: TerminalChromeTokens = {
  background: "#272822",
  surface: "#1e1f1c",
  surfaceElevated: "#3e3d32",
  border: "#49483e",
  foreground: "#f8f8f2",
  muted: "#75715e",
  accent: "#f8f8f0",
  selection: "#49483e",
  danger: "#f92672",
};

const CURATED: Record<string, TerminalChromeTokens> = {
  default: SOFT_PACK,
  "paiku-soft": SOFT_PACK,
  "quiet-light": {
    background: "#f5f2e9",
    surface: "#efe9db",
    surfaceElevated: "#e4dcc8",
    border: "#ddd6c4",
    foreground: "#333333",
    muted: "#6a6a6a",
    accent: "#4b69c6",
    selection: "#c9d0d9",
    danger: "#aa3731",
  },
  "light-plus": {
    background: "#ffffff",
    surface: "#f3f3f3",
    surfaceElevated: "#e8e8e8",
    border: "#e5e5e5",
    foreground: "#333333",
    muted: "#6c6c6c",
    accent: "#005fb8",
    selection: "#add6ff",
    danger: "#c72e0f",
  },
  "dark-plus": {
    background: "#1e1e1e",
    surface: "#252526",
    surfaceElevated: "#333333",
    border: "#3c3c3c",
    foreground: "#cccccc",
    muted: "#858585",
    accent: "#ffffff",
    selection: "#264f78",
    danger: "#f14c4c",
  },
  "solarized-dark": SOLARIZED_DARK_PACK,
  monokai: MONOKAI_PACK,
};

const HEX6 = /^#([0-9a-fA-F]{6})$/;

function parseHex6(hex: string): [number, number, number] | null {
  const m = HEX6.exec(hex);
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 0xff, (n >> 8) & 0xff, n & 0xff];
}

function toHex6(r: number, g: number, b: number): string {
  const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
  return (
    "#" +
    [clamp(r), clamp(g), clamp(b)]
      .map((v) => v.toString(16).padStart(2, "0"))
      .join("")
  );
}

/** Mix 6-digit hex colors; `t` is 0–1 toward `b`. Invalid hex falls back to inputs. */
function mixHex(a: string, b: string, t: number): string {
  const pa = parseHex6(a);
  const pb = parseHex6(b);
  if (!pa || !pb) return t < 0.5 ? a : b;
  return toHex6(
    pa[0] + (pb[0] - pa[0]) * t,
    pa[1] + (pb[1] - pa[1]) * t,
    pa[2] + (pb[2] - pa[2]) * t,
  );
}

function deriveCustom(theme: TerminalTheme): TerminalChromeTokens {
  const background = theme.background;
  const foreground = theme.foreground;
  const accent = theme.cursor;
  const surface = mixHex(background, foreground, 0.08);
  const surfaceElevated = mixHex(background, foreground, 0.14);
  const border = mixHex(background, foreground, 0.22);
  const muted = mixHex(foreground, background, 0.35);
  return {
    background,
    surface,
    surfaceElevated,
    border,
    foreground,
    muted,
    accent,
    selection: surfaceElevated,
    danger: "#e64553",
  };
}

export function chromeTokens(theme: TerminalTheme): TerminalChromeTokens {
  const curated = CURATED[theme.preset];
  if (curated) return { ...curated };
  return deriveCustom(theme);
}

export function chromeCssVars(tokens: TerminalChromeTokens): Record<string, string> {
  return {
    "--term-bg": tokens.background,
    "--term-surface": tokens.surface,
    "--term-surface-elevated": tokens.surfaceElevated,
    "--term-border": tokens.border,
    "--term-fg": tokens.foreground,
    "--term-muted": tokens.muted,
    "--term-accent": tokens.accent,
    "--term-selection": tokens.selection,
    "--term-danger": tokens.danger,
  };
}
