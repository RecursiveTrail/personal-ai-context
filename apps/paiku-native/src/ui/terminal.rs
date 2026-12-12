//! Terminal surface: parity chrome (toolbar + tabs), tree/preview, vt TermView panes.
//! Layout matches prior workbench: Prefs|Tree|Open…|Clear + workspace; tabs +/×.
//! Path refs come from preview Add to Terminal / Copy location (no tab-bar Add ref).
//! Preview column is hidden until a file is selected. No invented footer button strip.
//! File tree is HIG `NSOutlineView` inset list (see `file_tree`).

use crate::pty_term::PtyHub;
use crate::state::{home_cwd, AppState, TabState};
use crate::term_view::TermViewHost;
use crate::ui::actions::wire_button;
use crate::ui::file_tree::FileTreePanel;
use crate::ui::preview_text::{self, enable_preview_hscroll};
use crate::ui::splitter::{PaneSplitter, SPLIT_HIT_W, SPLIT_PREVIEW, SPLIT_TREE};
use crate::ui::theme::{effective_terminal_colors, ThemePreset};
use crate::ui::tokens;
use crate::ui::widgets::{
    apply_editor_colors, apply_explorer_collapse_icon, apply_label_ink, chrome_button,
    configure_scroll_no_hscroll, configure_wrapping_text_view, icon_button, paint_cream,
    paint_pill, paint_rgb, paint_term, pill_button, rounded_button, style_session_pill,
    tint_chrome_button,
};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSButton, NSEventType, NSFont, NSMenu, NSMenuItem, NSScrollView, NSTextField, NSTextView,
    NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use paiku_host::clipboard;
use paiku_host::session::resume_command;
use paiku_host::terminal_prefs::{
    self, clamp_terminal_preview_frac, clamp_terminal_tree_frac,
};
use paiku_host::workspace_fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

/// Shell output must be quiet this long before a resume inject (prompt settled).
const RESUME_SHELL_QUIET: Duration = Duration::from_millis(300);
/// Inject anyway once the PTY is this old (shells that print no prompt).
const RESUME_SHELL_MAX_WAIT: Duration = Duration::from_secs(8);

pub struct TerminalController {
    pub root: Retained<NSView>,
    panes: Retained<NSView>,
    pub(crate) file_tree: FileTreePanel,
    preview_scroll: Retained<NSScrollView>,
    preview: Retained<NSTextView>,
    toolbar: Retained<NSView>,
    tab_bar: Retained<NSView>,
    workspace_label: Retained<NSTextField>,
    status: Retained<NSTextField>,
    btn_prefs: Retained<NSButton>,
    btn_tree: Retained<NSButton>,
    btn_open: Retained<NSButton>,
    btn_clear: Retained<NSButton>,
    btn_add_tab: Retained<NSButton>,
    btn_open_file: Retained<NSButton>,
    btn_copy_path: Retained<NSButton>,
    btn_copy_abs: Retained<NSButton>,
    btn_reveal: Retained<NSButton>,
    btn_preview_add: Retained<NSButton>,
    btn_preview_copy: Retained<NSButton>,
    preview_menu: Retained<NSMenu>,
    preview_tab_bar: Retained<NSView>,
    split_tree: Retained<PaneSplitter>,
    split_preview: Retained<PaneSplitter>,
    state: Arc<AppState>,
    pty: Arc<PtyHub>,
    term_view: TermViewHost,
    /// Fraction of total width for file explorer when open (default 0.25).
    tree_frac: f64,
    /// Of remaining width after tree, fraction for preview when visible (default 0.5).
    preview_frac_of_rest: f64,
    /// Narrow rail vs normal explorer width (replaces Tree nav toggle).
    explorer_collapsed: bool,
    /// Active preview path (also in `open_previews` when Some).
    selected_rel: Option<String>,
    /// Ordered set of open preview files (multi-tab; persisted via session FR5).
    open_previews: Vec<String>,
    /// False while Shelves/Skills/MCP is frontmost — content-view splitters must hide.
    route_visible: bool,
    mtm: MainThreadMarker,
    tab_target: Option<*const AnyObject>,
    /// Transient non-blocking hint shown in the status label (survives pane activation).
    status_hint: Option<String>,
    /// Running Claude subagents per tab id (badge FR4); refreshed by the hook poll.
    subagent_counts: std::collections::HashMap<String, usize>,
}

