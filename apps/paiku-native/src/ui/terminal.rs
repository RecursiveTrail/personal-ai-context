//! Terminal surface: toolbar, tabs, tree/preview, Ghostty panes.

use crate::pty_term::PtyHub;
use crate::state::{home_cwd, AppState, TabState};
use crate::ui::actions::wire_button;
use crate::ui::widgets::{paint_cream, paint_term, rounded_button};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSButton, NSScrollView, NSTextField, NSTextView, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use paiku_host::clipboard;
use paiku_host::session::resume_command;
use paiku_host::workspace_fs::{self, EntryKind};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

#[cfg(ghostty_kit)]
use crate::ghostty_pane::GhosttyPanes;

pub struct TerminalController {
    pub root: Retained<NSView>,
    panes: Retained<NSView>,
    tree_scroll: Retained<NSScrollView>,
    tree_view: Retained<NSTextView>,
    preview: Retained<NSTextView>,
    tab_bar: Retained<NSView>,
    status: Retained<NSTextField>,
    selected_path: Retained<NSTextField>,
    btn_open: Retained<NSButton>,
    btn_clear: Retained<NSButton>,
    btn_tree: Retained<NSButton>,
    btn_prefs: Retained<NSButton>,
    btn_add_ref: Retained<NSButton>,
    btn_add_tab: Retained<NSButton>,
    btn_close_tab: Retained<NSButton>,
    btn_focus_tab: Retained<NSButton>,
    btn_bind_agent: Retained<NSButton>,
    btn_tree_wider: Retained<NSButton>,
    btn_tree_narrow: Retained<NSButton>,
    btn_prev_wider: Retained<NSButton>,
    btn_prev_narrow: Retained<NSButton>,
    btn_copy_path: Retained<NSButton>,
    btn_copy_abs: Retained<NSButton>,
    btn_reveal: Retained<NSButton>,
    btn_preview_add: Retained<NSButton>,
    btn_preview_copy: Retained<NSButton>,
    btn_open_file: Retained<NSButton>,
    state: Arc<AppState>,
    pty: Arc<PtyHub>,
    #[cfg(ghostty_kit)]
    ghostty: Arc<GhosttyPanes>,
    tree_width: f64,
    preview_width: f64,
    tree_entries: Vec<(String, bool)>,
    expanded_dirs: HashSet<String>,
    selected_rel: Option<String>,
    mtm: MainThreadMarker,
    tab_target: Option<*const AnyObject>,
}

