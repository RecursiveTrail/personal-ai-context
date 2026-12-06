import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ThemePreferences } from "./ThemePreferences";
import { DEFAULT_THEME, presetTheme } from "../lib/terminalTheme";

afterEach(cleanup);

describe("ThemePreferences", () => {
  it("applies terminal preset fields when Terminal preset changes", () => {
    const onTerminalChange = vi.fn();
    render(
      <ThemePreferences
        workbenchThemeId="paiku-soft"
        editorThemeId="paiku-soft"
        terminalTheme={DEFAULT_THEME}
        onWorkbenchChange={vi.fn()}
        onEditorChange={vi.fn()}
        onTerminalChange={onTerminalChange}
      />,
    );
    const terminalColors = screen.getByRole("region", { name: "Terminal colors" });
    fireEvent.change(terminalColors.querySelector("select")!, { target: { value: "monokai" } });
    expect(onTerminalChange).toHaveBeenCalledWith({
      preset: "monokai",
      fontFamily: DEFAULT_THEME.fontFamily,
      fontSize: 14,
      foreground: "#f8f8f2",
      background: "#272822",
      cursor: "#f8f8f0",
    });
  });

  it("matches Rust preset colors", () => {
    expect(presetTheme("paiku-soft")).toMatchObject({
      foreground: "#4c4f69",
      background: "#eff1f5",
      cursor: "#dc8a78",
      fontSize: 15,
    });
    expect(presetTheme("default")).toMatchObject({
      foreground: "#4c4f69",
      background: "#eff1f5",
    });
    expect(presetTheme("solarized-dark")).toMatchObject({
      foreground: "#839496",
      background: "#002b36",
      cursor: "#93a1a1",
    });
    expect(presetTheme("monokai")).toMatchObject({
      foreground: "#f8f8f2",
      background: "#272822",
      cursor: "#f8f8f0",
    });
  });

  it("switches terminal to custom on manual edits", () => {
    const onTerminalChange = vi.fn();
    render(
      <ThemePreferences
        workbenchThemeId="paiku-soft"
        editorThemeId="paiku-soft"
        terminalTheme={DEFAULT_THEME}
        onWorkbenchChange={vi.fn()}
        onEditorChange={vi.fn()}
        onTerminalChange={onTerminalChange}
      />,
    );
    fireEvent.change(screen.getByLabelText("Background"), { target: { value: "#112233" } });
    expect(onTerminalChange).toHaveBeenLastCalledWith({
      ...DEFAULT_THEME,
      preset: "custom",
      background: "#112233",
    });
  });
});
