//! Native MCP Connect — setup prompt + Cursor JSON.

use crate::state::AppState;
use crate::ui::actions::wire_button;
use crate::ui::theme::{get_preset, ThemePreset};
use crate::ui::tokens;
use crate::ui::widgets::{
    apply_editor_colors, apply_label_ink, configure_scroll_no_hscroll, configure_wrapping_text_view,
    label, paint_card, paint_pill_styled, paint_rgb, pill_button, tint_chrome_button,
};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSButton, NSFont, NSScrollView, NSTextField, NSTextView, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use paiku_host::clipboard;
use paiku_host::mcp_connect::{self, McpConnectInfo};
use std::path::PathBuf;
use std::sync::Arc;

pub struct ConnectController {
    pub root: Retained<NSView>,
    heading: Retained<NSTextField>,
    blurb: Retained<NSTextField>,
    status: Retained<NSTextField>,
    prompt_label: Retained<NSTextField>,
    json_label: Retained<NSTextField>,
    prompt: Retained<NSTextView>,
    json: Retained<NSTextView>,
    prompt_scroll: Retained<NSScrollView>,
    json_scroll: Retained<NSScrollView>,
    btn_copy_prompt: Retained<NSButton>,
    btn_copy_json: Retained<NSButton>,
    state: Arc<AppState>,
}

