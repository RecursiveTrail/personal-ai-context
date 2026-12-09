//! Terminal surface: parity chrome (toolbar + tabs), tree/preview, Ghostty panes.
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
use uuid::Uuid;

#[cfg(ghostty_kit)]
use crate::ghostty_pane::{self, GhosttyPanes};

pub struct TerminalController {
    pub root: Retained<NSView>,
    panes: Retained<NSView>,
    file_tree: FileTreePanel,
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
    /// True once we permanently fell back to TermView for this process (real failure / env).
    pty_fallback: bool,
    #[cfg(ghostty_kit)]
    ghostty: Arc<GhosttyPanes>,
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
    /// False while Shelves/Skills/MCP is frontmost — Ghostty lives on the window
    /// content view, so layout/activate must not unhide it over those routes.
    route_visible: bool,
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
        let pty_fallback = !Self::ghostty_metal_experimental_enabled();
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
            pty_fallback,
            #[cfg(ghostty_kit)]
            ghostty: Arc::new(GhosttyPanes::new()),
            tree_frac,
            preview_frac_of_rest,
            explorer_collapsed: false,
            selected_rel: None,
            open_previews: Vec::new(),
            route_visible: true,
            mtm,
            tab_target: None,
        };
        // Layout panes first; Ghostty create is deferred until the view is windowed
        // (activate again after makeKeyAndOrderFront).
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
        #[cfg(ghostty_kit)]
        if self.use_ghostty_metal() {
            self.ghostty.apply_theme_colors(
                &term_bg,
                &term_fg,
                &term_cursor,
                term_dark,
            );
        }
        // Product Vt/TermView pane visibly tracks theme Save.
        self.term_view.apply_theme(&term_bg, &term_fg, &term_cursor);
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

            self.preview_menu.addItem(&NSMenuItem::separatorItem(mtm));

            let close = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str("Close Preview"),
                Some(sel!(termClosePreview:)),
                &NSString::from_str(""),
            );
            close.setTarget(Some(target));
            self.preview_menu.addItem(&close);

            self.preview.setMenu(Some(&self.preview_menu));
        }
    }

    pub fn view(&self) -> &NSView {
        &self.root
    }

    /// Ghostty hosts live on the window content view (Metal nest workaround) — hide/show
    /// them with the Terminal route so they do not cover Shelves/Skills/MCP.
    pub fn set_route_visible(&mut self, visible: bool) {
        self.route_visible = visible;
        if !visible {
            #[cfg(ghostty_kit)]
            {
                self.ghostty.hide_all();
            }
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
        let tab_h = tokens::TAB_H;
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
            let tree_header_h = tokens::TAB_H;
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
                tokens::TAB_H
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
        #[cfg(ghostty_kit)]
        {
            if self.route_visible && self.use_ghostty_metal() {
                self.ghostty.layout_active(&self.panes);
            } else {
                // Default product path (FR6) and non-Terminal routes never show Ghostty Metal hosts.
                self.ghostty.hide_all();
            }
        }
        if self.route_visible && (!self.use_ghostty_metal() || self.term_view.is_visible()) {
            self.term_view.layout(&self.panes);
        }
        // After Ghostty re-attaches on content view, raise splitters above it.
        self.sync_splitters_above_ghostty(tree_split_local, preview_split_local, has_preview);
        self.refresh_workspace_label();
        self.refresh_status_visibility();
    }

    /// Reparent Terminal splitters onto the window content view (above Ghostty).
    fn sync_splitters_above_ghostty(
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

    fn refresh_status_visibility(&self) {
        let text = self.status.stringValue().to_string();
        let show = !text.is_empty();
        unsafe {
            self.status.setHidden(!show);
            if show {
                let pf = self.panes.frame();
                let is_engine = text == "libghostty-vt + AppKit";
                if is_engine {
                    self.status
                        .setFont(Some(&NSFont::systemFontOfSize(tokens::FONT_SMALL)));
                    let muted = crate::ui::theme::Rgb {
                        r: 0.56,
                        g: 0.60,
                        b: 0.66,
                    };
                    apply_label_ink(&self.status, muted);
                    let w = 156.0_f64.min((pf.size.width - 16.0).max(40.0));
                    self.status.setFrame(NSRect::new(
                        NSPoint::new(pf.origin.x + (pf.size.width - w - 10.0).max(8.0), 4.0),
                        NSSize::new(w, 16.0),
                    ));
                } else {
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
    }

    /// FR6: Ghostty Metal surface (`ghostty_surface_*`) is OFF by default.
    /// Set `PAIKU_GHOSTTY=1` explicitly for experimental Metal surface mode.
    fn ghostty_metal_experimental_enabled() -> bool {
        parse_experimental_ghostty_flag(std::env::var("PAIKU_GHOSTTY").ok().as_deref())
    }

    fn use_ghostty_metal(&self) -> bool {
        #[cfg(ghostty_kit)]
        {
            Self::ghostty_metal_experimental_enabled() && !self.pty_fallback
        }
        #[cfg(not(ghostty_kit))]
        {
            false
        }
    }

    fn start_vt_product_pane(&mut self, id: &str, cwd: &str) {
        #[cfg(ghostty_kit)]
        {
            self.ghostty.hide_all();
        }
        let path = PathBuf::from(cwd);
        if let Err(err) = self.pty.create(id, path.as_path()) {
            eprintln!("pty create failed ({err}); engine=libghostty-vt + AppKit");
            self.set_status(&format!("Terminal fallback failed: {err}"));
            paint_term(&self.panes);
            return;
        }
        self.term_view.show_in_parent(&self.panes, id);
        eprintln!("Terminal engine: libghostty-vt + AppKit (session={id})");
        self.set_status("libghostty-vt + AppKit");
        let prefs = terminal_prefs::load_prefs();
        let (term_bg, term_fg, term_cursor, _) = effective_terminal_colors(&prefs.theme);
        self.term_view.apply_theme(&term_bg, &term_fg, &term_cursor);
    }

    fn start_pty_fallback(&mut self, id: &str, cwd: &str, reason: &str) {
        self.pty_fallback = true;
        eprintln!("Terminal TermView+PTY fallback ({reason})");
        #[cfg(ghostty_kit)]
        {
            self.ghostty.hide_all();
        }
        let path = PathBuf::from(cwd);
        if let Err(err) = self.pty.create(id, path.as_path()) {
            eprintln!("pty create failed ({err}); reason={reason}");
            self.set_status(&format!("Terminal fallback failed: {err}"));
            paint_term(&self.panes);
            return;
        }
        self.term_view.show_in_parent(&self.panes, id);
        let short = if reason.len() > 120 {
            format!("{}…", &reason[..117])
        } else {
            reason.to_string()
        };
        self.set_status(&format!("Terminal fallback: {short}"));
        // Apply current terminal theme colors (dark TERM for paiku-soft default).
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
        self.activate_focused();
        self.state.save_session();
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
        #[cfg(ghostty_kit)]
        {
            self.ghostty.remove(id);
        }
        self.term_view.remove(id);
        self.pty.close(id);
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
            let w = (title.len() as f64 * 7.5 + 44.0).clamp(92.0, 188.0);
            let btn = pill_button(
                self.mtm,
                &title,
                NSRect::new(NSPoint::new(x, 3.0), NSSize::new(w, 24.0)),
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
            self.btn_add_tab
                .setFrame(NSRect::new(NSPoint::new(8.0, 2.0), NSSize::new(28.0, 26.0)));
        }
    }

    pub fn activate_focused(&mut self) {
        if !self.route_visible {
            #[cfg(ghostty_kit)]
            {
                self.ghostty.hide_all();
            }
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

        #[cfg(ghostty_kit)]
        if self.use_ghostty_metal() {
            match self.ghostty.show_in_parent(self.mtm, &id, &self.panes, &cwd) {
                Ok(()) => {
                    self.term_view.hide();
                    self.set_status("");
                }
                Err(err) if ghostty_pane::is_deferred_ghostty_error(&err) => {
                    // Not windowed / zero-size yet — retry after layout + orderFront.
                    eprintln!("ghostty deferred ({err})");
                }
                Err(err) => {
                    eprintln!("ghostty show failed ({err}); PTY fallback");
                    self.start_pty_fallback(&id, &cwd, &err);
                }
            }
        } else {
            self.start_vt_product_pane(&id, &cwd);
        }
        #[cfg(not(ghostty_kit))]
        {
            self.start_vt_product_pane(&id, &cwd);
        }
        // show_in_parent / layout_active re-adds Ghostty on content — keep handles above.
        self.split_tree.bring_to_front();
        self.split_preview.bring_to_front();
        self.schedule_agent_resume_once(&id);
    }

    /// Reclaim keyboard focus to the active terminal surface (Vt/TermView default or experimental Ghostty).
    pub fn focus_terminal_pane(&self) {
        if !self.route_visible {
            return;
        }
        #[cfg(ghostty_kit)]
        if self.use_ghostty_metal() {
            self.ghostty.focus_active();
            return;
        }
        self.term_view.focus_active();
    }

    /// Forward KeyDown|KeyUp|FlagsChanged to the active terminal pane while
    /// Terminal is front.
    ///
    /// Desktop Ghostty lesson: always consume while a host is armed. Passing
    /// through when preview/outline "holds" firstResponder left keys dead on a
    /// read-only `NSTextView` / outline (the FR1 P0). One path via the local
    /// monitor — host `keyDown:`/`keyUp:`/`flagsChanged:` no-op while the
    /// monitor is mid-forward (would double-fire printables).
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
        #[cfg(ghostty_kit)]
        if self.use_ghostty_metal() {
            if ghostty_pane::with_key_monitor_forward(|| self.ghostty.forward_key_event(event)) {
                if matches!(ev_ty, NSEventType::KeyDown) {
                    Self::note_fr1_key_evidence("ghostty");
                }
                return true;
            }
        }
        #[cfg(ghostty_kit)]
        let tv_ok =
            ghostty_pane::with_key_monitor_forward(|| self.term_view.forward_key_event(event));
        #[cfg(not(ghostty_kit))]
        let tv_ok = self.term_view.forward_key_event(event);
        if tv_ok {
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

    /// Inject any queued resume commands (main thread; after shell ready).
    pub fn drain_pending_resumes(&mut self) {
        if !*self.state.auto_resume.lock() {
            self.state.pending_resumes.lock().clear();
            return;
        }
        let pending = self.state.take_pending_resumes();
        for (tab_id, cmd) in pending {
            self.inject_to_tab(&tab_id, &cmd);
            let _ = std::fs::create_dir_all("/tmp/paiku-dev-evidence/agent-restore");
            let _ = std::fs::write(
                "/tmp/paiku-dev-evidence/agent-restore/resume-inject.txt",
                format!("tab={tab_id} cmd={}", cmd.trim()),
            );
            eprintln!("paiku agent-resume inject tab={tab_id} cmd={}", cmd.trim());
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
        #[cfg(ghostty_kit)]
        if self.use_ghostty_metal() && self.ghostty.inject_text(id, text) {
            return;
        }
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
        for (i, path) in self.open_previews.iter().enumerate() {
            let base = path.rsplit('/').next().unwrap_or(path);
            let selected = Some(path) == active.as_ref();
            let w = (base.len() as f64 * 7.2 + 40.0).clamp(76.0, 168.0);
            let btn = pill_button(
                self.mtm,
                base,
                NSRect::new(NSPoint::new(x, 3.0), NSSize::new(w, 24.0)),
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
                NSRect::new(NSPoint::new(x + w - 21.0, 6.0), NSSize::new(18.0, 18.0)),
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
        let lower = relative.to_ascii_lowercase();
        let is_md = lower.ends_with(".md") || lower.ends_with(".markdown") || lower.ends_with(".mdx");
        match workspace_fs::read_file(&root, relative) {
            Ok(workspace_fs::FileContent::Text { content, .. }) => {
                if is_md {
                    preview_text::set_markdown_preview(&self.preview, &content);
                } else {
                    preview_text::set_code_preview(&self.preview, relative, &content);
                }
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
        let Some(rel) = self.selected_tree_path() else {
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
        let Some(rel) = self.selected_tree_path() else {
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

    /// Refresh Terminal chrome after `AppState.apply_restored_session`.
    pub fn rebuild_after_session_restore(&mut self) {
        *self.state.tree_open.lock() = true;
        self.explorer_collapsed = false;
        // Allow FR3 resume again after manual ⌘⇧O (FR4).
        self.state.clear_resume_marks();
        if self.state.tabs.lock().is_empty() {
            self.ensure_initial_tab();
            return;
        }
        self.rebuild_tabs();
        self.reload_tree();
        self.activate_focused();
        self.restore_preview_tabs_from_state();
        self.relayout();
        self.set_status("");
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

    pub fn restore_previous_session(&mut self) {
        let Some(prev) = paiku_host::session::load_previous_session() else {
            self.set_status("No previous session.");
            return;
        };
        if !paiku_host::session::session_is_restorable(&prev) {
            self.set_status("No previous session.");
            return;
        }
        self.state.apply_restored_session(&prev);
        self.rebuild_after_session_restore();
    }
}

fn parse_experimental_ghostty_flag(val: Option<&str>) -> bool {
    matches!(val, Some("1" | "true" | "TRUE" | "on" | "ON"))
}

#[cfg(test)]
mod tests {
    use super::parse_experimental_ghostty_flag;

    #[test]
    fn fr6_ghostty_metal_surface_off_by_default() {
        assert!(!parse_experimental_ghostty_flag(None));
        assert!(!parse_experimental_ghostty_flag(Some("0")));
        assert!(!parse_experimental_ghostty_flag(Some("false")));
        assert!(parse_experimental_ghostty_flag(Some("1")));
        assert!(parse_experimental_ghostty_flag(Some("true")));
    }
}
