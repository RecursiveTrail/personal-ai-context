//! Pack browse surface: file explorer + read-only Markdown preview (Skills / Shelves).

use crate::ui::actions::wire_button;
use crate::ui::file_tree::FileTreePanel;
use crate::ui::preview_text::{self, enable_preview_hscroll};
use crate::ui::splitter::{PaneSplitter, SPLIT_BROWSE, SPLIT_HIT_W};
use crate::ui::theme::ThemePreset;
use crate::ui::tokens;
use crate::ui::widgets::{
    apply_editor_colors, apply_explorer_collapse_icon, apply_label_ink, configure_scroll_no_hscroll,
    hairline, icon_button, label, paint_rgb,
};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSButton, NSFont, NSScrollView, NSTextField, NSTextView, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use paiku_host::terminal_prefs::{self, clamp_browse_explorer_frac};
use std::path::{Path, PathBuf};

const COLLAPSED_W: f64 = 44.0;
const SPLIT_W: f64 = SPLIT_HIT_W;
const NO_PACK_COPY: &str = "Choose a pack folder (File → Change Pack Folder…)";

pub struct PackBrowseController {
    pub root: Retained<NSView>,
    file_tree: FileTreePanel,
    preview_scroll: Retained<NSScrollView>,
    preview: Retained<NSTextView>,
    empty_hint: Retained<NSTextField>,
    btn_collapse: Retained<NSButton>,
    header: Retained<NSTextField>,
    header_line: Retained<NSView>,
    split: Retained<PaneSplitter>,
    collapsed: bool,
    /// Explorer width fraction of the browse surface (persisted in terminal prefs).
    explorer_frac: f64,
    root_path: Option<PathBuf>,
    empty_copy: String,
    empty_dir_copy: String,
    /// Last absolute path shown in preview (for theme re-apply).
    preview_abs: Option<PathBuf>,
}