impl TerminalController {
    pub fn new(mtm: MainThreadMarker, state: Arc<AppState>, frame: NSRect) -> Self {
        let root = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: frame];
            paint_cream(&v);
            v
        };
        let tab_bar = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, 32.0))];
            paint_cream(&v);
            v
        };
        let tree_scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> = msg_send![s, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(220.0, 100.0))];
            s.setHasVerticalScroller(true);
            s.setBorderType(objc2_app_kit::NSBorderType::BezelBorder);
            s
        };
        let tree_view = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![t, initWithFrame: tree_scroll.bounds()];
            t.setEditable(false);
            t
        };
        unsafe { tree_scroll.setDocumentView(Some(&tree_view)); }
        let preview = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![t, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(280.0, 100.0))];
            t.setEditable(false);
            t.setString(&NSString::from_str("Select a file to preview."));
            t
        };
        let panes = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 100.0))];
            paint_term(&v);
            v
        };
        let status = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> = msg_send![f, initWithFrame: NSRect::new(NSPoint::new(8.0, 4.0), NSSize::new(400.0, 18.0))];
            f.setBezeled(false);
            f.setDrawsBackground(false);
            f.setEditable(false);
            f
        };
        let selected_path = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> = msg_send![f, initWithFrame: NSRect::new(NSPoint::new(8.0, 0.0), NSSize::new(200.0, 22.0))];
            f.setPlaceholderString(Some(&NSString::from_str("selected path / tab #")));
            f
        };

        let btn_open = rounded_button(mtm, "Open…", NSRect::new(NSPoint::new(8.0, 0.0), NSSize::new(72.0, 28.0)));
        let btn_clear = rounded_button(mtm, "Clear", NSRect::new(NSPoint::new(88.0, 0.0), NSSize::new(64.0, 28.0)));
        let btn_tree = rounded_button(mtm, "Tree", NSRect::new(NSPoint::new(160.0, 0.0), NSSize::new(56.0, 28.0)));
        let btn_prefs = rounded_button(mtm, "Prefs", NSRect::new(NSPoint::new(224.0, 0.0), NSSize::new(64.0, 28.0)));
        let btn_add_ref = rounded_button(mtm, "Add ref", NSRect::new(NSPoint::new(296.0, 0.0), NSSize::new(72.0, 28.0)));
        let btn_add_tab = rounded_button(mtm, "+", NSRect::new(NSPoint::new(376.0, 0.0), NSSize::new(32.0, 28.0)));
        let btn_close_tab = rounded_button(mtm, "Close tab", NSRect::new(NSPoint::new(416.0, 0.0), NSSize::new(84.0, 28.0)));
        let btn_focus_tab = rounded_button(mtm, "Focus #", NSRect::new(NSPoint::new(508.0, 0.0), NSSize::new(72.0, 28.0)));
        let btn_bind_agent = rounded_button(mtm, "Bind agent", NSRect::new(NSPoint::new(588.0, 0.0), NSSize::new(96.0, 28.0)));
        let btn_tree_narrow = rounded_button(mtm, "Tree−", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(56.0, 24.0)));
        let btn_tree_wider = rounded_button(mtm, "Tree+", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(56.0, 24.0)));
        let btn_prev_narrow = rounded_button(mtm, "Prev−", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(56.0, 24.0)));
        let btn_prev_wider = rounded_button(mtm, "Prev+", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(56.0, 24.0)));
        let btn_copy_path = rounded_button(mtm, "Copy Path", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(88.0, 24.0)));
        let btn_copy_abs = rounded_button(mtm, "Copy Abs", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(80.0, 24.0)));
        let btn_reveal = rounded_button(mtm, "Reveal", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(72.0, 24.0)));
        let btn_open_file = rounded_button(mtm, "Open file", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(84.0, 24.0)));
        let btn_preview_add = rounded_button(mtm, "Add to Terminal", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(120.0, 24.0)));
        let btn_preview_copy = rounded_button(mtm, "Copy ref", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(84.0, 24.0)));

        unsafe {
            root.addSubview(&btn_open);
            root.addSubview(&btn_clear);
            root.addSubview(&btn_tree);
            root.addSubview(&btn_prefs);
            root.addSubview(&btn_add_ref);
            root.addSubview(&btn_add_tab);
            root.addSubview(&btn_close_tab);
            root.addSubview(&btn_focus_tab);
            root.addSubview(&btn_bind_agent);
            root.addSubview(&btn_tree_narrow);
            root.addSubview(&btn_tree_wider);
            root.addSubview(&btn_prev_narrow);
            root.addSubview(&btn_prev_wider);
            root.addSubview(&selected_path);
            root.addSubview(&tab_bar);
            root.addSubview(&tree_scroll);
            root.addSubview(&btn_copy_path);
            root.addSubview(&btn_copy_abs);
            root.addSubview(&btn_reveal);
            root.addSubview(&btn_open_file);
            root.addSubview(preview.as_ref());
            root.addSubview(&btn_preview_add);
            root.addSubview(&btn_preview_copy);
            root.addSubview(&panes);
            root.addSubview(&status);
        }

        let mut me = Self {
            root, panes, tree_scroll, tree_view, preview, tab_bar, status, selected_path,
            btn_open, btn_clear, btn_tree, btn_prefs, btn_add_ref, btn_add_tab, btn_close_tab, btn_focus_tab, btn_bind_agent, btn_tree_wider, btn_tree_narrow, btn_prev_wider, btn_prev_narrow,
            btn_copy_path, btn_copy_abs, btn_reveal, btn_preview_add, btn_preview_copy, btn_open_file,
            state, pty: PtyHub::new(),
            #[cfg(ghostty_kit)]
            ghostty: Arc::new(GhosttyPanes::new()),
            tree_width: 220.0, preview_width: 280.0,
            tree_entries: Vec::new(),
            expanded_dirs: HashSet::new(),
            selected_rel: None, mtm, tab_target: None,
        };
        me.ensure_initial_tab();
        me.relayout();
        me
    }

    pub fn set_frame(&mut self, frame: NSRect) {
        unsafe {
            self.root.setFrame(frame);
        }
        self.relayout();
    }

    pub fn wire_actions(&mut self, target: &AnyObject) {
        self.tab_target = Some(target as *const AnyObject);
        wire_button(&self.btn_open, target, sel!(termOpen:));
        wire_button(&self.btn_clear, target, sel!(termClear:));
        wire_button(&self.btn_tree, target, sel!(termTree:));
        wire_button(&self.btn_prefs, target, sel!(showPreferences:));
        wire_button(&self.btn_add_ref, target, sel!(termAddRef:));
        wire_button(&self.btn_add_tab, target, sel!(termAddTab:));
        wire_button(&self.btn_close_tab, target, sel!(termCloseTab:));
        wire_button(&self.btn_focus_tab, target, sel!(termFocusTab:));
        wire_button(&self.btn_bind_agent, target, sel!(termBindAgent:));
        wire_button(&self.btn_tree_narrow, target, sel!(termTreeNarrow:));
        wire_button(&self.btn_tree_wider, target, sel!(termTreeWider:));
        wire_button(&self.btn_prev_narrow, target, sel!(termPrevNarrow:));
        wire_button(&self.btn_prev_wider, target, sel!(termPrevWider:));
        wire_button(&self.btn_copy_path, target, sel!(termCopyPath:));
        wire_button(&self.btn_copy_abs, target, sel!(termCopyAbs:));
        wire_button(&self.btn_reveal, target, sel!(termReveal:));
        wire_button(&self.btn_open_file, target, sel!(termOpenFile:));
        wire_button(&self.btn_preview_add, target, sel!(termPreviewAdd:));
        wire_button(&self.btn_preview_copy, target, sel!(termPreviewCopy:));
    }

    pub fn view(&self) -> &NSView { &self.root }

    pub fn relayout(&mut self) {
        let bounds = self.root.bounds();
        let w = bounds.size.width;
        let h = bounds.size.height;
        let toolbar_h = 36.0;
        let tab_h = 32.0;
        let status_h = 22.0;
        let explorer_tools = 28.0;
        let body_y = status_h;
        let body_h = (h - toolbar_h - tab_h - status_h).max(40.0);
        let tree_open = *self.state.tree_open.lock();
        let tw = if tree_open { self.tree_width } else { 0.0 };
        let pw = if tree_open { self.preview_width } else { 0.0 };
        let panes_x = tw + if tree_open { pw } else { 0.0 };
        let panes_w = (w - panes_x).max(120.0);

        // toolbar y
        let ty = h - toolbar_h + 4.0;
        unsafe {
            self.btn_open.setFrame(NSRect::new(NSPoint::new(8.0, ty), NSSize::new(72.0, 28.0)));
            self.btn_clear.setFrame(NSRect::new(NSPoint::new(88.0, ty), NSSize::new(64.0, 28.0)));
            self.btn_tree.setFrame(NSRect::new(NSPoint::new(160.0, ty), NSSize::new(56.0, 28.0)));
            self.btn_prefs.setFrame(NSRect::new(NSPoint::new(224.0, ty), NSSize::new(64.0, 28.0)));
            self.btn_add_ref.setFrame(NSRect::new(NSPoint::new(296.0, ty), NSSize::new(72.0, 28.0)));
            self.btn_add_tab.setFrame(NSRect::new(NSPoint::new(376.0, ty), NSSize::new(32.0, 28.0)));
            self.btn_close_tab.setFrame(NSRect::new(NSPoint::new(416.0, ty), NSSize::new(84.0, 28.0)));
            self.btn_focus_tab.setFrame(NSRect::new(NSPoint::new(508.0, ty), NSSize::new(72.0, 28.0)));
            self.btn_bind_agent.setFrame(NSRect::new(NSPoint::new(588.0, ty), NSSize::new(96.0, 28.0)));
            self.selected_path.setFrame(NSRect::new(NSPoint::new(590.0, ty + 2.0), NSSize::new((w - 600.0).max(80.0), 24.0)));

            self.tab_bar.setFrame(NSRect::new(NSPoint::new(0.0, h - toolbar_h - tab_h), NSSize::new(w, tab_h)));
            let tree_h = (body_h - explorer_tools).max(20.0);
            self.tree_scroll.setFrame(NSRect::new(NSPoint::new(0.0, body_y + explorer_tools), NSSize::new(tw, tree_h)));
            self.tree_scroll.setHidden(!tree_open);
            self.btn_copy_path.setFrame(NSRect::new(NSPoint::new(4.0, body_y), NSSize::new(88.0, 24.0)));
            self.btn_copy_abs.setFrame(NSRect::new(NSPoint::new(96.0, body_y), NSSize::new(80.0, 24.0)));
            self.btn_reveal.setFrame(NSRect::new(NSPoint::new(180.0, body_y), NSSize::new(72.0, 24.0)));
            self.btn_open_file.setFrame(NSRect::new(NSPoint::new(256.0, body_y), NSSize::new(84.0, 24.0)));
            self.btn_tree_narrow.setFrame(NSRect::new(NSPoint::new(348.0, body_y), NSSize::new(56.0, 24.0)));
            self.btn_tree_wider.setFrame(NSRect::new(NSPoint::new(408.0, body_y), NSSize::new(56.0, 24.0)));
            self.btn_prev_narrow.setFrame(NSRect::new(NSPoint::new(468.0, body_y), NSSize::new(56.0, 24.0)));
            self.btn_prev_wider.setFrame(NSRect::new(NSPoint::new(528.0, body_y), NSSize::new(56.0, 24.0)));
            for b in [&self.btn_copy_path, &self.btn_copy_abs, &self.btn_reveal, &self.btn_open_file, &self.btn_tree_narrow, &self.btn_tree_wider, &self.btn_prev_narrow, &self.btn_prev_wider] {
                b.setHidden(!tree_open);
            }
            self.preview.setFrame(NSRect::new(NSPoint::new(tw, body_y + explorer_tools), NSSize::new(pw, tree_h)));
            self.preview.setHidden(!tree_open);
            self.btn_preview_add.setFrame(NSRect::new(NSPoint::new(tw + 4.0, body_y), NSSize::new(120.0, 24.0)));
            self.btn_preview_copy.setFrame(NSRect::new(NSPoint::new(tw + 128.0, body_y), NSSize::new(84.0, 24.0)));
            self.btn_preview_add.setHidden(!tree_open);
            self.btn_preview_copy.setHidden(!tree_open);
            self.panes.setFrame(NSRect::new(NSPoint::new(panes_x, body_y), NSSize::new(panes_w, body_h)));
            self.status.setFrame(NSRect::new(NSPoint::new(8.0, 2.0), NSSize::new(w - 16.0, 18.0)));
        }
        #[cfg(ghostty_kit)]
        { self.ghostty.layout_active(&self.panes); }
        self.refresh_workspace_label();
    }

    fn refresh_workspace_label(&self) {
        let ws = self.state.workspace_cwd.lock().as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(no workspace)".into());
        let pack = self.state.host.status().pack_path;
        let sel = self.selected_rel.clone().unwrap_or_default();
        self.status.setStringValue(&NSString::from_str(&format!("Workspace: {ws}  ·  Pack: {pack}  ·  File: {sel}")));
    }

    pub fn ensure_initial_tab(&mut self) {
        let mut tabs = self.state.tabs.lock();
        if tabs.is_empty() {
            let cwd = self.state.workspace_cwd.lock().clone().unwrap_or_else(home_cwd);
            let id = Uuid::new_v4().to_string();
            tabs.push(TabState { id: id.clone(), title: "Terminal 1".into(), cwd, agent_kind: None, agent_session_id: None });
            *self.state.focused_tab_id.lock() = Some(id);
        }
        drop(tabs);
        self.rebuild_tabs();
        self.activate_focused();
        self.reload_tree();
    }

    pub fn add_tab(&mut self) {
        let cwd = self.state.workspace_cwd.lock().clone().unwrap_or_else(home_cwd);
        let id = Uuid::new_v4().to_string();
        let n = self.state.tabs.lock().len() + 1;
        self.state.tabs.lock().push(TabState { id: id.clone(), title: format!("Terminal {n}"), cwd, agent_kind: None, agent_session_id: None });
        *self.state.focused_tab_id.lock() = Some(id);
        self.rebuild_tabs();
        self.activate_focused();
        self.state.save_session();
    }

    pub fn close_focused_tab(&mut self) {
        let focused = self.state.focused_tab_id.lock().clone();
        let Some(id) = focused else { return };
        #[cfg(ghostty_kit)]
        { self.ghostty.remove(&id); }
        self.pty.close(&id);
        {
            let mut tabs = self.state.tabs.lock();
            tabs.retain(|t| t.id != id);
            *self.state.focused_tab_id.lock() = tabs.first().map(|t| t.id.clone());
        }
        if self.state.tabs.lock().is_empty() {
            self.add_tab();
        } else {
            self.rebuild_tabs();
            self.activate_focused();
            self.state.save_session();
        }
    }

    pub fn focus_tab_at(&mut self, one_based: usize) {
        if one_based == 0 { return; }
        let id = self.state.tabs.lock().get(one_based - 1).map(|t| t.id.clone());
        if let Some(id) = id {
            *self.state.focused_tab_id.lock() = Some(id);
            self.rebuild_tabs();
            self.activate_focused();
            self.state.save_session();
        }
    }

    pub fn bump_tree_width(&mut self, delta: f64) {
        self.tree_width = (self.tree_width + delta).clamp(120.0, 480.0);
        self.relayout();
    }

    pub fn bump_preview_width(&mut self, delta: f64) {
        self.preview_width = (self.preview_width + delta).clamp(160.0, 560.0);
        self.relayout();
    }

    pub fn focus_tab_number(&mut self) {
        let raw = self.selected_path.stringValue().to_string();
        let Ok(n) = raw.trim().parse::<usize>() else { return };
        if n == 0 { return; }
        let id = self.state.tabs.lock().get(n - 1).map(|t| t.id.clone());
        if let Some(id) = id {
            *self.state.focused_tab_id.lock() = Some(id);
            self.rebuild_tabs();
            self.activate_focused();
            self.state.save_session();
        }
    }

    fn rebuild_tabs(&mut self) {
        unsafe {
            for v in self.tab_bar.subviews().iter() { v.removeFromSuperview(); }
        }
        let tabs = self.state.tabs.lock().clone();
        let focused = self.state.focused_tab_id.lock().clone();
        let mut x = 8.0;
        for (i, tab) in tabs.iter().enumerate() {
            let title = if Some(&tab.id) == focused.as_ref() { format!("● {}. {}", i + 1, tab.title) } else { format!("{}. {}", i + 1, tab.title) };
            let btn = rounded_button(self.mtm, &title, NSRect::new(NSPoint::new(x, 2.0), NSSize::new(140.0, 26.0)));
            unsafe {
                btn.setTag((i as isize) + 1);
                if let Some(target) = self.tab_target {
                    btn.setTarget(Some(&*target));
                    btn.setAction(Some(sel!(termSelectTab:)));
                }
                self.tab_bar.addSubview(&btn);
            }
            x += 148.0;
        }
    }

    pub fn activate_focused(&mut self) {
        let focused = self.state.focused_tab_id.lock().clone();
        let Some(id) = focused else { return };
        let cwd = self.state.tabs.lock().iter().find(|t| t.id == id).map(|t| t.cwd.display().to_string()).unwrap_or_default();
        #[cfg(ghostty_kit)]
        {
            if let Err(err) = self.ghostty.show_in_parent(self.mtm, &id, &self.panes, &cwd) {
                eprintln!("ghostty show failed ({err}); PTY fallback");
                let _ = self.pty.create(PathBuf::from(&cwd).as_path());
            }
        }
        #[cfg(not(ghostty_kit))]
        {
            let _ = self.pty.create(PathBuf::from(&cwd).as_path());
            paint_term(&self.panes);
        }
        if *self.state.auto_resume.lock() {
            let tab = self.state.tabs.lock().iter().find(|t| t.id == id).cloned();
            if let Some(tab) = tab {
                if let (Some(kind), Some(sid)) = (tab.agent_kind.as_deref(), tab.agent_session_id.as_deref()) {
                    if let Some(cmd) = resume_command(kind, sid) {
                        self.inject_to_focused(&format!("{cmd}\n"));
                    }
                }
            }
        }
    }

    pub fn inject_to_focused(&self, text: &str) {
        let Some(id) = self.state.focused_tab_id.lock().clone() else { return };
        #[cfg(ghostty_kit)]
        { if self.ghostty.inject_text(&id, text) { return; } }
        let _ = self.pty.inject_text(&id, text);
    }

    pub fn selected_path_text(&self) -> String {
        self.selected_path.stringValue().to_string()
    }

    pub fn add_ref_selected(&self) {
        let path = self.selected_rel.clone().unwrap_or_else(|| self.selected_path.stringValue().to_string());
        if path.trim().is_empty() { return; }
        self.inject_to_focused(&format!(" {path} "));
    }

    pub fn set_workspace(&mut self, path: PathBuf) {
        *self.state.workspace_cwd.lock() = Some(path.clone());
        if let Some(id) = self.state.focused_tab_id.lock().clone() {
            if let Some(tab) = self.state.tabs.lock().iter_mut().find(|t| t.id == id) { tab.cwd = path.clone(); }
            let quoted = path.display().to_string().replace('\'', "'\\''");
            self.inject_to_focused(&format!("cd '{quoted}'\n"));
        }
        self.reload_tree();
        self.refresh_workspace_label();
        self.state.save_session();
    }

    pub fn clear_workspace(&mut self) {
        *self.state.workspace_cwd.lock() = None;
        self.selected_rel = None;
        self.reload_tree();
        self.refresh_workspace_label();
        self.state.save_session();
    }

    pub fn toggle_tree(&mut self) {
        let mut open = self.state.tree_open.lock();
        *open = !*open;
        drop(open);
        self.relayout();
    }

    pub fn reload_tree(&mut self) {
        self.tree_entries.clear();
        let Some(root) = self.state.workspace_cwd.lock().clone() else {
            self.tree_view.setString(&NSString::from_str("Open a workspace folder."));
            return;
        };
        let mut lines = String::new();
        self.append_tree_level(&root, "", 0, &mut lines);
        if lines.is_empty() {
            lines = "(empty folder)\n".into();
        }
        self.tree_view.setString(&NSString::from_str(&lines));
    }

    fn append_tree_level(
        &mut self,
        root: &std::path::Path,
        relative: &str,
        depth: usize,
        lines: &mut String,
    ) {
        let entries = workspace_fs::list_dir(root, relative).unwrap_or_default();
        let indent = "  ".repeat(depth);
        for e in entries {
            let is_dir = matches!(e.kind, EntryKind::Dir);
            let mark = if is_dir {
                if self.expanded_dirs.contains(&e.path) {
                    "▾ "
                } else {
                    "▸ "
                }
            } else {
                "  "
            };
            let n = self.tree_entries.len() + 1;
            lines.push_str(&format!("{n}. {indent}{mark}{}\n", e.name));
            self.tree_entries.push((e.path.clone(), is_dir));
            if is_dir && self.expanded_dirs.contains(&e.path) {
                self.append_tree_level(root, &e.path, depth + 1, lines);
            }
        }
    }

    fn selected_tree_path(&self) -> Option<String> {
        if let Some(p) = &self.selected_rel { return Some(p.clone()); }
        let raw = self.selected_path.stringValue().to_string();
        if let Ok(n) = raw.trim().parse::<usize>() {
            if n > 0 {
                return self.tree_entries.get(n - 1).map(|(p, _)| p.clone());
            }
        }
        let loc = self.tree_view.selectedRange().location;
        let text = self.tree_view.string().to_string();
        let line = text.get(..loc.min(text.len())).map(|p| p.chars().filter(|c| *c == '\n').count() + 1)?;
        self.tree_entries.get(line.saturating_sub(1)).map(|(p, _)| p.clone())
    }

    pub fn open_selected_file(&mut self) {
        let Some(rel) = self.selected_tree_path() else { return };
        let is_dir = self
            .tree_entries
            .iter()
            .find(|(p, _)| p == &rel)
            .map(|(_, d)| *d)
            .unwrap_or(false);
        self.selected_rel = Some(rel.clone());
        self.selected_path.setStringValue(&NSString::from_str(&rel));
        if is_dir {
            if self.expanded_dirs.contains(&rel) {
                self.expanded_dirs.remove(&rel);
                // Collapse nested expansions under this dir.
                self.expanded_dirs
                    .retain(|p| !(p.starts_with(&format!("{rel}/"))));
            } else {
                self.expanded_dirs.insert(rel);
            }
            self.reload_tree();
        } else {
            self.preview_file(&rel);
        }
        self.refresh_workspace_label();
    }

    pub fn preview_file(&self, relative: &str) {
        let Some(root) = self.state.workspace_cwd.lock().clone() else { return };
        match workspace_fs::read_file(&root, relative) {
            Ok(content) => {
                let text = match content {
                    workspace_fs::FileContent::Text { content, .. } => content,
                    workspace_fs::FileContent::Binary { message, .. } => message,
                    workspace_fs::FileContent::TooLarge { message, .. } => message,
                };
                self.preview.setString(&NSString::from_str(&text));
            }
            Err(err) => self.preview.setString(&NSString::from_str(&format!("Error: {err}"))),
        }
    }

    pub fn copy_selected_path(&self, absolute: bool) {
        let Some(rel) = self.selected_tree_path() else { return };
        let text = if absolute {
            let Some(root) = self.state.workspace_cwd.lock().clone() else { return };
            root.join(&rel).display().to_string()
        } else {
            rel
        };
        let _ = clipboard::write_text(text);
    }

    pub fn reveal_selected(&self) {
        let Some(rel) = self.selected_tree_path() else { return };
        let Some(root) = self.state.workspace_cwd.lock().clone() else { return };
        let path = root.join(&rel);
        if let Ok((cmd, args)) = workspace_fs::reveal_command(&path) {
            let _ = std::process::Command::new(cmd).args(args).status();
        }
    }

    fn line_ref_from_preview(&self) -> Option<String> {
        let rel = self.selected_rel.clone()?;
        let text = self.preview.string().to_string();
        let range = self.preview.selectedRange();
        if range.length == 0 {
            return Some(format!("{rel}:1"));
        }
        let start = range.location.min(text.len());
        let end = (range.location + range.length).min(text.len());
        let start_line = text.get(..start).map(|p| p.chars().filter(|c| *c == '\n').count() + 1)?;
        let end_line = text.get(..end).map(|p| p.chars().filter(|c| *c == '\n').count() + 1)?;
        let a = start_line.min(end_line);
        let b = start_line.max(end_line);
        Some(if a == b { format!("{rel}:{a}") } else { format!("{rel}:{a}-{b}") })
    }

    pub fn preview_add_to_terminal(&self) {
        if let Some(r) = self.line_ref_from_preview() {
            self.inject_to_focused(&format!(" {r} "));
        }
    }

    pub fn preview_copy_ref(&self) {
        if let Some(r) = self.line_ref_from_preview() {
            let _ = clipboard::write_text(r);
        }
    }

    pub fn restore_previous_session(&mut self) {
        let Some(prev) = paiku_host::session::load_previous_session() else { return };
        *self.state.workspace_cwd.lock() = prev.workspace_cwd.as_ref().map(PathBuf::from);
        *self.state.auto_resume.lock() = prev.auto_resume_agent_sessions;
        let tabs: Vec<TabState> = prev.tabs.into_iter().map(|t| TabState {
            id: t.id, title: t.title,
            cwd: t.cwd.map(PathBuf::from).unwrap_or_else(home_cwd),
            agent_kind: t.agent_kind, agent_session_id: t.agent_session_id,
        }).collect();
        *self.state.focused_tab_id.lock() = prev.focused_tab_id;
        *self.state.tabs.lock() = tabs;
        self.rebuild_tabs();
        self.activate_focused();
        self.reload_tree();
        self.refresh_workspace_label();
    }
}
