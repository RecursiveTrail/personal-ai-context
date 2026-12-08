//! VS Code–style workbench / editor theme presets (parity with desktop `themePresets.ts`).

use objc2::rc::Retained;
use objc2_app_kit::NSColor;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy)]
pub struct Rgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

impl Rgb {
    pub fn from_hex(hex: &str) -> Option<Self> {
        let h = hex.trim().trim_start_matches('#');
        if h.len() != 6 {
            return None;
        }
        let r = u8::from_str_radix(&h[0..2], 16).ok()?;
        let g = u8::from_str_radix(&h[2..4], 16).ok()?;
        let b = u8::from_str_radix(&h[4..6], 16).ok()?;
        Some(Self {
            r: r as f64 / 255.0,
            g: g as f64 / 255.0,
            b: b as f64 / 255.0,
        })
    }

    pub fn ns_color(self) -> Retained<NSColor> {
        NSColor::colorWithCalibratedRed_green_blue_alpha(self.r, self.g, self.b, 1.0)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WorkbenchTokens {
    pub canvas: Rgb,
    pub surface: Rgb,
    pub ink: Rgb,
    pub ink_muted: Rgb,
    pub primary: Rgb,
}

impl WorkbenchTokens {
    /// Subtle line for splitters / chrome edges.
    pub fn outline_or_line(self) -> Rgb {
        Rgb {
            r: (self.ink.r * 0.35 + self.surface.r * 0.65).clamp(0.0, 1.0),
            g: (self.ink.g * 0.35 + self.surface.g * 0.65).clamp(0.0, 1.0),
            b: (self.ink.b * 0.35 + self.surface.b * 0.65).clamp(0.0, 1.0),
        }
    }
}

pub fn is_dark_preset(id: &str) -> bool {
    matches!(id, "dark-plus" | "solarized-dark" | "monokai")
}

/// Resolve terminal pane colors: `paiku-soft` / `default` uses dark charcoal `TERM`
/// so chrome stays warm cream while Ghostty / TermView panes stay dark.
pub fn effective_terminal_colors(
    terminal: &paiku_host::terminal_prefs::TerminalTheme,
) -> (String, String, String, bool) {
    if matches!(terminal.preset.as_str(), "default" | "paiku-soft") {
        (
            super::tokens::TERM_HEX.to_string(),
            super::tokens::TERM_FG_HEX.to_string(),
            super::tokens::TERM_CURSOR_HEX.to_string(),
            true,
        )
    } else {
        (
            terminal.background.clone(),
            terminal.foreground.clone(),
            terminal.cursor.clone(),
            is_dark_preset(&terminal.preset),
        )
    }
}

#[derive(Debug, Clone, Copy)]
pub struct EditorTokens {
    pub background: Rgb,
    pub foreground: Rgb,
    pub border: Rgb,
    pub muted: Rgb,
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePreset {
    pub id: &'static str,
    pub workbench: WorkbenchTokens,
    pub editor: EditorTokens,
}

fn rgb(hex: &str) -> Rgb {
    Rgb::from_hex(hex).unwrap_or(Rgb {
        r: 0.2,
        g: 0.2,
        b: 0.2,
    })
}

fn wb(
    canvas: &str,
    surface: &str,
    ink: &str,
    ink_muted: &str,
    primary: &str,
) -> WorkbenchTokens {
    WorkbenchTokens {
        canvas: rgb(canvas),
        surface: rgb(surface),
        ink: rgb(ink),
        ink_muted: rgb(ink_muted),
        primary: rgb(primary),
    }
}

fn ed(background: &str, foreground: &str, border: &str, muted: &str) -> EditorTokens {
    EditorTokens {
        background: rgb(background),
        foreground: rgb(foreground),
        border: rgb(border),
        muted: rgb(muted),
    }
}

fn build_presets() -> Vec<ThemePreset> {
    vec![
        ThemePreset {
            id: "paiku-soft",
            workbench: wb("#F5F0E6", "#F5F0E6", "#262421", "#5C574F", "#0F6E6E"),
            editor: ed("#FAF7F0", "#262421", "#DDD5C7", "#7A7368"),
        },
        ThemePreset {
            id: "light-plus",
            workbench: wb("#f3f3f3", "#ffffff", "#333333", "#6c6c6c", "#005fb8"),
            editor: ed("#ffffff", "#000000", "#e5e5e5", "#6c6c6c"),
        },
        ThemePreset {
            id: "quiet-light",
            workbench: wb("#f5f2e9", "#f5f2e9", "#333333", "#6a6a6a", "#4b69c6"),
            editor: ed("#f5f2e9", "#333333", "#ddd6c4", "#6a6a6a"),
        },
        ThemePreset {
            id: "dark-plus",
            workbench: wb("#1e1e1e", "#252526", "#cccccc", "#9d9d9d", "#0e639c"),
            editor: ed("#1e1e1e", "#d4d4d4", "#3c3c3c", "#858585"),
        },
        ThemePreset {
            id: "solarized-dark",
            workbench: wb("#002b36", "#073642", "#839496", "#657b83", "#268bd2"),
            editor: ed("#002b36", "#839496", "#094352", "#657b83"),
        },
        ThemePreset {
            id: "monokai",
            workbench: wb("#272822", "#1e1f1c", "#f8f8f2", "#a6a69a", "#a6e22e"),
            editor: ed("#272822", "#f8f8f2", "#49483e", "#75715e"),
        },
    ]
}

fn presets() -> &'static [ThemePreset] {
    static PRESETS: OnceLock<Vec<ThemePreset>> = OnceLock::new();
    PRESETS.get_or_init(build_presets).as_slice()
}

pub fn get_preset(id: &str) -> &'static ThemePreset {
    let normalized = if id == "default" { "paiku-soft" } else { id };
    presets()
        .iter()
        .find(|p| p.id == normalized)
        .unwrap_or(&presets()[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_cover_desktop_ids() {
        for id in [
            "paiku-soft",
            "light-plus",
            "quiet-light",
            "dark-plus",
            "solarized-dark",
            "monokai",
        ] {
            assert_eq!(get_preset(id).id, id);
        }
    }

    #[test]
    fn hex_parse() {
        let c = Rgb::from_hex("#ff8800").unwrap();
        assert!((c.r - 1.0).abs() < 0.01);
        assert!((c.g - 0x88 as f64 / 255.0).abs() < 0.01);
    }
}
