//! Native MCP Connect — setup prompt + Cursor JSON.

use crate::state::AppState;
use crate::ui::actions::wire_button;
use crate::ui::widgets::{label, paint_cream, rounded_button};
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
            paint_cream(&v);
            v
        };
        let heading = label(
            mtm,
            "MCP",
            NSRect::new(NSPoint::new(16.0, 0.0), NSSize::new(200.0, 24.0)),
        );
        let btn_copy_prompt = rounded_button(
            mtm,
            "Copy setup prompt",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(150.0, 28.0)),
        );
        let btn_copy_json = rounded_button(
            mtm,
            "Copy Cursor JSON",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(140.0, 28.0)),
        );

        let prompt_scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> =
                msg_send![s, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 100.0))];
            s.setHasVerticalScroller(true);
            s
        };
        let prompt = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![t, initWithFrame: prompt_scroll.bounds()];
            t.setEditable(false);
            t
        };
        let json_scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> =
                msg_send![s, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 100.0))];
            s.setHasVerticalScroller(true);
            s
        };
        let json = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![t, initWithFrame: json_scroll.bounds()];
            t.setEditable(false);
            t
        };
        unsafe {
            prompt_scroll.setDocumentView(Some(&prompt));
            json_scroll.setDocumentView(Some(&json));
            root.addSubview(&heading);
            root.addSubview(&btn_copy_prompt);
            root.addSubview(&btn_copy_json);
            root.addSubview(&prompt_scroll);
            root.addSubview(&json_scroll);
        }

        let mut me = Self {
            root,
            heading,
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

    pub fn relayout(&mut self) {
        let bounds = unsafe { self.root.bounds() };
        let w = bounds.size.width;
        let h = bounds.size.height;
        let mid = h / 2.0;
        unsafe {
            self.heading
                .setFrame(NSRect::new(NSPoint::new(16.0, h - 36.0), NSSize::new(200.0, 24.0)));
            self.btn_copy_prompt
                .setFrame(NSRect::new(NSPoint::new(16.0, h - 70.0), NSSize::new(150.0, 28.0)));
            self.btn_copy_json
                .setFrame(NSRect::new(NSPoint::new(176.0, h - 70.0), NSSize::new(140.0, 28.0)));
            self.prompt_scroll.setFrame(NSRect::new(
                NSPoint::new(16.0, mid),
                NSSize::new((w - 32.0).max(200.0), (mid - 90.0).max(60.0)),
            ));
            self.json_scroll.setFrame(NSRect::new(
                NSPoint::new(16.0, 16.0),
                NSSize::new((w - 32.0).max(200.0), (mid - 40.0).max(60.0)),
            ));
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
        let _ = clipboard::write_text(mcp_setup_prompt(&info));
    }

    pub fn copy_json(&self) {
        let info = self.resolve_info();
        let _ = clipboard::write_text(cursor_mcp_json(&info));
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