impl ConnectController {
    pub fn new(mtm: MainThreadMarker, state: Arc<AppState>, frame: NSRect) -> Self {
        let root = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: frame];
            v
        };
        let heading = label(
            mtm,
            "MCP",
            NSRect::new(NSPoint::new(tokens::SPACE_4, 0.0), NSSize::new(200.0, 26.0)),
        );
        unsafe {
            heading.setFont(Some(&NSFont::boldSystemFontOfSize(18.0)));
        }
        let blurb = label(
            mtm,
            "Optional add-on. Agents can already read and write shelves and skills as files in your pack. MCP adds search and structured tools; Capture still syncs over localhost when Paiku is running.",
            NSRect::new(NSPoint::new(tokens::SPACE_4, 0.0), NSSize::new(720.0, 36.0)),
        );
        let status = label(
            mtm,
            "",
            NSRect::new(NSPoint::new(tokens::SPACE_4, 0.0), NSSize::new(400.0, 18.0)),
        );
        let prompt_label = label(
            mtm,
            "AGENT SETUP PROMPT",
            NSRect::new(NSPoint::new(tokens::SPACE_4, 0.0), NSSize::new(300.0, 16.0)),
        );
        let json_label = label(
            mtm,
            "CURSOR MCP CONFIG (mcpServers)",
            NSRect::new(NSPoint::new(tokens::SPACE_4, 0.0), NSSize::new(300.0, 16.0)),
        );
        unsafe {
            prompt_label.setFont(Some(&NSFont::boldSystemFontOfSize(tokens::FONT_SMALL)));
            json_label.setFont(Some(&NSFont::boldSystemFontOfSize(tokens::FONT_SMALL)));
        }
        let btn_copy_prompt = pill_button(
            mtm,
            "Copy setup prompt",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(160.0, tokens::CHROME_BTN_H)),
        );
        let btn_copy_json = pill_button(
            mtm,
            "Copy Cursor JSON",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(152.0, tokens::CHROME_BTN_H)),
        );

        let prompt_scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> = msg_send![
                s,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 100.0))
            ];
            configure_scroll_no_hscroll(&s);
            s
        };
        let prompt = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![t, initWithFrame: prompt_scroll.bounds()];
            t.setEditable(false);
            t.setSelectable(true);
            t.setFont(Some(&objc2_app_kit::NSFont::systemFontOfSize(tokens::FONT_UI + 1.0)));
            t
        };
        let json_scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> = msg_send![
                s,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 100.0))
            ];
            configure_scroll_no_hscroll(&s);
            s
        };
        let json = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![t, initWithFrame: json_scroll.bounds()];
            t.setEditable(false);
            t.setSelectable(true);
            let mono = NSFont::userFixedPitchFontOfSize(12.5)
                .unwrap_or_else(|| NSFont::systemFontOfSize(12.5));
            t.setFont(Some(&mono));
            t
        };
        unsafe {
            prompt_scroll.setDocumentView(Some(&prompt));
            json_scroll.setDocumentView(Some(&json));
            root.addSubview(&heading);
            root.addSubview(&blurb);
            root.addSubview(&status);
            root.addSubview(&btn_copy_prompt);
            root.addSubview(&btn_copy_json);
            root.addSubview(&prompt_label);
            root.addSubview(&json_label);
            root.addSubview(&prompt_scroll);
            root.addSubview(&json_scroll);
        }

        let mut me = Self {
            root,
            heading,
            blurb,
            status,
            prompt_label,
            json_label,
            prompt,
            json,
            prompt_scroll,
            json_scroll,
            btn_copy_prompt,
            btn_copy_json,
            state,
        };
        me.relayout();
        me.reload();
        let soft = get_preset("paiku-soft");
        me.apply_theme(soft, soft);
        me
    }

    pub fn wire_actions(&self, target: &AnyObject) {
        wire_button(&self.btn_copy_prompt, target, sel!(connectCopyPrompt:));
        wire_button(&self.btn_copy_json, target, sel!(connectCopyJson:));
    }

    pub fn view(&self) -> &NSView {
        &self.root
    }

    pub fn set_frame(&mut self, frame: NSRect) {
        unsafe {
            self.root.setFrame(frame);
        }
        self.relayout();
    }

    pub fn apply_theme(&mut self, workbench: &ThemePreset, editor: &ThemePreset) {
        paint_rgb(&self.root, workbench.workbench.canvas);
        apply_label_ink(&self.heading, workbench.workbench.ink);
        apply_label_ink(&self.blurb, workbench.workbench.ink_muted);
        apply_label_ink(&self.status, workbench.workbench.primary);
        apply_label_ink(&self.prompt_label, workbench.workbench.ink_muted);
        apply_label_ink(&self.json_label, workbench.workbench.ink_muted);
        unsafe {
            self.heading
                .setFont(Some(&NSFont::boldSystemFontOfSize(tokens::font_ui() + 5.0)));
            self.blurb
                .setFont(Some(&NSFont::systemFontOfSize(tokens::font_ui())));
            self.prompt_label
                .setFont(Some(&NSFont::boldSystemFontOfSize(tokens::font_small())));
            self.json_label
                .setFont(Some(&NSFont::boldSystemFontOfSize(tokens::font_small())));
            self.prompt
                .setFont(Some(&NSFont::systemFontOfSize(tokens::font_ui())));
            let mono = NSFont::userFixedPitchFontOfSize(tokens::font_tree())
                .unwrap_or_else(|| NSFont::systemFontOfSize(tokens::font_tree()));
            self.json.setFont(Some(&mono));
            self.btn_copy_prompt
                .setFont(Some(&NSFont::boldSystemFontOfSize(tokens::font_ui())));
            self.btn_copy_json
                .setFont(Some(&NSFont::systemFontOfSize(tokens::font_ui())));
        }
        self.relayout();
        tint_chrome_button(&self.btn_copy_prompt, workbench.workbench.surface);
        paint_pill_styled(
            self.btn_copy_prompt.as_ref(),
            workbench.workbench.ink,
            None,
            tokens::CHROME_BTN_H,
        );
        let secondary_fill = crate::ui::theme::Rgb {
            r: (workbench.workbench.surface.r * 0.91 + workbench.workbench.ink.r * 0.09)
                .clamp(0.0, 1.0),
            g: (workbench.workbench.surface.g * 0.91 + workbench.workbench.ink.g * 0.09)
                .clamp(0.0, 1.0),
            b: (workbench.workbench.surface.b * 0.91 + workbench.workbench.ink.b * 0.09)
                .clamp(0.0, 1.0),
        };
        tint_chrome_button(&self.btn_copy_json, workbench.workbench.ink);
        paint_pill_styled(
            self.btn_copy_json.as_ref(),
            secondary_fill,
            Some(workbench.workbench.outline_or_line()),
            tokens::CHROME_BTN_H,
        );
        paint_card(
            self.prompt_scroll.as_ref(),
            editor.editor.background,
            editor.editor.border,
            8.0,
        );
        paint_card(
            self.json_scroll.as_ref(),
            editor.editor.background,
            editor.editor.border,
            8.0,
        );
        apply_editor_colors(
            &self.prompt,
            editor.editor.background,
            editor.editor.foreground,
        );
        apply_editor_colors(
            &self.json,
            editor.editor.background,
            editor.editor.foreground,
        );
    }

    pub fn relayout(&mut self) {
        let bounds = unsafe { self.root.bounds() };
        let w = bounds.size.width;
        let h = bounds.size.height;
        let pad = tokens::SPACE_5;
        let content_w = (w - pad * 2.0).max(200.0);
        let body_top = h - 140.0;
        let avail_h = (body_top - pad).max(160.0);
        let card_gap = 28.0;
        let card_h = ((avail_h - card_gap - 38.0) * 0.5).max(70.0);
        let prompt_y = pad + card_h + card_gap;
        unsafe {
            self.heading
                .setFrame(NSRect::new(NSPoint::new(pad, h - 42.0), NSSize::new(200.0, 26.0)));
            self.blurb.setFrame(NSRect::new(
                NSPoint::new(pad, h - 88.0),
                NSSize::new(content_w, 40.0),
            ));
            self.btn_copy_prompt.setFrame(NSRect::new(
                NSPoint::new(pad, h - 124.0),
                NSSize::new(160.0, tokens::CHROME_BTN_H),
            ));
            self.btn_copy_json.setFrame(NSRect::new(
                NSPoint::new(pad + 170.0, h - 124.0),
                NSSize::new(152.0, tokens::CHROME_BTN_H),
            ));
            self.status.setFrame(NSRect::new(
                NSPoint::new(pad + 336.0, h - 119.0),
                NSSize::new((content_w - 336.0).max(120.0), 18.0),
            ));
            let label_h = (tokens::font_small() + 6.0).max(16.0);
            self.prompt_label.setFrame(NSRect::new(
                NSPoint::new(pad, prompt_y + card_h + 4.0),
                NSSize::new(content_w, label_h),
            ));
            self.prompt_scroll.setFrame(NSRect::new(
                NSPoint::new(pad, prompt_y),
                NSSize::new(content_w, card_h),
            ));
            self.json_label.setFrame(NSRect::new(
                NSPoint::new(pad, pad + card_h + 4.0),
                NSSize::new(content_w, label_h),
            ));
            self.json_scroll.setFrame(NSRect::new(
                NSPoint::new(pad, pad),
                NSSize::new(content_w, card_h),
            ));
            configure_wrapping_text_view(&self.prompt, content_w, tokens::SPACE_3);
            configure_wrapping_text_view(&self.json, content_w, tokens::SPACE_3);
        }
    }

    fn resolve_info(&self) -> McpConnectInfo {
        let pack = self.state.host.status().pack_path;
        let exe = std::env::current_exe().ok();
        let dir = exe
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        mcp_connect::resolve_mcp_connect_info(&dir, &pack).unwrap_or(McpConnectInfo {
            mcp_binary: dir
                .join(mcp_connect::mcp_binary_name())
                .display()
                .to_string(),
            pack_path: pack,
        })
    }

    pub fn reload(&mut self) {
        let info = self.resolve_info();
        if info.pack_path.trim().is_empty() {
            self.prompt.setString(&NSString::from_str(
                "Choose a pack folder first (File → Change Pack Folder…) to generate your agent setup prompt.\n\nMCP is optional. Once a pack folder is chosen, agents can read and write shelves and skills directly in that folder.",
            ));
            self.json.setString(&NSString::from_str(
                "// Choose a pack folder first (File → Change Pack Folder…)",
            ));
            return;
        }
        self.prompt
            .setString(&NSString::from_str(&mcp_setup_prompt(&info)));
        self.json
            .setString(&NSString::from_str(&cursor_mcp_json(&info)));
    }

    pub fn status_text(&self) -> String {
        self.status.stringValue().to_string()
    }

    pub fn prompt_text(&self) -> String {
        self.prompt.string().to_string()
    }

    pub fn blurb_text(&self) -> String {
        self.blurb.stringValue().to_string()
    }

    pub fn copy_prompt_title(&self) -> String {
        self.btn_copy_prompt.title().to_string()
    }

    pub fn copy_json_title(&self) -> String {
        self.btn_copy_json.title().to_string()
    }

    pub fn copy_prompt(&self) {
        let info = self.resolve_info();
        if info.pack_path.trim().is_empty() {
            self.status.setStringValue(&NSString::from_str(
                "Choose a pack folder first (File → Change Pack Folder…)",
            ));
            return;
        }
        match clipboard::write_text(mcp_setup_prompt(&info)) {
            Ok(()) => {
                self.status
                    .setStringValue(&NSString::from_str("✓ Copied setup prompt"));
            }
            Err(err) => {
                self.status
                    .setStringValue(&NSString::from_str(&format!("Copy failed: {err}")));
            }
        }
    }

    pub fn copy_json(&self) {
        let info = self.resolve_info();
        if info.pack_path.trim().is_empty() {
            self.status.setStringValue(&NSString::from_str(
                "Choose a pack folder first (File → Change Pack Folder…)",
            ));
            return;
        }
        match clipboard::write_text(cursor_mcp_json(&info)) {
            Ok(()) => {
                self.status
                    .setStringValue(&NSString::from_str("✓ Copied Cursor JSON"));
            }
            Err(err) => {
                self.status
                    .setStringValue(&NSString::from_str(&format!("Copy failed: {err}")));
            }
        }
    }
}

