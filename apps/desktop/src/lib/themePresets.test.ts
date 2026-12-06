import { describe, expect, it } from "vitest";
import {
  DEFAULT_THEME_PRESET_ID,
  THEME_PRESETS,
  editorCssVars,
  getThemePreset,
  workbenchCssVars,
} from "./themePresets";

describe("themePresets", () => {
  it("includes the VS Code–inspired catalog with Paiku Soft default", () => {
    const ids = THEME_PRESETS.map((p) => p.id);
    expect(ids).toEqual([
      "paiku-soft",
      "light-plus",
      "quiet-light",
      "dark-plus",
      "solarized-dark",
      "monokai",
    ]);
    expect(DEFAULT_THEME_PRESET_ID).toBe("paiku-soft");
    expect(getThemePreset("default")?.id).toBe("paiku-soft");
  });

  it("maps workbench and editor tokens to CSS vars", () => {
    const soft = getThemePreset("paiku-soft")!;
    const wb = workbenchCssVars(soft.workbench);
    expect(wb["--canvas"]).toBe("#fff8f5");
    expect(wb["--primary"]).toBe("#0f6e6e");
    expect(wb["color-scheme"]).toBe("light");
    const ed = editorCssVars(soft.editor);
    expect(ed["--editor-bg"]).toBe("#eff1f5");
    expect(ed["--editor-fg"]).toBe("#4c4f69");
  });

  it("dark-plus is a dark color-scheme", () => {
    expect(getThemePreset("dark-plus")!.workbench.colorScheme).toBe("dark");
  });
});
