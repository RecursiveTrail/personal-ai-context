import { describe, expect, it } from "vitest";
import { ansiPaletteHex, DEFAULT_THEME, presetTheme, toXtermTheme } from "./terminalTheme";

describe("toXtermTheme cursor contrast", () => {
  it("keeps Soft cursor distinct from background", () => {
    const t = toXtermTheme(DEFAULT_THEME);
    expect(t.cursor).toBe("#dc8a78");
    expect(t.cursor).not.toBe(t.background);
    expect(t.cursorAccent).toBeTruthy();
  });

  it("nudges custom cursor when equal to background", () => {
    const t = toXtermTheme({
      preset: "custom",
      fontFamily: "monospace",
      fontSize: 14,
      foreground: "#eee",
      background: "#111",
      cursor: "#111",
    });
    expect(t.cursor).not.toBe("#111");
  });
});

describe("ansiPaletteHex", () => {
  it("returns 16 Soft colors matching xterm (not hard black)", () => {
    const ansi = ansiPaletteHex(DEFAULT_THEME);
    expect(ansi).toHaveLength(16);
    expect(ansi[0]).toBe("#5c5f77");
    expect(ansi[1]).toBe("#d20f39");
    expect(ansi[8]).toBe("#6c6f85");
  });

  it("returns Monokai blacks from the preset", () => {
    const ansi = ansiPaletteHex(presetTheme("monokai")!);
    expect(ansi[0]).toBe("#272822");
    expect(ansi[15]).toBe("#f9f8f5");
  });
});
