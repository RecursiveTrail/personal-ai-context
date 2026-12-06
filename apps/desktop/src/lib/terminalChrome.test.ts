import { describe, expect, it } from "vitest";
import { DEFAULT_THEME, presetTheme } from "./terminalTheme";
import { chromeCssVars, chromeTokens } from "./terminalChrome";

describe("chromeTokens", () => {
  it("returns curated Soft (default) pack", () => {
    const t = chromeTokens(DEFAULT_THEME);
    expect(t.background).toBe("#eff1f5");
    expect(t.foreground).toBe("#4c4f69");
    expect(t.accent).toBe("#dc8a78");
    expect(t.danger).toBe("#d20f39");
    expect(t.surface).toBe("#e6e9ef");
    expect(t.surfaceElevated).toBe("#dce0e8");
    expect(t.border).toBe("#ccd0da");
    expect(t.muted).toBe("#6c6f85");
    expect(t.selection).toBe("#acb0be");
  });

  it("maps paiku-soft the same as Soft", () => {
    const t = chromeTokens({ ...DEFAULT_THEME, preset: "paiku-soft" });
    expect(t.background).toBe("#eff1f5");
    expect(t.accent).toBe("#dc8a78");
  });

  it("returns curated Solarized Dark pack", () => {
    const t = chromeTokens(presetTheme("solarized-dark")!);
    expect(t.background).toBe("#002b36");
    expect(t.surface).toBe("#073642");
    expect(t.foreground).toBe("#839496");
    expect(t.accent).toBe("#93a1a1");
    expect(t.danger).toBe("#dc322f");
  });

  it("returns curated Monokai pack", () => {
    const t = chromeTokens(presetTheme("monokai")!);
    expect(t.background).toBe("#272822");
    expect(t.surface).toBe("#1e1f1c");
    expect(t.foreground).toBe("#f8f8f2");
    expect(t.accent).toBe("#f8f8f0");
    expect(t.danger).toBe("#f92672");
  });

  it("derives custom from fg/bg/cursor", () => {
    const t = chromeTokens({
      preset: "custom",
      fontFamily: "monospace",
      fontSize: 14,
      foreground: "#eeeeee",
      background: "#111111",
      cursor: "#00ffaa",
    });
    expect(t.background).toBe("#111111");
    expect(t.foreground).toBe("#eeeeee");
    expect(t.accent).toBe("#00ffaa");
    expect(t.surface).not.toBe("#111111");
    expect(t.muted).toBeTruthy();
    expect(t.danger).toBeTruthy();
  });
});

describe("chromeCssVars", () => {
  it("maps tokens to --term-* custom properties", () => {
    const vars = chromeCssVars(chromeTokens(DEFAULT_THEME));
    expect(vars["--term-bg"]).toBe("#eff1f5");
    expect(vars["--term-fg"]).toBe("#4c4f69");
    expect(vars["--term-surface"]).toBe("#e6e9ef");
    expect(vars["--term-surface-elevated"]).toBe("#dce0e8");
    expect(vars["--term-border"]).toBe("#ccd0da");
    expect(vars["--term-muted"]).toBe("#6c6f85");
    expect(vars["--term-accent"]).toBe("#dc8a78");
    expect(vars["--term-selection"]).toBe("#acb0be");
    expect(vars["--term-danger"]).toBe("#d20f39");
  });
});