impl TerminalController {
    pub fn new(mtm: MainThreadMarker, state: Arc<AppState>, frame: NSRect) -> Self {
        let root = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: frame];
            paint_cream(&v);
            v
        };
        let toolbar = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> =
                msg_send![v, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, 36.0))];
            paint_cream(&v);
            v
        };
        let tab_bar = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> =
                msg_send![v, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, 32.0))];
            paint_cream(&v);
            v
        };
        let file_tree = FileTreePanel::new(mtm);
        let preview_scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> = msg_send![
                s,
                initWithFrame: NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(tokens::PREVIEW_WIDTH, 100.0)
                )
            ];
            configure_scroll_no_hscroll(&s);
            s.setBorderType(objc2_app_kit::NSBorderType::NoBorder);
            s
        };
        let preview = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> =
                msg_send![t, initWithFrame: preview_scroll.bounds()];
            t.setEditable(false);
            t.setSelectable(true);
            t.setString(&NSString::from_str(""));
            t.setFont(Some(&NSFont::systemFontOfSize(tokens::FONT_UI)));
            configure_wrapping_text_view(&t, tokens::PREVIEW_WIDTH, tokens::SPACE_4);
            t
        };
        unsafe {
            preview_scroll.setDocumentView(Some(preview.as_ref()));
            enable_preview_hscroll(&preview_scroll);
        }
        let preview_menu = NSMenu::new(mtm);
        let panes = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> =
                msg_send![v, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 100.0))];
            paint_term(&v);
            v
        };
        let status = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> =
                msg_send![f, initWithFrame: NSRect::new(NSPoint::new(8.0, 4.0), NSSize::new(400.0, 18.0))];
            f.setBezeled(false);
            f.setDrawsBackground(false);
            f.setEditable(false);
            f.setStringValue(&NSString::from_str(""));
            f
        };
        // Folder name header above the file tree (not the hidden toolbar).
        let workspace_label = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> = msg_send![
                f,
                initWithFrame: NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(tokens::TREE_WIDTH, tokens::TAB_H)
                )
            ];
            f.setBezeled(false);
            f.setDrawsBackground(false);
            f.setEditable(false);
            f.setSelectable(false);
            f.setFont(Some(&NSFont::boldSystemFontOfSize(tokens::FONT_UI)));
            f.setStringValue(&NSString::from_str("No folder"));
            f
        };

        let btn_prefs = rounded_button(mtm, "Prefs", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(64.0, 28.0)));
        let btn_tree = icon_button(
            mtm,
            "chevron.left",
            "Collapse explorer",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(28.0, 24.0)),
        );
        let btn_open = rounded_button(mtm, "Open…", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(72.0, 28.0)));
        let btn_clear = rounded_button(mtm, "Clear", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(64.0, 28.0)));
        let btn_add_tab =
            pill_button(mtm, "+", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(28.0, 26.0)));
        // Soft circular chrome for +.
        let quiet = crate::ui::theme::Rgb {
            r: tokens::CREAM_DARK_R,
            g: tokens::CREAM_DARK_G,
            b: tokens::CREAM_DARK_B,
        };
        paint_pill(btn_add_tab.as_ref(), quiet, 26.0);
        let btn_open_file = rounded_button(mtm, "Open", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(56.0, 24.0)));
        let btn_copy_path = rounded_button(mtm, "Copy Path", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(88.0, 24.0)));
        let btn_copy_abs = rounded_button(mtm, "Copy Abs", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(80.0, 24.0)));
        let btn_reveal = rounded_button(mtm, "Reveal", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(72.0, 24.0)));
        let btn_preview_add = rounded_button(mtm, "Add to Terminal", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(120.0, 24.0)));
        let btn_preview_copy = rounded_button(mtm, "Copy", NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(64.0, 24.0)));
        let preview_tab_bar = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> =
                msg_send![v, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, tokens::TAB_H))];
            paint_cream(&v);
            v
        };
        let split_tree = PaneSplitter::new(mtm, SPLIT_TREE);
        let split_preview = PaneSplitter::new(mtm, SPLIT_PREVIEW);
        let prefs = terminal_prefs::load_prefs();
        let tree_frac = clamp_terminal_tree_frac(prefs.terminal_tree_frac);
        let preview_frac_of_rest = clamp_terminal_preview_frac(prefs.terminal_preview_frac);

        unsafe {
            root.addSubview(&toolbar);
            root.addSubview(&tab_bar);
            root.addSubview(&workspace_label);
            // Collapse/Expand must live on root (not the hidden toolbar) so it stays visible.
            root.addSubview(&btn_tree);
            root.addSubview(file_tree.view());
            root.addSubview(&btn_open_file);
            root.addSubview(&btn_copy_path);
            root.addSubview(&btn_copy_abs);
            root.addSubview(&btn_reveal);
            root.addSubview(&preview_tab_bar);
            root.addSubview(&preview_scroll);
            root.addSubview(split_tree.ns());
            root.addSubview(split_preview.ns());
            root.addSubview(&panes);
            root.addSubview(&status);

            toolbar.addSubview(&btn_prefs);
            toolbar.addSubview(&btn_open);
            toolbar.addSubview(&btn_clear);

            tab_bar.addSubview(&btn_add_tab);
        }

        let pty = PtyHub::new();
        let term_view = TermViewHost::new(mtm, pty.clone());
        let mut me = Self {
            root,
            panes,
            file_tree,
            preview_scroll,
            preview,
            toolbar,
            tab_bar,
            workspace_label,
            status,
            btn_prefs,
            btn_tree,
            btn_open,
            btn_clear,
            btn_add_tab,
            btn_open_file,
            btn_copy_path,
            btn_copy_abs,
            btn_reveal,
            btn_preview_add,
            btn_preview_copy,
            preview_menu,
            preview_tab_bar,
            split_tree,
            split_preview,
            state,
            pty,
            term_view,
            tree_frac,
            preview_frac_of_rest,
            explorer_collapsed: false,
            selected_rel: None,
            open_previews: Vec::new(),
            route_visible: true,
            mtm,
            tab_target: None,
            status_hint: None,
            subagent_counts: std::collections::HashMap::new(),
        };
        // Layout panes first; activate again after makeKeyAndOrderFront when windowed.
        me.relayout();
        me.ensure_initial_tab();
        me
    }

    pub fn set_frame(&mut self, frame: NSRect) {
        unsafe {
            self.root.setFrame(frame);
        }
        self.relayout();
    }

    pub fn apply_theme(
        &mut self,
        workbench: &ThemePreset,
        editor: &ThemePreset,
        terminal: &paiku_host::terminal_prefs::TerminalTheme,
        dark_term: bool,
    ) {
        paint_rgb(&self.root, workbench.workbench.canvas);
        paint_rgb(&self.toolbar, workbench.workbench.surface);
        paint_rgb(&self.tab_bar, workbench.workbench.surface);
        paint_rgb(&self.preview_tab_bar, workbench.workbench.surface);
        apply_label_ink(&self.workspace_label, workbench.workbench.ink);
        self.file_tree
            .apply_theme(workbench.workbench.surface, workbench.workbench.ink);
        let (term_bg, term_fg, term_cursor, term_dark) = effective_terminal_colors(terminal);
        if let Some(bg) = crate::ui::theme::Rgb::from_hex(&term_bg) {
            paint_rgb(&self.panes, bg);
        }
        unsafe {
            self.preview_scroll.setDrawsBackground(true);
            self.preview_scroll
                .setBackgroundColor(&editor.editor.background.ns_color());
        }
        apply_editor_colors(
            &self.preview,
            editor.editor.background,
            editor.editor.foreground,
        );
        // Re-color open preview so syntax tracks editor theme Save (AC2).
        if let Some(rel) = self.selected_rel.clone() {
            self.preview_file(&rel);
        }
        self.split_tree.paint(workbench.workbench.outline_or_line());
        self.split_preview.paint(workbench.workbench.outline_or_line());
        // Product Vt/TermView pane visibly tracks theme Save.
        self.term_view.apply_font_size(terminal.font_size);
        self.term_view.apply_theme(&term_bg, &term_fg, &term_cursor);
        unsafe {
            self.workspace_label
                .setFont(Some(&crate::ui::fonts::ui_font_bold(tokens::font_ui())));
        }
        self.file_tree.apply_type_scale();
        self.rebuild_tabs();
        self.rebuild_preview_tabs();
        self.relayout();
        let _ = (dark_term, term_dark);
    }

    pub fn wire_actions(&mut self, target: &AnyObject) {
        self.tab_target = Some(target as *const AnyObject);
        // Prefs / Open… / Clear removed from chrome — menus still expose Preferences + Open folder.
        wire_button(&self.btn_tree, target, sel!(termCollapse:));
        wire_button(&self.btn_add_tab, target, sel!(termAddTab:));
        wire_button(&self.btn_open_file, target, sel!(termOpenFile:));
        wire_button(&self.btn_copy_path, target, sel!(termCopyPath:));
        wire_button(&self.btn_copy_abs, target, sel!(termCopyAbs:));
        wire_button(&self.btn_reveal, target, sel!(termReveal:));
        wire_button(&self.btn_preview_add, target, sel!(termPreviewAdd:));
        wire_button(&self.btn_preview_copy, target, sel!(termPreviewCopy:));
        self.split_tree.set_target(target);
        self.split_preview.set_target(target);
        self.install_preview_context_menu(target);
        self.file_tree.wire_target(target);
        self.file_tree.install_context_menu(self.mtm, target);
        self.rebuild_tabs();
        self.reload_tree();
    }

    fn install_preview_context_menu(&mut self, target: &AnyObject) {
        let mtm = self.mtm;
        // Clear prior items (re-wire safe).
        while self.preview_menu.numberOfItems() > 0 {
            self.preview_menu.removeItemAtIndex(0);
        }
        unsafe {
            let add = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str("Add to Terminal"),
                Some(sel!(termPreviewAdd:)),
                &NSString::from_str(""),
            );
            add.setTarget(Some(target));
            self.preview_menu.addItem(&add);

            let copy = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str("Copy location"),
                Some(sel!(termPreviewCopy:)),
                &NSString::from_str(""),
            );
            copy.setTarget(Some(target));
            self.preview_menu.addItem(&copy);

            let browser = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str("Open in Browser"),
                Some(sel!(termPreviewOpenBrowser:)),
                &NSString::from_str(""),
            );
            browser.setTarget(Some(target));
            self.preview_menu.addItem(&browser);

            self.preview_menu.addItem(&NSMenuItem::separatorItem(mtm));

            let close = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str("Close Preview"),
                Some(sel!(termClosePreview:)),
                &NSString::from_str(""),
            );
            close.setTarget(Some(target));
            self.preview_menu.addItem(&close);

            self.preview_menu.setAutoenablesItems(true);
            self.preview.setMenu(Some(&self.preview_menu));
        }
    }

    pub fn view(&self) -> &NSView {
        &self.root
    }

    /// Hide/show content-view Terminal chrome with the Terminal route so splitters
    /// do not cover Shelves/Skills/MCP.
    pub fn set_route_visible(&mut self, visible: bool) {
        self.route_visible = visible;
        if !visible {
            // Content-hosted splitters are siblings of the Terminal root — hide
            // explicitly so they do not sit over Shelves/Skills/MCP.
            unsafe {
                self.split_tree.ns().setHidden(true);
                self.split_preview.ns().setHidden(true);
            }
            return;
        }
        self.relayout();
        self.activate_focused();
    }

    pub fn drag_split(&mut self, kind: i64, delta: f64) {
        let w = self.root.bounds().size.width.max(1.0);
        const MIN_TREE: f64 = 140.0;
        const MIN_PREVIEW: f64 = 160.0;
        const MIN_TERM: f64 = 200.0;
        const SPLIT_W: f64 = SPLIT_HIT_W;
        // Explorer always participates; Collapse only narrows width.
        *self.state.tree_open.lock() = true;
        if self.explorer_collapsed && kind == SPLIT_TREE {
            // Collapse hides the tree handle; log once if a stale drag arrives.
            use std::sync::atomic::{AtomicBool, Ordering};
            static LOGGED: AtomicBool = AtomicBool::new(false);
            if LOGGED
                .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                eprintln!("paiku splitter drag ignored reason=collapsed kind={kind}");
            }
            return;
        }
        let has_preview = !self.open_previews.is_empty();
        if kind == SPLIT_TREE {
            let mut tw = (self.tree_frac * w) + delta;
            let max_tw = (w - MIN_TERM - SPLIT_W).max(MIN_TREE);
            tw = tw.clamp(MIN_TREE, max_tw);
            self.tree_frac = clamp_terminal_tree_frac(tw / w);
        } else if kind == SPLIT_PREVIEW && has_preview {
            let tw = (self.tree_frac * w).clamp(MIN_TREE, w - MIN_TERM);
            let rest = (w - tw - SPLIT_W * 2.0).max(1.0);
            let mut pw = (self.preview_frac_of_rest * rest) + delta;
            pw = pw.clamp(MIN_PREVIEW, (rest - MIN_TERM).max(MIN_PREVIEW));
            self.preview_frac_of_rest = clamp_terminal_preview_frac(pw / rest);
        }
        self.relayout();
    }

    pub fn persist_split_fracs(&self) {
        let mut prefs = terminal_prefs::load_prefs();
        prefs.terminal_tree_frac = clamp_terminal_tree_frac(self.tree_frac);
        prefs.terminal_preview_frac = clamp_terminal_preview_frac(self.preview_frac_of_rest);
        let _ = terminal_prefs::save_prefs(&prefs);
    }

    pub fn relayout(&mut self) {
        let bounds = self.root.bounds();
        let w = bounds.size.width;
        let h = bounds.size.height;
        // One chrome owner is the app nav. Terminal only keeps the tab strip.
        let toolbar_h = 0.0;
        let tab_h = tokens::tab_h();
        let status_h = 0.0;
        let body_y = 0.0;
        let body_h = (h - tab_h).max(40.0);
        *self.state.tree_open.lock() = true;
        let has_preview = !self.open_previews.is_empty();
        const MIN_TREE: f64 = 140.0;
        const COLLAPSED_TREE: f64 = 44.0;
        const MIN_PREVIEW: f64 = 160.0;
        const MIN_TERM: f64 = 200.0;
        const SPLIT_W: f64 = SPLIT_HIT_W;
        let tw = if self.explorer_collapsed {
            COLLAPSED_TREE
        } else {
            (w * self.tree_frac).clamp(MIN_TREE, (w - MIN_TERM - SPLIT_W).max(MIN_TREE))
        };
        let (pw, panes_x, panes_w) = if has_preview {
            let rest = (w - tw - SPLIT_W * 2.0).max(MIN_TERM + MIN_PREVIEW);
            let pw = (rest * self.preview_frac_of_rest)
                .clamp(MIN_PREVIEW, (rest - MIN_TERM).max(MIN_PREVIEW));
            let panes_x = tw + SPLIT_W + pw + SPLIT_W;
            let panes_w = (w - panes_x).max(MIN_TERM);
            (pw, panes_x, panes_w)
        } else {
            let panes_x = tw + SPLIT_W;
            let panes_w = (w - panes_x).max(MIN_TERM);
            (0.0, panes_x, panes_w)
        };

        unsafe {
            self.toolbar.setHidden(true);
            self.btn_prefs.setHidden(true);
            self.btn_open.setHidden(true);
            self.btn_clear.setHidden(true);
            // No permanent tree/footer button strip.
            for b in [
                &self.btn_open_file,
                &self.btn_copy_path,
                &self.btn_copy_abs,
                &self.btn_reveal,
            ] {
                b.setHidden(true);
            }
            self.status.setHidden(true);

            self.tab_bar.setFrame(NSRect::new(
                NSPoint::new(0.0, h - tab_h),
                NSSize::new(w, tab_h),
            ));

            // Folder name + Collapse/Expand above the outline.
            let tree_header_h = tokens::tab_h();
            let tree_list_h = (body_h - tree_header_h).max(0.0);
            self.workspace_label.setFrame(NSRect::new(
                NSPoint::new(tokens::SPACE_2, body_y + tree_list_h),
                NSSize::new((tw - 80.0).max(0.0), tree_header_h),
            ));
            self.workspace_label.setHidden(self.explorer_collapsed);
            apply_explorer_collapse_icon(&self.btn_tree, self.explorer_collapsed);
            self.btn_tree.setFrame(NSRect::new(
                NSPoint::new(
                    if self.explorer_collapsed {
                        8.0
                    } else {
                        (tw - 32.0).max(4.0)
                    },
                    body_y + tree_list_h + 2.0,
                ),
                NSSize::new(28.0, 24.0),
            ));
            self.btn_tree.setHidden(false);
            self.file_tree.scroll.setFrame(NSRect::new(
                NSPoint::new(0.0, body_y),
                NSSize::new(tw, tree_list_h),
            ));
            self.file_tree.scroll.setHidden(false);

            let preview_visible = has_preview;
            let preview_x = tw + SPLIT_W;
            let preview_tabs_h = if preview_visible {
                tokens::tab_h()
            } else {
                0.0
            };
            let preview_body_h = (body_h - preview_tabs_h).max(0.0);
            self.preview_tab_bar.setFrame(NSRect::new(
                NSPoint::new(preview_x, body_y + preview_body_h),
                NSSize::new(pw, preview_tabs_h),
            ));
            self.preview_tab_bar.setHidden(!preview_visible);
            self.preview_scroll.setFrame(NSRect::new(
                NSPoint::new(preview_x, body_y),
                NSSize::new(pw, preview_body_h),
            ));
            self.preview_scroll.setHidden(!preview_visible);
            self.btn_preview_add.setHidden(true);
            self.btn_preview_copy.setHidden(true);
            if preview_visible && pw > 40.0 {
                let _: () = msg_send![
                    &*self.preview,
                    setFrame: NSRect::new(
                        NSPoint::new(0.0, 0.0),
                        NSSize::new(pw, preview_body_h.max(200.0))
                    )
                ];
                // Code preview uses non-wrapping monospace (gutter alignment); keep padding.
                unsafe {
                    let _: () = msg_send![&*self.preview, setTextContainerInset: NSSize::new(tokens::SPACE_4, tokens::SPACE_4)];
                }
                let _ = pw;
            }

            self.panes.setFrame(NSRect::new(
                NSPoint::new(panes_x, body_y),
                NSSize::new(panes_w, body_h),
            ));
            let _ = toolbar_h;
            let _ = status_h;
            let _ = preview_visible;
        }
        let tree_split_local = NSRect::new(
            NSPoint::new(tw, body_y),
            NSSize::new(SPLIT_W, body_h),
        );
        let preview_split_local = NSRect::new(
            NSPoint::new(tw + SPLIT_W + pw, body_y),
            NSSize::new(SPLIT_W, body_h),
        );
        if self.route_visible {
            self.term_view.layout(&self.panes);
        }
        // Raise tree/preview splitters on the window content view for reliable hit-testing.
        self.sync_splitters_on_content(tree_split_local, preview_split_local, has_preview);
        self.refresh_workspace_label();
        self.refresh_status_visibility();
    }

    /// Reparent Terminal splitters onto the window content view (above the term grid).
    fn sync_splitters_on_content(
        &self,
        tree_local: NSRect,
        preview_local: NSRect,
        preview_visible: bool,
    ) {
        if !self.route_visible {
            unsafe {
                self.split_tree.ns().setHidden(true);
                self.split_preview.ns().setHidden(true);
            }
            return;
        }
        let Some(window) = self.root.window() else {
            unsafe {
                self.split_tree.ns().setFrame(tree_local);
                self.split_preview.ns().setFrame(preview_local);
                self.split_tree.ns().setHidden(self.explorer_collapsed);
                self.split_preview.ns().setHidden(!preview_visible);
            }
            self.split_tree.bring_to_front();
            self.split_preview.bring_to_front();
            return;
        };
        let Some(content) = window.contentView() else {
            return;
        };
        unsafe {
            let tree_c = self
                .root
                .convertRect_toView(tree_local, Some(content.as_ref()));
            let preview_c = self
                .root
                .convertRect_toView(preview_local, Some(content.as_ref()));
            self.split_tree
                .attach_on_content(&content, tree_c, self.explorer_collapsed);
            self.split_preview
                .attach_on_content(&content, preview_c, !preview_visible);
        }
    }

    fn refresh_workspace_label(&self) {
        let label = self
            .state
            .workspace_cwd
            .lock()
            .as_ref()
            .and_then(|p| {
                p.file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .or_else(|| Some(p.display().to_string()))
            })
            .unwrap_or_else(|| "No folder".into());
        self.workspace_label
            .setStringValue(&NSString::from_str(&label));
        // Reserve status exclusively for Terminal fallback / error diagnostics (never
        // overlap the bottom of the file tree with selected_rel).
    }

    pub fn set_status(&self, text: &str) {
        self.status.setStringValue(&NSString::from_str(text));
        self.refresh_status_visibility();
    }

    /// Show a transient, non-blocking hint in the Terminal status label.
    pub fn show_hint(&mut self, text: &str) {
        self.status_hint = Some(text.to_string());
        self.set_status(text);
    }

    /// Clear the hint shown by [`Self::show_hint`] (no-op if an error replaced it).
    pub fn clear_hint(&mut self) {
        let Some(hint) = self.status_hint.take() else {
            return;
        };
        if self.status.stringValue().to_string() == hint {
            self.set_status("");
        }
    }

    fn refresh_status_visibility(&self) {
        let text = self.status.stringValue().to_string();
        let show = !text.is_empty();
        unsafe {
            self.status.setHidden(!show);
            if show {
                let pf = self.panes.frame();
                self.status
                    .setFont(Some(&NSFont::systemFontOfSize(tokens::FONT_TREE)));
                let warn = crate::ui::theme::Rgb {
                    r: 0.90,
                    g: 0.72,
                    b: 0.45,
                };
                apply_label_ink(&self.status, warn);
                self.status.setFrame(NSRect::new(
                    NSPoint::new(pf.origin.x + 8.0, 4.0),
                    NSSize::new((pf.size.width - 16.0).max(40.0), 18.0),
                ));
            }
        }
    }

    fn start_vt_product_pane(&mut self, id: &str, cwd: &str) {
        let path = PathBuf::from(cwd);
        if let Err(err) = self.pty.create(id, path.as_path()) {
            eprintln!("pty create failed ({err}); engine={}", self.term_view.backend_name());
            self.set_status(&format!("Terminal failed: {err}"));
            paint_term(&self.panes);
            return;
        }
        self.term_view.show_in_parent(&self.panes, id);
        eprintln!(
            "Terminal engine: {} (session={id})",
            self.term_view.backend_name()
        );
        // Engine name stays in logs only; the status label is reserved for errors/hints.
        let status = self.status_hint.clone().unwrap_or_default();
        self.set_status(&status);
        let prefs = terminal_prefs::load_prefs();
        let (term_bg, term_fg, term_cursor, _) = effective_terminal_colors(&prefs.theme);
        self.term_view.apply_theme(&term_bg, &term_fg, &term_cursor);
    }

    pub fn ensure_initial_tab(&mut self) {
        let mut tabs = self.state.tabs.lock();
        if tabs.is_empty() {
            let cwd = self
                .state
                .workspace_cwd
                .lock()
                .clone()
                .unwrap_or_else(home_cwd);
            let id = Uuid::new_v4().to_string();
            tabs.push(TabState {
                id: id.clone(),
                title: "Terminal 1".into(),
                cwd,
                agent_kind: None,
                agent_session_id: None,
            });
            *self.state.focused_tab_id.lock() = Some(id);
        }
        drop(tabs);
        self.rebuild_tabs();
        self.activate_focused();
        self.reload_tree();
    }

    pub fn add_tab(&mut self) {
        let cwd = self
            .state
            .workspace_cwd
            .lock()
            .clone()
            .unwrap_or_else(home_cwd);
        let id = Uuid::new_v4().to_string();
        let n = self.state.tabs.lock().len() + 1;
        self.state.tabs.lock().push(TabState {
            id: id.clone(),
            title: format!("Terminal {n}"),
            cwd,
            agent_kind: None,
            agent_session_id: None,
        });
        *self.state.focused_tab_id.lock() = Some(id);
        self.rebuild_tabs();
        // Ensure panes have a non-zero frame before TermView show/VT open (FR1/FR2).
        self.relayout();
        self.activate_focused();
        self.focus_terminal_pane();
        self.state.save_session();
    }

    /// Session picker launch (FR9): new Terminal tab in `cwd`, pre-tagged with the agent
    /// session so poll/activate never re-inject. Returns the new tab id.
    pub fn add_agent_tab(
        &mut self,
        cwd: PathBuf,
        title: &str,
        agent_kind: &str,
        agent_session_id: &str,
    ) -> String {
        let id = Uuid::new_v4().to_string();
        self.state.tabs.lock().push(TabState {
            id: id.clone(),
            title: title.to_string(),
            cwd,
            agent_kind: Some(agent_kind.to_string()),
            agent_session_id: Some(agent_session_id.to_string()),
        });
        *self.state.focused_tab_id.lock() = Some(id.clone());
        self.rebuild_tabs();
        self.relayout();
        self.activate_focused();
        self.focus_terminal_pane();
        self.state.save_session();
        id
    }

    /// Focus an existing tab by id (session picker: session already open). False if gone.
    pub fn focus_tab_id(&mut self, id: &str) -> bool {
        let idx = self.state.tabs.lock().iter().position(|t| t.id == id);
        match idx {
            Some(i) => {
                self.focus_tab_at(i + 1);
                self.focus_terminal_pane();
                true
            }
            None => false,
        }
    }

    /// Subagent badge (FR3/FR4): prune markers of closed tabs, re-count running subagents
    /// per live tab, and repaint the tab strip only when a count changed. Cheap dir reads;
    /// called from the ≥250 ms hook poll — never from the key path.
    pub fn refresh_subagent_counts(&mut self) -> bool {
        let home = home_cwd();
        let ids: Vec<String> = self.state.tabs.lock().iter().map(|t| t.id.clone()).collect();
        let live: Vec<&str> = ids.iter().map(String::as_str).collect();
        paiku_host::agent_subagents::prune_closed_tabs(&home, &live);
        let mut next = std::collections::HashMap::new();
        for id in &ids {
            let n = paiku_host::agent_subagents::running_subagent_count(&home, id);
            if n > 0 {
                next.insert(id.clone(), n);
            }
        }
        if next == self.subagent_counts {
            return false;
        }
        self.subagent_counts = next;
        self.rebuild_tabs();
        true
    }

    /// True when the tab's PTY exists (shell spawned this process).
    pub fn tab_has_live_pty(&self, tab_id: &str) -> bool {
        self.pty.age(tab_id).is_some()
    }

    pub fn subagent_count(&self, tab_id: &str) -> usize {
        self.subagent_counts.get(tab_id).copied().unwrap_or(0)
    }

    pub fn close_focused_tab(&mut self) {
        let focused = self.state.focused_tab_id.lock().clone();
        if let Some(id) = focused {
            self.close_tab_by_id(&id);
        }
    }

    pub fn close_tab_at(&mut self, one_based: usize) {
        if one_based == 0 {
            return;
        }
        let id = self
            .state
            .tabs
            .lock()
            .get(one_based - 1)
            .map(|t| t.id.clone());
        if let Some(id) = id {
            self.close_tab_by_id(&id);
        }
    }

    fn close_tab_by_id(&mut self, id: &str) {
        let was_last = {
            let mut tabs = self.state.tabs.lock();
            let Some(idx) = tabs.iter().position(|t| t.id == id) else {
                return;
            };
            tabs.remove(idx);
            if tabs.is_empty() {
                true
            } else {
                let focused = self.state.focused_tab_id.lock().clone();
                if focused.as_deref() == Some(id) {
                    let next = tabs
                        .get(idx.saturating_sub(1))
                        .or_else(|| tabs.first())
                        .map(|t| t.id.clone());
                    *self.state.focused_tab_id.lock() = next;
                }
                false
            }
        };
        self.term_view.remove(id);
        self.pty.close(id);
        // Subagent badge FR3: a closed tab's running set is gone with it.
        paiku_host::agent_subagents::clear_tab(&home_cwd(), id);
        self.subagent_counts.remove(id);
        if was_last {
            self.ensure_initial_tab();
            self.state.save_session();
            return;
        }
        self.rebuild_tabs();
        self.activate_focused();
        self.state.save_session();
    }

    /// ⌘W: close active preview tab first; else focused Terminal tab (FR3). Never quits.
    pub fn close_preview_or_terminal_tab(&mut self) {
        if !self.open_previews.is_empty() {
            self.close_preview();
            return;
        }
        self.close_focused_tab();
    }

    pub fn focus_tab_at(&mut self, one_based: usize) {
        if one_based == 0 {
            return;
        }
        let id = self
            .state
            .tabs
            .lock()
            .get(one_based - 1)
            .map(|t| t.id.clone());
        if let Some(id) = id {
            *self.state.focused_tab_id.lock() = Some(id);
            self.rebuild_tabs();
            self.activate_focused();
            self.state.save_session();
        }
    }

    fn pill_origin_and_height() -> (f64, f64) {
        let bar = tokens::tab_h();
        let h = (bar - 6.0).max(24.0);
        let y = ((bar - h) * 0.5).max(0.0);
        (y, h)
    }

    fn rebuild_tabs(&mut self) {
        unsafe {
            // Remove prior tab pills only (keep + which is a field on tab_bar).
            let keep: [*const NSView; 1] = [Retained::as_ptr(&self.btn_add_tab) as *const NSView];
            let subviews = self.tab_bar.subviews();
            let mut to_remove = Vec::new();
            for v in subviews.iter() {
                let ptr = Retained::as_ptr(&v) as *const NSView;
                if !keep.contains(&ptr) {
                    to_remove.push(v);
                }
            }
            for v in to_remove {
                v.removeFromSuperview();
            }
        }
        let tabs = self.state.tabs.lock().clone();
        let focused = self.state.focused_tab_id.lock().clone();
        let prefs = terminal_prefs::load_prefs();
        let wb = crate::ui::theme::get_preset(&prefs.workbench_theme_id);
        let mut x = 40.0; // after +
        for (i, tab) in tabs.iter().enumerate() {
            let selected = Some(&tab.id) == focused.as_ref();
            let title = tab.title.clone();
            let subagents = self.subagent_counts.get(&tab.id).copied().unwrap_or(0);
            let badge_text = subagent_badge_text(subagents);
            let badge_w = badge_text
                .as_ref()
                .map(|t| t.chars().count() as f64 * 6.5 + 12.0)
                .unwrap_or(0.0);
            // Title stays centered: grow both sides by the badge slot so it never overlaps.
            let base_w = (title.chars().count() as f64 * 7.5 + 44.0).clamp(92.0, 188.0);
            let w = if badge_w > 0.0 { base_w + 2.0 * (badge_w + 4.0) } else { base_w };
            let (pill_y, pill_h) = Self::pill_origin_and_height();
            let btn = pill_button(
                self.mtm,
                &title,
                NSRect::new(NSPoint::new(x, pill_y), NSSize::new(w, pill_h)),
            );
            style_session_pill(
                &btn,
                selected,
                wb.workbench.ink,
                wb.workbench.ink_muted,
                wb.workbench.surface,
            );
            let close_btn = chrome_button(
                self.mtm,
                "×",
                NSRect::new(NSPoint::new(x + w - 22.0, 6.0), NSSize::new(18.0, 18.0)),
            );
            tint_chrome_button(
                &close_btn,
                if selected {
                    wb.workbench.ink
                } else {
                    wb.workbench.ink_muted
                },
            );
            unsafe {
                btn.setTag((i as isize) + 1);
                close_btn.setTag((i as isize) + 1);
                let _: () = msg_send![&*close_btn, setToolTip: &*NSString::from_str("Close tab")];
                if let Some(target) = self.tab_target {
                    btn.setTarget(Some(&*target));
                    btn.setAction(Some(sel!(termSelectTab:)));
                    close_btn.setTarget(Some(&*target));
                    close_btn.setAction(Some(sel!(termCloseTabAt:)));
                }
                self.tab_bar.addSubview(&btn);
                self.tab_bar.addSubview(&close_btn);
            }
            if let Some(text) = badge_text.as_deref() {
                let tip = subagent_badge_tooltip(subagents);
                let badge = crate::ui::widgets::label(
                    self.mtm,
                    text,
                    NSRect::new(
                        NSPoint::new(x + w - 22.0 - badge_w - 4.0, 7.0),
                        NSSize::new(badge_w, 16.0),
                    ),
                );
                let muted = wb.workbench.ink_muted;
                let fill = crate::ui::theme::Rgb {
                    r: (wb.workbench.surface.r * 0.84 + muted.r * 0.16).clamp(0.0, 1.0),
                    g: (wb.workbench.surface.g * 0.84 + muted.g * 0.16).clamp(0.0, 1.0),
                    b: (wb.workbench.surface.b * 0.84 + muted.b * 0.16).clamp(0.0, 1.0),
                };
                unsafe {
                    badge.setFont(Some(&crate::ui::fonts::ui_font(tokens::font_small())));
                    badge.setAlignment(objc2_app_kit::NSTextAlignment::Center);
                    let _: () = msg_send![&*badge, setToolTip: &*NSString::from_str(&tip)];
                    let _: () = msg_send![&*btn, setToolTip: &*NSString::from_str(&tip)];
                }
                apply_label_ink(&badge, muted);
                paint_pill(badge.as_ref(), fill, 16.0);
                { self.tab_bar.addSubview(&badge) };
            }
            x += w + 6.0;
        }
        // Keep + as a soft pill matching the session strip.
        let quiet = crate::ui::theme::Rgb {
            r: (wb.workbench.surface.r * 0.88 + wb.workbench.ink.r * 0.12).clamp(0.0, 1.0),
            g: (wb.workbench.surface.g * 0.88 + wb.workbench.ink.g * 0.12).clamp(0.0, 1.0),
            b: (wb.workbench.surface.b * 0.88 + wb.workbench.ink.b * 0.12).clamp(0.0, 1.0),
        };
        paint_pill(self.btn_add_tab.as_ref(), quiet, 26.0);
        self.layout_tab_controls();
    }

    fn layout_tab_controls(&self) {
        unsafe {
            let (pill_y, pill_h) = Self::pill_origin_and_height();
            self.btn_add_tab.setFrame(NSRect::new(
                NSPoint::new(8.0, pill_y),
                NSSize::new(28.0, pill_h),
            ));
        }
    }

    pub fn activate_focused(&mut self) {
        if !self.route_visible {
            return;
        }
        let focused = self.state.focused_tab_id.lock().clone();
        let Some(id) = focused else {
            return;
        };
        let cwd = self
            .state
            .tabs
            .lock()
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.cwd.display().to_string())
            .unwrap_or_default();
        let cwd = if cwd.is_empty() || !std::path::Path::new(&cwd).is_dir() {
            home_cwd().display().to_string()
        } else {
            cwd
        };

        self.start_vt_product_pane(&id, &cwd);
        // Keep tree/preview splitters above the term grid.
        self.split_tree.bring_to_front();
        self.split_preview.bring_to_front();
        self.schedule_agent_resume_once(&id);
    }

    /// Reclaim keyboard focus to the active TermView pane.
    pub fn focus_terminal_pane(&self) {
        if !self.route_visible {
            return;
        }
        self.term_view.focus_active();
    }

    /// Forward KeyDown|KeyUp|FlagsChanged to the active TermView while Terminal is front.
    ///
    /// Always consume while a host is armed. Passing through when preview/outline
    /// "holds" firstResponder left keys dead on a read-only `NSTextView` / outline.
    pub fn forward_key_if_needed(&self, event: &objc2_app_kit::NSEvent) -> bool {
        if !self.route_visible {
            return false;
        }
        let Some(window) = self.root.window() else {
            return false;
        };
        if !window.isKeyWindow() {
            return false;
        }
        let ev_ty = event.r#type();
        if !matches!(
            ev_ty,
            NSEventType::KeyDown | NSEventType::KeyUp | NSEventType::FlagsChanged
        ) {
            return false;
        }
        let flags = event.modifierFlags();
        let cmd = flags.contains(objc2_app_kit::NSEventModifierFlags::Command)
            && !flags.contains(objc2_app_kit::NSEventModifierFlags::Control);
        if cmd && matches!(ev_ty, NSEventType::KeyDown) {
            if let Some(fr) = window.firstResponder() {
                let fr_ptr = Retained::as_ptr(&fr) as *const std::ffi::c_void;
                let preview_ptr = Retained::as_ptr(&self.preview) as *const std::ffi::c_void;
                let tree_ptr = self.file_tree.outline_ptr();
                // Keep ⌘C/V/A/X on selectable preview / outline; otherwise menus
                // already filtered most ⌘ chords in the app monitor.
                if fr_ptr == preview_ptr || fr_ptr == tree_ptr {
                    return false;
                }
            }
        }
        if self.term_view.forward_key_event(event) {
            if matches!(ev_ty, NSEventType::KeyDown) {
                Self::note_fr1_key_evidence("termview");
            }
            true
        } else {
            false
        }
    }

    fn note_fr1_key_evidence(path: &str) {
        use std::sync::atomic::{AtomicBool, Ordering};
        static ONCE: AtomicBool = AtomicBool::new(false);
        if ONCE.swap(true, Ordering::Relaxed) {
            return;
        }
        let dir = std::path::PathBuf::from("/tmp/paiku-dev-evidence/fr1-terminal-input");
        let _ = std::fs::create_dir_all(&dir);
        let line = format!(
            "fr1_key_forward path={path} ts={}\n",
            chrono::Utc::now().to_rfc3339()
        );
        let _ = std::fs::write(dir.join("key-forward.txt"), &line);
        eprintln!("paiku fr1 key-forward path={path}");
    }

    /// Queue resume once per tab+session; drained after shell-ready delay (FR3 / PR2).
    pub fn schedule_agent_resume_once(&mut self, tab_id: &str) {
        if !*self.state.auto_resume.lock() {
            return;
        }
        let tab = self
            .state
            .tabs
            .lock()
            .iter()
            .find(|t| t.id == tab_id)
            .cloned();
        let Some(tab) = tab else {
            return;
        };
        let (Some(kind), Some(sid)) = (tab.agent_kind.as_deref(), tab.agent_session_id.as_deref())
        else {
            return;
        };
        let Some(cmd) = resume_command(kind, sid) else {
            return;
        };
        if self
            .state
            .queue_agent_resume(tab_id, sid, &format!("{cmd}\n"))
        {
            crate::app::request_resume_drain();
        }
    }

    /// Inject queued resume commands once each tab's shell is ready (prompt printed and
    /// quiet). Not-ready entries stay queued; tabs without a PTY wait for activation.
    pub fn drain_pending_resumes(&mut self) {
        if !*self.state.auto_resume.lock() {
            // Auto-resume off: only session-picker launches (⌘⇧O) still inject.
            let picker = self.state.picker_resume_tabs.lock().clone();
            self.state
                .pending_resumes
                .lock()
                .retain(|(tab, _)| picker.contains(tab));
            if self.state.pending_resumes.lock().is_empty() {
                return;
            }
        }
        let pending = self.state.take_pending_resumes();
        let mut waiting = Vec::new();
        let mut retry_soon = false;
        for (tab_id, cmd) in pending {
            let ready = match self.pty.shell_ready(&tab_id, RESUME_SHELL_QUIET) {
                None => {
                    let tab_alive = self.state.tabs.lock().iter().any(|t| t.id == tab_id);
                    if tab_alive {
                        waiting.push((tab_id, cmd));
                    }
                    continue;
                }
                Some(ready) => {
                    ready
                        || self
                            .pty
                            .age(&tab_id)
                            .is_some_and(|age| age >= RESUME_SHELL_MAX_WAIT)
                }
            };
            if !ready {
                retry_soon = true;
                waiting.push((tab_id, cmd));
                continue;
            }
            if let Err(err) = self.pty.inject_text(&tab_id, &cmd) {
                eprintln!("paiku agent-resume inject failed tab={tab_id}: {err}");
                waiting.push((tab_id, cmd));
                continue;
            }
            let _ = std::fs::create_dir_all("/tmp/paiku-dev-evidence/agent-restore");
            let _ = std::fs::write(
                "/tmp/paiku-dev-evidence/agent-restore/resume-inject.txt",
                format!("tab={tab_id} cmd={}", cmd.trim()),
            );
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open("/tmp/paiku-dev-evidence/agent-restore/resume-inject.log")
            {
                use std::io::Write as _;
                let _ = writeln!(
                    f,
                    "{} tab={tab_id} cmd={}",
                    chrono::Utc::now().to_rfc3339(),
                    cmd.trim()
                );
            }
            eprintln!("paiku agent-resume inject tab={tab_id} cmd={}", cmd.trim());
            self.state.picker_resume_tabs.lock().remove(&tab_id);
            self.state
                .injected_resumes
                .lock()
                .push((tab_id.clone(), cmd.trim().to_string()));
        }
        if !waiting.is_empty() {
            self.state.pending_resumes.lock().extend(waiting);
            if retry_soon {
                crate::app::request_resume_drain();
            }
        }
    }

    pub fn inject_to_focused(&self, text: &str) {
        // Clone id before any further locks (parking_lot is non-reentrant).
        let Some(id) = self.state.focused_tab_id.lock().clone() else {
            return;
        };
        self.inject_to_tab(&id, text);
    }

    pub fn inject_to_tab(&self, id: &str, text: &str) {
        let _ = self.pty.inject_text(id, text);
    }

    /// Drop stale resume-once marks when a tab's session id changes.
    pub fn note_agent_session_updated(&mut self, tab_id: &str, session_id: &str) {
        self.state.note_resume_session(tab_id, session_id);
    }

    pub fn clear_agent_resume_marks(&mut self) {
        self.state.clear_resume_marks();
    }

    pub fn set_workspace(&mut self, path: PathBuf) {
        *self.state.workspace_cwd.lock() = Some(path.clone());
        let mut prefs = paiku_host::terminal_prefs::load_prefs();
        prefs.workspace_cwd = Some(path.display().to_string());
        let _ = paiku_host::terminal_prefs::save_prefs(&prefs);
        // IMPORTANT: clone then drop the MutexGuard before inject_to_focused.
        // Rust 2021 keeps if-let scrutinee temporaries for the whole block — locking
        // focused_tab_id again inside inject_to_focused deadlocks (parking_lot non-reentrant).
        let focused = self.state.focused_tab_id.lock().clone();
        if let Some(id) = focused {
            if let Some(tab) = self.state.tabs.lock().iter_mut().find(|t| t.id == id) {
                tab.cwd = path.clone();
            }
            let quoted = path.display().to_string().replace('\'', "'\\''");
            self.inject_to_focused(&format!("cd '{quoted}'\n"));
        }
        self.clear_preview_tabs();
        self.sync_preview_session();
        self.file_tree.clear_selection();
        // Open folder → show the NSOutlineView tree immediately.
        *self.state.tree_open.lock() = true;
        self.reload_tree();
        self.relayout();
        self.state.save_session();
        self.set_status("");
    }

    pub fn clear_workspace(&mut self) {
        *self.state.workspace_cwd.lock() = None;
        let mut prefs = paiku_host::terminal_prefs::load_prefs();
        prefs.workspace_cwd = None;
        let _ = paiku_host::terminal_prefs::save_prefs(&prefs);
        self.clear_preview_tabs();
        self.sync_preview_session();
        self.file_tree.reload(None);
        self.relayout();
        self.state.save_session();
        self.set_status("");
    }

    pub fn toggle_tree(&mut self) {
        self.toggle_explorer_collapse();
    }

    pub fn toggle_explorer_collapse(&mut self) {
        self.explorer_collapsed = !self.explorer_collapsed;
        if !self.explorer_collapsed {
            self.reload_tree();
        }
        self.relayout();
    }

    /// Close the active preview tab; last close restores no-preview layout.
    pub fn close_preview(&mut self) {
        let Some(active) = self.selected_rel.clone() else {
            self.clear_preview_tabs();
            self.file_tree.clear_selection();
            self.sync_preview_session();
            self.relayout();
            return;
        };
        self.close_preview_path(&active);
    }

    pub fn close_preview_at(&mut self, one_based: usize) {
        if one_based == 0 {
            return;
        }
        let Some(path) = self.open_previews.get(one_based - 1).cloned() else {
            return;
        };
        self.close_preview_path(&path);
    }

    fn close_preview_path(&mut self, target: &str) {
        let Some(idx) = self.open_previews.iter().position(|p| p == target) else {
            return;
        };
        self.open_previews.remove(idx);
        if self.open_previews.is_empty() {
            self.clear_preview_tabs();
            self.file_tree.clear_selection();
            self.sync_preview_session();
            self.relayout();
            return;
        }
        if self.selected_rel.as_deref() == Some(target) {
            let next = self
                .open_previews
                .get(idx.saturating_sub(1))
                .or_else(|| self.open_previews.first())
                .cloned()
                .unwrap();
            self.selected_rel = Some(next.clone());
            self.preview_file(&next);
            let _ = self.file_tree.reveal_relative_path(&next);
        }
        self.rebuild_preview_tabs();
        self.sync_preview_session();
        self.relayout();
    }

    fn clear_preview_tabs(&mut self) {
        self.open_previews.clear();
        self.selected_rel = None;
        preview_text::set_plain_preview(&self.preview, "");
        unsafe {
            let subviews = self.preview_tab_bar.subviews();
            for v in subviews.iter() {
                v.removeFromSuperview();
            }
        }
    }

    fn sync_preview_session(&self) {
        *self.state.open_previews.lock() = self.open_previews.clone();
        *self.state.active_preview.lock() = self.selected_rel.clone();
        self.state.save_session();
    }

    pub fn reload_tree(&mut self) {
        let root = self.state.workspace_cwd.lock().clone();
        self.file_tree.reload(root.as_deref());
    }

    fn selected_tree_path(&self) -> Option<String> {
        self.selected_rel.clone()
    }

    /// Outline selection → add/focus preview tab (FR4).
    pub fn handle_outline_selection(&mut self) {
        let Some((path, is_dir)) = self.file_tree.take_pending_selection() else {
            return;
        };
        if is_dir {
            return;
        }
        self.open_or_focus_preview(&path);
    }

    pub fn open_selected_file(&mut self) {
        if let Some(rel) = self.selected_rel.clone() {
            self.open_or_focus_preview(&rel);
        }
    }

    /// Open path in preview tabs (no duplicate); focus existing tab if already open.
    pub fn open_or_focus_preview(&mut self, relative: &str) {
        let rel = relative.replace('\\', "/");
        if let Some(idx) = self.open_previews.iter().position(|p| p == &rel) {
            self.selected_rel = Some(rel.clone());
            let _ = idx;
        } else {
            self.open_previews.push(rel.clone());
            self.selected_rel = Some(rel.clone());
        }
        self.preview_file(&rel);
        // FR4: reveal/select in outline (non-fatal). Quiet so selection doesn't re-enter.
        let _ = self.file_tree.reveal_relative_path(&rel);
        self.rebuild_preview_tabs();
        self.sync_preview_session();
        self.relayout();
        // FR1: preview is read-only — keep keyboard on the terminal host so typing
        // after tree/⌘P open still reaches Ghostty/TermView (outline would otherwise
        // remain firstResponder and swallow keys).
        self.focus_terminal_pane();
    }

    /// Ordered open preview paths (dev/QA evidence).
    pub fn open_preview_paths(&self) -> Vec<String> {
        self.open_previews.clone()
    }

    pub fn active_preview_path(&self) -> Option<String> {
        self.selected_rel.clone()
    }

    /// Layout breadcrumbs for smoke/QA (hidden + frames).
    pub fn preview_layout_debug(&self) -> String {
        unsafe {
            let scroll_hidden = self.preview_scroll.isHidden();
            let tabs_hidden = self.preview_tab_bar.isHidden();
            let sf = self.preview_scroll.frame();
            let tf = self.preview_tab_bar.frame();
            let pf = self.panes.frame();
            let tab_btns = self.preview_tab_bar.subviews().len();
            format!(
                "open={} active={:?} scroll_hidden={} tabs_hidden={} tab_btns={} scroll=({:.0},{:.0},{:.0}x{:.0}) tabs=({:.0},{:.0},{:.0}x{:.0}) panes=({:.0},{:.0},{:.0}x{:.0})",
                self.open_previews.len(),
                self.selected_rel,
                scroll_hidden,
                tabs_hidden,
                tab_btns,
                sf.origin.x,
                sf.origin.y,
                sf.size.width,
                sf.size.height,
                tf.origin.x,
                tf.origin.y,
                tf.size.width,
                tf.size.height,
                pf.origin.x,
                pf.origin.y,
                pf.size.width,
                pf.size.height,
            )
        }
    }

    pub fn focus_preview_tab_at(&mut self, one_based: usize) {
        if one_based == 0 {
            return;
        }
        let Some(path) = self.open_previews.get(one_based - 1).cloned() else {
            return;
        };
        self.selected_rel = Some(path.clone());
        self.preview_file(&path);
        let _ = self.file_tree.reveal_relative_path(&path);
        self.rebuild_preview_tabs();
        self.sync_preview_session();
        self.relayout();
    }

    fn rebuild_preview_tabs(&mut self) {
        unsafe {
            let subviews = self.preview_tab_bar.subviews();
            let mut to_remove = Vec::new();
            for v in subviews.iter() {
                to_remove.push(v);
            }
            for v in to_remove {
                v.removeFromSuperview();
            }
        }
        let active = self.selected_rel.clone();
        let prefs = terminal_prefs::load_prefs();
        let wb = crate::ui::theme::get_preset(&prefs.workbench_theme_id);
        let mut x = 6.0;
        let w = tokens::PREVIEW_TAB_W;
        let close_w = tokens::PREVIEW_TAB_CLOSE_W;
        for (i, path) in self.open_previews.iter().enumerate() {
            let base = path.rsplit('/').next().unwrap_or(path);
            let selected = Some(path) == active.as_ref();
            // Reserve trailing × column so the title never paints under the close control.
            let title_max_chars = ((w - close_w - 16.0) / 7.2).floor().max(4.0) as usize;
            let label = truncate_ellipsis(base, title_max_chars);
            let (pill_y, pill_h) = Self::pill_origin_and_height();
            let btn = pill_button(
                self.mtm,
                &label,
                NSRect::new(NSPoint::new(x, pill_y), NSSize::new(w, pill_h)),
            );
            style_session_pill(
                &btn,
                selected,
                wb.workbench.ink,
                wb.workbench.ink_muted,
                wb.workbench.surface,
            );
            let close_btn = chrome_button(
                self.mtm,
                "×",
                NSRect::new(
                    NSPoint::new(x + w - close_w - 3.0, 6.0),
                    NSSize::new(close_w, 18.0),
                ),
            );
            tint_chrome_button(
                &close_btn,
                if selected {
                    wb.workbench.ink
                } else {
                    wb.workbench.ink_muted
                },
            );
            unsafe {
                btn.setTag((i as isize) + 1);
                close_btn.setTag((i as isize) + 1);
                let tip = if base != label.as_str() {
                    format!("{base}\n{path}")
                } else {
                    path.clone()
                };
                let _: () = msg_send![&*btn, setToolTip: &*NSString::from_str(&tip)];
                let _: () = msg_send![&*close_btn, setToolTip: &*NSString::from_str("Close preview tab")];
                if let Some(target) = self.tab_target {
                    btn.setTarget(Some(&*target));
                    btn.setAction(Some(sel!(termSelectPreviewTab:)));
                    close_btn.setTarget(Some(&*target));
                    close_btn.setAction(Some(sel!(termClosePreviewAt:)));
                }
                self.preview_tab_bar.addSubview(&btn);
                self.preview_tab_bar.addSubview(&close_btn);
            }
            x += w + 4.0;
        }
    }

    pub fn preview_file(&self, relative: &str) {
        let Some(root) = self.state.workspace_cwd.lock().clone() else {
            return;
        };
        match workspace_fs::read_file(&root, relative) {
            Ok(workspace_fs::FileContent::Text { content, .. }) => {
                let abs = std::path::Path::new(&root).join(relative);
                preview_text::set_text_file_preview(
                    &self.preview,
                    &abs.to_string_lossy(),
                    &content,
                );
            }
            Ok(_) => preview_text::set_plain_preview(
                &self.preview,
                "(binary or unsupported file)",
            ),
            Err(err) => {
                preview_text::set_plain_preview(&self.preview, &format!("Error: {err}"))
            }
        }
    }

    /// Plain string currently shown in the Terminal preview (includes `N │` gutter).
    pub fn term_view(&self) -> &TermViewHost {
        &self.term_view
    }

    pub fn preview_text_dump(&self) -> String {
        self.preview.string().to_string()
    }

    pub fn current_tree_frac(&self) -> f64 {
        self.tree_frac
    }

    pub fn current_preview_frac(&self) -> f64 {
        self.preview_frac_of_rest
    }

    /// Measured explorer column width after last relayout (FR1 evidence).
    pub fn tree_width(&self) -> f64 {
        unsafe { self.file_tree.scroll.frame().size.width }
    }

    /// Class name of the view that wins AppKit hit-testing at the tree splitter center
    /// (content-view coordinates). Used to prove Ghostty host does not steal FR1 hits.
    pub fn hit_test_tree_splitter_class(&self) -> String {
        unsafe {
            let split = self.split_tree.ns();
            let Some(window) = split.window() else {
                return "no_window".into();
            };
            let Some(content) = window.contentView() else {
                return "no_content".into();
            };
            let local = split.bounds();
            let mid = NSPoint::new(
                local.origin.x + local.size.width * 0.5,
                local.origin.y + local.size.height * 0.5,
            );
            let in_content = split.convertPoint_toView(mid, Some(&content));
            let hit: *mut NSView = msg_send![&*content, hitTest: in_content];
            if hit.is_null() {
                return "null".into();
            }
            let hit_view = &*hit;
            let cls: Retained<objc2_foundation::NSString> = msg_send![hit_view, className];
            cls.to_string()
        }
    }

    /// Cocoa screen midpoint of the tree splitter (for CGEvent HID evidence).
    pub fn tree_splitter_screen_mid(&self) -> Option<(f64, f64)> {
        self.split_tree.mid_point_on_screen()
    }

    pub fn preview_splitter_screen_mid(&self) -> Option<(f64, f64)> {
        self.split_preview.mid_point_on_screen()
    }

    pub fn tree_splitter_view(&self) -> &NSView {
        self.split_tree.ns()
    }

    pub fn preview_splitter_view(&self) -> &NSView {
        self.split_preview.ns()
    }

    /// Keep content-hosted handles above Ghostty after async surface churn.
    pub fn raise_splitters_now(&self) {
        self.split_tree.bring_to_front();
        self.split_preview.bring_to_front();
    }

    pub fn preview_width(&self) -> f64 {
        unsafe { self.preview_scroll.frame().size.width }
    }

    pub fn panes_width(&self) -> f64 {
        unsafe { self.panes.frame().size.width }
    }

    /// Open an absolute workspace file into the preview tab strip (dev smoke / tests).
    pub fn open_preview_abs(&mut self, abs: &std::path::Path) {
        let Some(root) = self.state.workspace_cwd.lock().clone() else {
            return;
        };
        let Ok(rel) = abs.strip_prefix(&root) else {
            return;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        if abs.is_file() {
            self.open_or_focus_preview(&rel);
        }
    }

    pub fn copy_selected_path(&self, absolute: bool) {
        let Some((rel, _)) = self
            .file_tree
            .context_target()
            .or_else(|| self.selected_rel.clone().map(|r| (r, false)))
        else {
            return;
        };
        let text = if absolute {
            let Some(root) = self.state.workspace_cwd.lock().clone() else {
                return;
            };
            root.join(&rel).display().to_string()
        } else {
            rel
        };
        let _ = clipboard::write_text(text);
    }

    pub fn reveal_selected(&self) {
        let Some((rel, _)) = self
            .file_tree
            .context_target()
            .or_else(|| self.selected_rel.clone().map(|r| (r, false)))
        else {
            return;
        };
        let Some(root) = self.state.workspace_cwd.lock().clone() else {
            return;
        };
        let path = root.join(rel);
        let _ = std::process::Command::new("open")
            .args(["-R", &path.display().to_string()])
            .status();
    }

    pub fn tree_add_to_terminal(&self) {
        let Some((rel, is_dir)) = self.file_tree.context_target() else {
            return;
        };
        let Some(root) = self.state.workspace_cwd.lock().clone() else {
            return;
        };
        if is_dir {
            let abs = root.join(&rel);
            self.inject_to_focused(&format!("cd {}\n", shell_single_quote(&abs.display().to_string())));
        } else {
            self.inject_to_focused(&format!(" {rel} "));
        }
    }

    /// True when the tree context target is an HTML/Markdown file.
    pub fn tree_browser_openable(&self) -> bool {
        self.file_tree
            .context_target()
            .is_some_and(|(rel, is_dir)| !is_dir && is_browser_openable_path(&rel))
    }

    pub fn preview_browser_openable(&self) -> bool {
        self.selected_rel
            .as_ref()
            .is_some_and(|p| is_browser_openable_path(p))
    }

    /// Open tree context file in the user's default browser / OS handler.
    pub fn tree_open_in_browser(&self) -> Result<(), String> {
        let (rel, is_dir) = self
            .file_tree
            .context_target()
            .ok_or_else(|| "No file selected".to_string())?;
        if is_dir {
            return Err("Folders cannot be opened in a browser".into());
        }
        if !is_browser_openable_path(&rel) {
            return Err("Only HTML and Markdown files can be opened in a browser".into());
        }
        let root = self
            .state
            .workspace_cwd
            .lock()
            .clone()
            .ok_or_else(|| "No workspace folder".to_string())?;
        let abs = confine_under(&root, &rel)?;
        if !abs.is_file() {
            return Err(format!("File not found: {}", abs.display()));
        }
        open_path_default(&abs)
    }

    pub fn preview_open_in_browser(&self) -> Result<(), String> {
        let rel = self
            .selected_rel
            .clone()
            .ok_or_else(|| "No preview file".to_string())?;
        if !is_browser_openable_path(&rel) {
            return Err("Only HTML and Markdown files can be opened in a browser".into());
        }
        let root = self
            .state
            .workspace_cwd
            .lock()
            .clone()
            .ok_or_else(|| "No workspace folder".to_string())?;
        let abs = confine_under(&root, &rel)?;
        if !abs.is_file() {
            return Err(format!("File not found: {}", abs.display()));
        }
        open_path_default(&abs)
    }

    /// Rename outline target; returns Err for UI alert.
    pub fn tree_rename(&mut self, new_name: &str) -> Result<(), String> {
        let (rel, _) = self
            .file_tree
            .context_target()
            .ok_or_else(|| "No file selected".to_string())?;
        let root = self
            .state
            .workspace_cwd
            .lock()
            .clone()
            .ok_or_else(|| "No workspace folder".to_string())?;
        let new_name = new_name.trim();
        if new_name.is_empty() || new_name.contains('/') || new_name.contains('\\') || new_name == "." || new_name == ".." {
            return Err("Invalid name".into());
        }
        let from = confine_under(&root, &rel)?;
        let parent = from
            .parent()
            .ok_or_else(|| "No parent directory".to_string())?
            .to_path_buf();
        let to = parent.join(new_name);
        if to.exists() {
            return Err(format!("{} already exists", new_name));
        }
        std::fs::rename(&from, &to).map_err(|e| e.to_string())?;
        // Update open preview paths if needed.
        let new_rel = to
            .strip_prefix(&root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| new_name.to_string());
        for p in self.open_previews.iter_mut() {
            if p == &rel {
                *p = new_rel.clone();
            } else if let Some(rest) = p.strip_prefix(&(rel.clone() + "/")) {
                *p = format!("{new_rel}/{rest}");
            }
        }
        if self.selected_rel.as_deref() == Some(rel.as_str()) {
            self.selected_rel = Some(new_rel.clone());
        }
        self.reload_tree();
        self.rebuild_preview_tabs();
        self.sync_preview_session();
        Ok(())
    }

    pub fn tree_delete(&mut self) -> Result<(), String> {
        let (rel, is_dir) = self
            .file_tree
            .context_target()
            .ok_or_else(|| "No file selected".to_string())?;
        let root = self
            .state
            .workspace_cwd
            .lock()
            .clone()
            .ok_or_else(|| "No workspace folder".to_string())?;
        let path = confine_under(&root, &rel)?;
        if is_dir {
            std::fs::remove_dir_all(&path).map_err(|e| e.to_string())?;
        } else {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        self.open_previews
            .retain(|p| p != &rel && !p.starts_with(&(rel.clone() + "/")));
        if self
            .selected_rel
            .as_ref()
            .is_some_and(|s| s == &rel || s.starts_with(&(rel.clone() + "/")))
        {
            self.selected_rel = self.open_previews.last().cloned();
            if let Some(next) = self.selected_rel.clone() {
                self.preview_file(&next);
            } else {
                preview_text::set_plain_preview(&self.preview, "");
            }
        }
        self.reload_tree();
        self.rebuild_preview_tabs();
        self.sync_preview_session();
        self.relayout();
        Ok(())
    }

    fn line_ref_from_preview(&self) -> Option<String> {
        let rel = self.selected_rel.clone()?;
        let text = self.preview.string().to_string();
        let range = self.preview.selectedRange();
        if range.length == 0 {
            return Some(rel);
        }
        let start = range.location as usize;
        let end = (range.location + range.length) as usize;
        let before = text.get(..start.min(text.len())).unwrap_or("");
        let selected = text.get(start.min(text.len())..end.min(text.len())).unwrap_or("");
        let start_line = before.chars().filter(|c| *c == '\n').count() + 1;
        let extra = selected.chars().filter(|c| *c == '\n').count();
        let end_line = start_line + extra;
        if end_line > start_line {
            Some(format!("{rel}:{start_line}-{end_line}"))
        } else {
            Some(format!("{rel}:{start_line}"))
        }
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

    /// FR5: reopen persisted preview paths (skip missing); restore active when possible.
    pub fn restore_preview_tabs_from_state(&mut self) {
        let paths = self.state.open_previews.lock().clone();
        let active = self.state.active_preview.lock().clone();
        self.clear_preview_tabs();
        if paths.is_empty() {
            self.file_tree.clear_selection();
            return;
        }
        let Some(root) = self.state.workspace_cwd.lock().clone() else {
            *self.state.open_previews.lock() = Vec::new();
            *self.state.active_preview.lock() = None;
            return;
        };
        let mut restored = Vec::new();
        for rel in paths {
            let abs = root.join(&rel);
            if abs.is_file() {
                restored.push(rel);
            }
        }
        if restored.is_empty() {
            *self.state.open_previews.lock() = Vec::new();
            *self.state.active_preview.lock() = None;
            self.file_tree.clear_selection();
            return;
        }
        let focus = active
            .filter(|a| restored.iter().any(|p| p == a))
            .or_else(|| restored.last().cloned());
        self.open_previews = restored;
        if let Some(rel) = focus {
            self.selected_rel = Some(rel.clone());
            self.preview_file(&rel);
            let _ = self.file_tree.reveal_relative_path(&rel);
        }
        self.rebuild_preview_tabs();
        *self.state.open_previews.lock() = self.open_previews.clone();
        *self.state.active_preview.lock() = self.selected_rel.clone();
    }
}

/// Subagent badge capsule text (`⚙ 2`); `None` at 0 (badge hidden).
pub fn subagent_badge_text(count: usize) -> Option<String> {
    (count > 0).then(|| format!("⚙ {count}"))
}

/// Badge tooltip: `N Claude subagents running` (singular for 1).
pub fn subagent_badge_tooltip(count: usize) -> String {
    if count == 1 {
        "1 Claude subagent running".into()
    } else {
        format!("{count} Claude subagents running")
    }
}

/// Extensions that may be opened with the OS default browser / handler.
pub fn is_browser_openable_path(path: &str) -> bool {
    let ext = path
        .rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "html" | "htm" | "md" | "markdown" | "mdx"
    )
}

fn open_path_default(path: &std::path::Path) -> Result<(), String> {
    std::process::Command::new("open")
        .arg(path)
        .status()
        .map_err(|e| e.to_string())
        .and_then(|st| {
            if st.success() {
                Ok(())
            } else {
                Err(format!("open failed with status {st}"))
            }
        })
}

fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn confine_under(root: &std::path::Path, rel: &str) -> Result<std::path::PathBuf, String> {
    let rel = rel.replace('\\', "/");
    if rel.is_empty()
        || rel.starts_with('/')
        || rel.split('/').any(|p| p.is_empty() || p == "." || p == "..")
    {
        return Err("Invalid path".into());
    }
    let joined = root.join(&rel);
    let root_c = root
        .canonicalize()
        .unwrap_or_else(|_| root.to_path_buf());
    let joined_c = joined
        .canonicalize()
        .unwrap_or_else(|_| joined.clone());
    if !joined_c.starts_with(&root_c) {
        return Err("Path escapes workspace".into());
    }
    Ok(joined)
}

fn truncate_ellipsis(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if max_chars == 0 {
        return String::new();
    }
    if count <= max_chars {
        return s.to_string();
    }
    let keep = max_chars.saturating_sub(1).max(1);
    let mut out: String = s.chars().take(keep).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::{is_browser_openable_path, subagent_badge_text, subagent_badge_tooltip, truncate_ellipsis};

    #[test]
    fn subagent_badge_hidden_at_zero_and_counts_otherwise() {
        assert_eq!(subagent_badge_text(0), None);
        assert_eq!(subagent_badge_text(2).as_deref(), Some("⚙ 2"));
        assert_eq!(subagent_badge_tooltip(2), "2 Claude subagents running");
        assert_eq!(subagent_badge_tooltip(1), "1 Claude subagent running");
    }

    #[test]
    fn browser_openable_extensions() {
        assert!(is_browser_openable_path("docs/index.HTML"));
        assert!(is_browser_openable_path("readme.md"));
        assert!(is_browser_openable_path("x.markdown"));
        assert!(is_browser_openable_path("a/b/c.mdx"));
        assert!(!is_browser_openable_path("src/main.rs"));
        assert!(!is_browser_openable_path("folder"));
        assert!(!is_browser_openable_path("notes.txt"));
    }

    #[test]
    fn terminal_chrome_has_no_engine_brand_status() {
        let src = include_str!("terminal.rs");
        let brand_status = ["set_", "status(\"libghostty"].concat();
        assert!(!src.contains(&brand_status));
        let brand_ident = ["is_", "engine"].concat();
        assert!(!src.contains(&brand_ident));
    }

    #[test]
    fn preview_pill_label_truncates_without_exceeding_budget() {
        assert_eq!(truncate_ellipsis("short.rs", 20), "short.rs");
        let long = "very-long-file-name-that-overlaps.rs";
        let t = truncate_ellipsis(long, 12);
        assert!(t.ends_with('…'));
        assert!(t.chars().count() <= 12);
        assert_ne!(t, long);
    }
}
