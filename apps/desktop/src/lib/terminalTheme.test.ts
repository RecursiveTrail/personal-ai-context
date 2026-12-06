import { describe, expect, it } from "vitest";
import { DEFAULT_THEME, toXtermTheme } from "./terminalTheme";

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
