import { useEffect, useState } from "react";
import type { TerminalTheme } from "../lib/tauriApi";
import { MAX_FONT_SIZE, MIN_FONT_SIZE } from "../lib/terminalTheme";
import { THEME_PRESETS, getThemePreset } from "../lib/themePresets";

type Props = {
  workbenchThemeId: string;
  editorThemeId: string;
  terminalTheme: TerminalTheme;
  onWorkbenchChange: (id: string) => void;
  onEditorChange: (id: string) => void;
  onTerminalChange: (theme: TerminalTheme) => void;
};

export function ThemePreferences({
  workbenchThemeId,
  editorThemeId,
  terminalTheme,
  onWorkbenchChange,
  onEditorChange,
  onTerminalChange,
}: Props) {
  const [sizeDraft, setSizeDraft] = useState(String(terminalTheme.fontSize));
  useEffect(() => setSizeDraft(String(terminalTheme.fontSize)), [terminalTheme.fontSize]);

  const editTerminal = (patch: Partial<TerminalTheme>) =>
    onTerminalChange({ ...terminalTheme, ...patch, preset: "custom" });

  const onTerminalPreset = (id: string) => {
    if (id === "custom") {
      onTerminalChange({ ...terminalTheme, preset: "custom" });
      return;
    }
    const preset = getThemePreset(id);
    if (preset) onTerminalChange({ ...preset.terminal });
  };

  const onSize = (value: string) => {
    setSizeDraft(value);
    const n = Number(value);
    if (Number.isInteger(n) && n >= MIN_FONT_SIZE && n <= MAX_FONT_SIZE) {
      editTerminal({ fontSize: n });
    }
  };

  const presetOptions = THEME_PRESETS.map((p) => (
    <option key={p.id} value={p.id}>
      {p.label}
    </option>
  ));

  return (
    <div className="themePreferences">
      <section className="themeLayer" aria-label="Workbench theme">
        <h3 className="themeLayerTitle">Workbench</h3>
        <p className="themeLayerHint">App shell, header, shelves, skills, MCP, file explorer</p>
        <label className="themeField">
          <span>Preset</span>
          <select
            value={getThemePreset(workbenchThemeId)?.id ?? "paiku-soft"}
            onChange={(e) => onWorkbenchChange(e.target.value)}
          >
            {presetOptions}
          </select>
        </label>
      </section>

      <section className="themeLayer" aria-label="Editor theme">
        <h3 className="themeLayerTitle">Editor</h3>
        <p className="themeLayerHint">File preview</p>
        <label className="themeField">
          <span>Preset</span>
          <select
            value={getThemePreset(editorThemeId)?.id ?? "paiku-soft"}
            onChange={(e) => onEditorChange(e.target.value)}
          >
            {presetOptions}
          </select>
        </label>
      </section>

      <section className="themeLayer" aria-label="Terminal theme">
        <h3 className="themeLayerTitle">Terminal</h3>
        <p className="themeLayerHint">Shell / xterm colors and font</p>
        <div className="terminalThemePanel" role="region" aria-label="Terminal colors">
          <label className="themeField">
            <span>Preset</span>
            <select
              value={
                terminalTheme.preset === "custom"
                  ? "custom"
                  : terminalTheme.preset === "default"
                    ? "paiku-soft"
                    : getThemePreset(terminalTheme.preset)?.id ?? "custom"
              }
              onChange={(e) => onTerminalPreset(e.target.value)}
            >
              {presetOptions}
              <option value="custom">Custom</option>
            </select>
          </label>
          <label className="themeField">
            <span>Font family</span>
            <input
              type="text"
              value={terminalTheme.fontFamily}
              onChange={(e) => editTerminal({ fontFamily: e.target.value })}
            />
          </label>
          <label className="themeField">
            <span>Font size</span>
            <input
              type="number"
              min={MIN_FONT_SIZE}
              max={MAX_FONT_SIZE}
              value={sizeDraft}
              onChange={(e) => onSize(e.target.value)}
              onBlur={() => setSizeDraft(String(terminalTheme.fontSize))}
            />
          </label>
          <label className="themeField">
            <span>Foreground</span>
            <input
              type="color"
              value={terminalTheme.foreground}
              onChange={(e) => editTerminal({ foreground: e.target.value })}
            />
          </label>
          <label className="themeField">
            <span>Background</span>
            <input
              type="color"
              value={terminalTheme.background}
              onChange={(e) => editTerminal({ background: e.target.value })}
            />
          </label>
          <label className="themeField">
            <span>Cursor</span>
            <input
              type="color"
              value={terminalTheme.cursor}
              onChange={(e) => editTerminal({ cursor: e.target.value })}
            />
          </label>
        </div>
      </section>
    </div>
  );
}