impl PackBrowseController {
    pub fn new(
        mtm: MainThreadMarker,
        frame: NSRect,
        root_path: Option<PathBuf>,
        header: &str,
        empty_copy: &str,
        empty_dir_copy: &str,
    ) -> Self {
        let root = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: frame];
            v
        };
        let file_tree = FileTreePanel::new(mtm);
        let preview_scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> = msg_send![
                s,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 100.0))
            ];
            configure_scroll_no_hscroll(&s);
            s
        };
        let preview = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![t, initWithFrame: preview_scroll.bounds()];
            t.setEditable(false);
            t.setSelectable(true);
            t.setFont(Some(&NSFont::systemFontOfSize(tokens::FONT_UI + 1.0)));
            t
        };
        let empty_hint = label(
            mtm,
            empty_copy,
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(360.0, 80.0)),
        );
        unsafe {
            // NSTextAlignment::Center = 1
            let _: () = msg_send![&*empty_hint, setAlignment: 1isize];
            let _: () = msg_send![&*empty_hint, setMaximumNumberOfLines: 4isize];
        }
        let header_l = label(
            mtm,
            header,
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(200.0, 22.0)),
        );
        unsafe {
            header_l.setFont(Some(&NSFont::boldSystemFontOfSize(tokens::FONT_UI)));
        }
        let header_line = hairline(
            mtm,
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(200.0, 1.0)),
            crate::ui::theme::Rgb {
                r: 0.87,
                g: 0.84,
                b: 0.78,
            },
        );
        let btn_collapse = icon_button(
            mtm,
            "chevron.left",
            "Collapse explorer",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(28.0, 24.0)),
        );
        let split = PaneSplitter::new(mtm, SPLIT_BROWSE);
        let explorer_frac =
            clamp_browse_explorer_frac(terminal_prefs::load_prefs().browse_explorer_frac);

        unsafe {
            preview_scroll.setDocumentView(Some(&preview));
            enable_preview_hscroll(&preview_scroll);
            root.addSubview(&header_l);
            root.addSubview(&header_line);
            root.addSubview(&btn_collapse);
            root.addSubview(file_tree.view());
            root.addSubview(split.ns());
            root.addSubview(&preview_scroll);
            root.addSubview(&empty_hint);
        }

        let mut me = Self {
            root,
            file_tree,
            preview_scroll,
            preview,
            empty_hint,
            btn_collapse,
            header: header_l,
            header_line,
            split,
            collapsed: false,
            explorer_frac,
            root_path,
            empty_copy: empty_copy.to_string(),
            empty_dir_copy: empty_dir_copy.to_string(),
            preview_abs: None,
        };
        me.reload_tree();
        me.show_empty();
        me.relayout();
        me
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

    pub fn wire_actions(
        &self,
        target: &AnyObject,
        collapse_sel: objc2::runtime::Sel,
        select_sel: objc2::runtime::Sel,
    ) {
        wire_button(&self.btn_collapse, target, collapse_sel);
        // Dedicated select selector per surface (Skills/Shelves/Terminal) — avoids
        // route-dispatch misses and never uses performSelector for void actions.
        self.file_tree.wire_target_action(target, select_sel);
        if let Some(mtm) = MainThreadMarker::new() {
            self.file_tree.install_context_menu(mtm, target);
        }
        self.split.set_target(target);
    }

    pub fn set_root_path(&mut self, path: Option<PathBuf>) {
        let changed = self.root_path != path;
        self.root_path = path;
        self.reload_tree();
        if changed
            || self
                .preview_abs
                .as_ref()
                .is_none_or(|abs| !abs.is_file())
        {
            self.show_empty();
        }
    }

    pub fn reload_tree(&self) {
        match self.root_path.as_deref() {
            Some(root) => {
                let _ = std::fs::create_dir_all(root);
                self.file_tree.reload(Some(root));
            }
            None => {
                self.file_tree.reload(None);
            }
        }
    }

    pub fn apply_theme(&mut self, workbench: &ThemePreset, editor: &ThemePreset) {
        paint_rgb(&self.root, workbench.workbench.canvas);
        paint_rgb(&self.header_line, workbench.workbench.outline_or_line());
        apply_label_ink(&self.header, workbench.workbench.ink);
        apply_label_ink(&self.empty_hint, workbench.workbench.ink_muted);
        unsafe {
            self.header
                .setFont(Some(&NSFont::boldSystemFontOfSize(tokens::font_ui())));
            self.empty_hint
                .setFont(Some(&NSFont::systemFontOfSize(tokens::font_ui())));
        }
        self.file_tree
            .apply_theme(workbench.workbench.surface, workbench.workbench.ink);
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
        if let Some(abs) = self.preview_abs.clone() {
            self.open_file(&abs);
        }
        self.split.paint(workbench.workbench.outline_or_line());
        self.relayout();
    }

    pub fn toggle_collapse(&mut self) {
        self.collapsed = !self.collapsed;
        apply_explorer_collapse_icon(&self.btn_collapse, self.collapsed);
        self.relayout();
    }

    pub fn drag_split(&mut self, delta: f64) {
        if self.collapsed {
            return;
        }
        let w = unsafe { self.root.bounds().size.width.max(1.0) };
        const MIN_EXPLORER: f64 = 160.0;
        const MIN_PREVIEW: f64 = 160.0;
        let mut tw = (self.explorer_frac * w) + delta;
        let max_tw = (w - MIN_PREVIEW - SPLIT_W).max(MIN_EXPLORER);
        tw = tw.clamp(MIN_EXPLORER, max_tw);
        self.explorer_frac = clamp_browse_explorer_frac(tw / w);
        self.relayout();
    }

    pub fn persist_split_frac(&self) {
        let mut prefs = terminal_prefs::load_prefs();
        prefs.browse_explorer_frac = clamp_browse_explorer_frac(self.explorer_frac);
        let _ = terminal_prefs::save_prefs(&prefs);
    }

    pub fn current_explorer_frac(&self) -> f64 {
        self.explorer_frac
    }

    /// Measured explorer column width after last relayout (for AC3 evidence).
    pub fn explorer_width(&self) -> f64 {
        unsafe { self.file_tree.scroll.frame().size.width }
    }

    pub fn take_pending_selection(&self) -> Option<(String, bool)> {
        self.file_tree.take_pending_selection()
    }

    /// Resolve tree-relative paths against the browse root.
    pub fn resolve_path(&self, path: &str) -> Option<PathBuf> {
        let p = Path::new(path);
        if p.is_absolute() {
            Some(p.to_path_buf())
        } else {
            self.root_path.as_ref().map(|root| root.join(p))
        }
    }

    pub fn open_selection(&mut self, path: &str, is_dir: bool) {
        // Folder click expands/selects only — preview opens on file click (e.g. SKILL.md).
        if is_dir {
            return;
        }
        if let Some(abs) = self.resolve_path(path) {
            if abs.is_file() {
                self.open_file(&abs);
            }
        }
    }

    pub fn open_file(&mut self, abs_path: &Path) {
        if abs_path.is_dir() {
            return;
        }
        self.preview_abs = Some(abs_path.to_path_buf());
        match std::fs::read_to_string(abs_path) {
            Ok(text) => {
                preview_text::set_text_file_preview(
                    &self.preview,
                    &abs_path.to_string_lossy(),
                    &text,
                );
            }
            Err(e) => {
                preview_text::set_plain_preview(&self.preview, &format!("(unreadable: {e})"));
            }
        }
        unsafe {
            self.empty_hint.setHidden(true);
            self.preview_scroll.setHidden(false);
            // Keep preview above the empty-hint sibling in z-order.
            self.root.addSubview(&self.preview_scroll);
        }
    }

    /// Plain string currently shown in the browse preview (includes `N │` gutter when set).
    pub fn preview_text_dump(&self) -> String {
        self.preview.string().to_string()
    }

    pub fn preview_abs_path(&self) -> Option<PathBuf> {
        self.preview_abs.clone()
    }

    pub fn tree_root_names(&self) -> Vec<String> {
        self.file_tree.root_names()
    }

    pub fn empty_hint_text(&self) -> String {
        self.empty_hint.stringValue().to_string()
    }

    pub fn show_empty(&mut self) {
        self.preview_abs = None;
        preview_text::set_plain_preview(&self.preview, "");
        let copy = if self.root_path.is_none() {
            NO_PACK_COPY
        } else if self.file_tree.root_names().is_empty() {
            self.empty_dir_copy.as_str()
        } else {
            self.empty_copy.as_str()
        };
        self.empty_hint.setStringValue(&NSString::from_str(copy));
        unsafe {
            self.empty_hint.setHidden(false);
            self.preview_scroll.setHidden(true);
        }
    }

    pub fn relayout(&mut self) {
        let bounds = unsafe { self.root.bounds() };
        let w = bounds.size.width;
        let h = bounds.size.height;
        let pad = tokens::SPACE_3;
        let top = tokens::nav_h();
        let body_h = (h - top - pad).max(40.0);
        let tw = if self.collapsed {
            COLLAPSED_W
        } else {
            (w * self.explorer_frac).clamp(160.0, (w - 160.0 - SPLIT_W).max(160.0))
        };
        let preview_x = if self.collapsed {
            tw + pad
        } else {
            tw + SPLIT_W
        };
        let preview_w = (w - preview_x - pad).max(120.0);
        unsafe {
            let header_h = (tokens::font_ui() + 8.0).max(20.0);
            self.header.setFrame(NSRect::new(
                NSPoint::new(pad, h - header_h - 8.0),
                NSSize::new((tw - pad).max(40.0), header_h),
            ));
            self.header.setHidden(self.collapsed);
            self.header_line.setFrame(NSRect::new(
                NSPoint::new(0.0, h - 35.0),
                NSSize::new(tw, 1.0),
            ));
            self.header_line.setHidden(self.collapsed);
            self.btn_collapse.setFrame(NSRect::new(
                NSPoint::new(if self.collapsed { 8.0 } else { tw - 32.0 }, h - 30.0),
                NSSize::new(28.0, 24.0),
            ));
            apply_explorer_collapse_icon(&self.btn_collapse, self.collapsed);
            self.file_tree.scroll.setFrame(NSRect::new(
                NSPoint::new(0.0, pad),
                NSSize::new(tw, body_h),
            ));
            self.split.ns().setFrame(NSRect::new(
                NSPoint::new(tw, pad),
                NSSize::new(SPLIT_W, body_h),
            ));
            self.split.ns().setHidden(self.collapsed);
            self.preview_scroll.setFrame(NSRect::new(
                NSPoint::new(preview_x, pad),
                NSSize::new(preview_w, body_h),
            ));
            let hint_w = preview_w.clamp(180.0, 360.0);
            let hint_x = preview_x + ((preview_w - hint_w) * 0.5).max(0.0);
            self.empty_hint.setFrame(NSRect::new(
                NSPoint::new(hint_x, (h - 80.0) * 0.5),
                NSSize::new(hint_w, 80.0),
            ));
            let _: () = msg_send![
                &*self.preview,
                setTextContainerInset: NSSize::new(tokens::SPACE_4, tokens::SPACE_4)
            ];
            // Keep explorer|preview handle above preview after open_file re-adds it.
            self.split.bring_to_front();
            let _ = preview_w;
        }
    }
}
