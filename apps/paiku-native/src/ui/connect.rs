//! Native MCP Connect — setup prompt + Cursor JSON.

use crate::state::AppState;
use crate::ui::actions::wire_button;
use crate::ui::theme::{get_preset, ThemePreset};
use crate::ui::tokens;
use crate::ui::widgets::{
    apply_editor_colors, apply_label_ink, configure_scroll_no_hscroll, configure_wrapping_text_view,
    label, paint_rgb, primary_button,
};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSButton, NSScrollView, NSTextField, NSTextView, NSView};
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
            NSRect::new(NSPoint::new(tokens::SPACE_4, 0.0), NSSize::new(200.0, 24.0)),
        );
        let blurb = label(
            mtm,
            "Connect Claude Code, Cursor CLI, or Antigravity to your local Personal OS pack.",
            NSRect::new(NSPoint::new(tokens::SPACE_4, 0.0), NSSize::new(600.0, 20.0)),
        );
        let status = label(
            mtm,
            "",
            NSRect::new(NSPoint::new(tokens::SPACE_4, 0.0), NSSize::new(400.0, 18.0)),
        );
        let btn_copy_prompt = primary_button(
            mtm,
            "Copy setup prompt",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(160.0, tokens::CHROME_BTN_H)),
        );
        let btn_copy_json = primary_button(
            mtm,
            "Copy Cursor JSON",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(150.0, tokens::CHROME_BTN_H)),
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
            t.setFont(Some(&objc2_app_kit::NSFont::systemFontOfSize(tokens::FONT_UI)));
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
            root.addSubview(&prompt_scroll);
            root.addSubview(&json_scroll);
        }

        let mut me = Self {
            root,
            heading,
            blurb,
            status,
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
        apply_label_ink(&self.status, workbench.workbench.ink_muted);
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
        let pad = tokens::SPACE_4;
        let mid = h / 2.0;
        let content_w = (w - pad * 2.0).max(200.0);
        unsafe {
            self.heading
                .setFrame(NSRect::new(NSPoint::new(pad, h - 36.0), NSSize::new(200.0, 24.0)));
            self.blurb.setFrame(NSRect::new(
                NSPoint::new(pad, h - 58.0),
                NSSize::new(content_w, 18.0),
            ));
            self.btn_copy_prompt.setFrame(NSRect::new(
                NSPoint::new(pad, h - 96.0),
                NSSize::new(160.0, tokens::CHROME_BTN_H),
            ));
            self.btn_copy_json.setFrame(NSRect::new(
                NSPoint::new(pad + 172.0, h - 96.0),
                NSSize::new(150.0, tokens::CHROME_BTN_H),
            ));
            self.status.setFrame(NSRect::new(
                NSPoint::new(pad + 340.0, h - 92.0),
                NSSize::new((content_w - 340.0).max(120.0), 18.0),
            ));
            let prompt_h = (mid - 110.0).max(60.0);
            self.prompt_scroll.setFrame(NSRect::new(
                NSPoint::new(pad, mid),
                NSSize::new(content_w, prompt_h),
            ));
            self.json_scroll.setFrame(NSRect::new(
                NSPoint::new(pad, pad),
                NSSize::new(content_w, (mid - pad - 8.0).max(60.0)),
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
        self.prompt
            .setString(&NSString::from_str(&mcp_setup_prompt(&info)));
        self.json
            .setString(&NSString::from_str(&cursor_mcp_json(&info)));
    }

    pub fn copy_prompt(&self) {
        let info = self.resolve_info();
        match clipboard::write_text(mcp_setup_prompt(&info)) {
            Ok(()) => {
                self.status
                    .setStringValue(&NSString::from_str("Copied setup prompt"));
                self.btn_copy_prompt
                    .setTitle(&NSString::from_str("Copied!"));
                self.btn_copy_json
                    .setTitle(&NSString::from_str("Copy Cursor JSON"));
            }
            Err(err) => {
                self.status
                    .setStringValue(&NSString::from_str(&format!("Copy failed: {err}")));
                self.btn_copy_prompt
                    .setTitle(&NSString::from_str("Copy setup prompt"));
            }
        }
    }

    pub fn copy_json(&self) {
        let info = self.resolve_info();
        match clipboard::write_text(cursor_mcp_json(&info)) {
            Ok(()) => {
                self.status
                    .setStringValue(&NSString::from_str("Copied Cursor JSON"));
                self.btn_copy_json.setTitle(&NSString::from_str("Copied!"));
                self.btn_copy_prompt
                    .setTitle(&NSString::from_str("Copy setup prompt"));
            }
            Err(err) => {
                self.status
                    .setStringValue(&NSString::from_str(&format!("Copy failed: {err}")));
                self.btn_copy_json
                    .setTitle(&NSString::from_str("Copy Cursor JSON"));
            }
        }
    }
}

fn mcp_setup_prompt(info: &McpConnectInfo) -> String {
    [
        "Configure Personal OS as a local MCP server for this machine.",
        "",
        "Add an MCP server named \"personal-os\" that runs:",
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
