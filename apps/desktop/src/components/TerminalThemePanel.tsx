import { useEffect, useState } from "react";
import type { TerminalTheme } from "../lib/tauriApi";
import { MAX_FONT_SIZE, MIN_FONT_SIZE, TERMINAL_PRESETS, presetTheme } from "../lib/terminalTheme";

type Props = {
  theme: TerminalTheme;
  onChange: (theme: TerminalTheme) => void;
};

export function TerminalThemePanel({ theme, onChange }: Props) {
  const [sizeDraft, setSizeDraft] = useState(String(theme.fontSize));
  useEffect(() => setSizeDraft(String(theme.fontSize)), [theme.fontSize]);

  const edit = (patch: Partial<TerminalTheme>) => onChange({ ...theme, ...patch, preset: "custom" });

  const onPreset = (id: string) => {
    const preset = presetTheme(id);
    if (preset) onChange(preset);
  };

  const onSize = (value: string) => {
    setSizeDraft(value);
    const n = Number(value);
    if (Number.isInteger(n) && n >= MIN_FONT_SIZE && n <= MAX_FONT_SIZE) edit({ fontSize: n });
  };

  return (
    <div className="terminalThemePanel" role="region" aria-label="Theme">
      <label className="themeField">
        <span>Preset</span>
        <select value={theme.preset} onChange={(e) => onPreset(e.target.value)}>
          {TERMINAL_PRESETS.map((p) => (
            <option key={p.id} value={p.id}>
              {p.label}
            </option>
          ))}
          <option value="custom">Custom</option>
        </select>
      </label>
      <label className="themeField">
        <span>Font family</span>
        <input type="text" value={theme.fontFamily} onChange={(e) => edit({ fontFamily: e.target.value })} />
      </label>
      <label className="themeField">
        <span>Font size</span>
        <input
          type="number"
          min={MIN_FONT_SIZE}
          max={MAX_FONT_SIZE}
          value={sizeDraft}
          onChange={(e) => onSize(e.target.value)}
          onBlur={() => setSizeDraft(String(theme.fontSize))}
        />
      </label>
      <label className="themeField">
        <span>Foreground</span>
        <input type="color" value={theme.foreground} onChange={(e) => edit({ foreground: e.target.value })} />
      </label>
      <label className="themeField">
        <span>Background</span>
        <input type="color" value={theme.background} onChange={(e) => edit({ background: e.target.value })} />
      </label>
      <label className="themeField">
        <span>Cursor</span>
        <input type="color" value={theme.cursor} onChange={(e) => edit({ cursor: e.target.value })} />
      </label>
    </div>
  );
}
