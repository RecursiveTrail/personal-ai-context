import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TerminalThemePanel } from "./TerminalThemePanel";
import { DEFAULT_THEME, presetTheme } from "../lib/terminalTheme";

afterEach(cleanup);

describe("TerminalThemePanel", () => {
  it("applies preset fields and id when the preset changes", () => {
    const onChange = vi.fn();
    render(<TerminalThemePanel theme={DEFAULT_THEME} onChange={onChange} />);
    fireEvent.change(screen.getByLabelText("Preset"), { target: { value: "monokai" } });
    expect(onChange).toHaveBeenCalledWith({
      preset: "monokai",
      fontFamily: DEFAULT_THEME.fontFamily,
      fontSize: 14,
      foreground: "#f8f8f2",
      background: "#272822",
      cursor: "#f8f8f0",
    });
  });

  it("matches Rust preset colors", () => {
    expect(presetTheme("default")).toMatchObject({
      foreground: "#cdd6f4",
      background: "#1e1e2e",
      cursor: "#f5e0dc",
      fontSize: 15,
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

  it("switches to custom on manual edits", () => {
    const onChange = vi.fn();
    render(<TerminalThemePanel theme={DEFAULT_THEME} onChange={onChange} />);
    fireEvent.change(screen.getByLabelText("Background"), { target: { value: "#112233" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...DEFAULT_THEME, preset: "custom", background: "#112233" });
    fireEvent.change(screen.getByLabelText("Font family"), { target: { value: "Fira Code" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...DEFAULT_THEME, preset: "custom", fontFamily: "Fira Code" });
    fireEvent.change(screen.getByLabelText("Font size"), { target: { value: "18" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...DEFAULT_THEME, preset: "custom", fontSize: 18 });
  });

  it("ignores out-of-range font sizes and shows Custom preset", () => {
    const onChange = vi.fn();
    render(<TerminalThemePanel theme={{ ...DEFAULT_THEME, preset: "custom" }} onChange={onChange} />);
    expect((screen.getByLabelText("Preset") as HTMLSelectElement).value).toBe("custom");
    fireEvent.change(screen.getByLabelText("Font size"), { target: { value: "5" } });
    expect(onChange).not.toHaveBeenCalled();
  });
});