fn mcp_setup_prompt(info: &McpConnectInfo) -> String {
    [
        "MCP is optional. You can already read and write Paiku shelves and skills as Markdown files in the pack folder without MCP.",
        "",
        "If you want the optional Personal OS MCP add-on (keyword search / structured note tools), configure a local MCP server named \"personal-os\" that runs:",
        &format!("  command: {}", info.mcp_binary),
        &format!("  args: [\"--pack\", \"{}\"]", info.pack_path),
        "",
        "Use whatever MCP config your tool expects (Claude Code, Cursor CLI, Antigravity, etc.). Prefer the tool’s normal MCP setup flow over asking me to edit JSON by hand. Confirm when the server is registered.",
    ]
    .join("\n")
}

fn cursor_mcp_json(info: &McpConnectInfo) -> String {
    format!(
        "{{\n  \"mcpServers\": {{\n    \"personal-os\": {{\n      \"command\": \"{}\",\n      \"args\": [\n        \"--pack\",\n        \"{}\"\n      ]\n    }}\n  }}\n}}\n",
        info.mcp_binary.replace('\\', "\\\\").replace('"', "\\\""),
        info.pack_path.replace('\\', "\\\\").replace('"', "\\\"")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_copy_states_mcp_is_optional_addon() {
        let info = McpConnectInfo {
            mcp_binary: "/Applications/Paiku.app/Contents/MacOS/personal-os-mcp".into(),
            pack_path: "/Users/test/Paiku".into(),
        };
        let prompt = mcp_setup_prompt(&info);
        assert!(prompt.contains("MCP is optional"));
        assert!(prompt.contains("read and write Paiku shelves and skills"));
        assert!(prompt.contains("optional Personal OS MCP add-on"));

        let json = cursor_mcp_json(&info);
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            parsed["mcpServers"]["personal-os"]["command"],
            info.mcp_binary
        );
        assert_eq!(
            parsed["mcpServers"]["personal-os"]["args"],
            serde_json::json!(["--pack", "/Users/test/Paiku"])
        );
    }
}
