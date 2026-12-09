//! Shelves — pack `shelves/` explorer + read-only Markdown preview + optional legacy migrate prompt.

use crate::state::AppState;
use crate::ui::banner::ActionBanner;
use crate::ui::browse::PackBrowseController;
use crate::ui::theme::{get_preset, ThemePreset};
use crate::ui::widgets::paint_rgb;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::NSView;
use objc2_foundation::{NSPoint, NSRect};
use paiku_host::store::SHELVES_DIR;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct ShelvesController {
    pub root: Retained<NSView>,
    browse: PackBrowseController,
    banner: ActionBanner,
    state: Arc<AppState>,
}

impl ShelvesController {
    pub fn new(mtm: MainThreadMarker, state: Arc<AppState>, frame: NSRect) -> Self {
        let root = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: frame];
            v
        };
        let shelves_root = state.host.pack_path().map(|p| p.join(SHELVES_DIR));
        let browse = PackBrowseController::new(
            mtm,
            NSRect::new(NSPoint::new(0.0, 0.0), frame.size),
            shelves_root,
            "Shelves folder",
            "Shelves are folders of notes in your pack.\nSelect a markdown file to preview.\nEdit notes from the Terminal.",
            "No shelves under shelves/ yet.\nCreate shelves or notes from Terminal or Capture.",
        );
        let banner = ActionBanner::new(mtm, frame.size.width);

        unsafe {
            root.addSubview(browse.view());
            root.addSubview(banner.view());
        }

        let mut me = Self {
            root,
            browse,
            banner,
            state,
        };
        let soft = get_preset("paiku-soft");
        me.apply_theme(soft, soft);
        me.refresh_migration_banner();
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

    fn relayout(&mut self) {
        let bounds = unsafe { self.root.bounds() };
        self.banner
            .layout_above_browse(bounds.size.width, bounds.size.height, &mut self.browse);
    }

    pub fn wire_actions(&self, target: &AnyObject) {
        self.browse
            .wire_actions(target, sel!(shelvesCollapse:), sel!(shelvesOutlineSelect:));
        self.banner.wire_actions(
            target,
            sel!(shelvesCopyMigrateCmd:),
            sel!(shelvesAddMigrateToTerminal:),
        );
    }

    pub fn apply_theme(&mut self, workbench: &ThemePreset, editor: &ThemePreset) {
        paint_rgb(&self.root, workbench.workbench.canvas);
        self.browse.apply_theme(workbench, editor);
        self.banner.apply_theme(workbench, editor);
    }

    pub fn on_shown(&mut self) {
        let root = self.state.host.pack_path().map(|p| p.join(SHELVES_DIR));
        self.browse.set_root_path(root);
        self.refresh_migration_banner();
        self.relayout();
    }

    fn refresh_migration_banner(&mut self) {
        if let Some(mig) = self.state.host.legacy_shelf_migration() {
            let list = mig.slugs.join(", ");
            self.banner.set_content(
                "Legacy top-level shelves found (dual-read active)",
                &format!(
                    "Notes in {list} remain readable. Run this command to move them into shelves/:"
                ),
                &mig.command,
            );
        } else {
            self.banner.clear();
        }
    }

    pub fn copy_migrate_command(&self) -> bool {
        self.banner.copy_command()
    }

    pub fn migrate_command_text(&self) -> String {
        self.banner.command_text()
    }

    pub fn banner_is_visible(&self) -> bool {
        self.banner.is_visible()
    }

    pub fn copy_status_text(&self) -> String {
        self.banner.copy_status_text()
    }

    pub fn empty_hint_text(&self) -> String {
        self.browse.empty_hint_text()
    }

    pub fn toggle_collapse(&mut self) {
        self.browse.toggle_collapse();
    }

    pub fn drag_split(&mut self, delta: f64) {
        self.browse.drag_split(delta);
    }

    pub fn persist_split_frac(&self) {
        self.browse.persist_split_frac();
    }

    pub fn current_explorer_frac(&self) -> f64 {
        self.browse.current_explorer_frac()
    }

    pub fn explorer_width(&self) -> f64 {
        self.browse.explorer_width()
    }

    pub fn handle_outline_selection(&mut self) {
        let Some((path, is_dir)) = self.browse.take_pending_selection() else {
            return;
        };
        self.browse.open_selection(&path, is_dir);
    }

    /// Non-HID: open an absolute pack note into the shared code-preview path.
    pub fn open_file(&mut self, abs_path: &Path) {
        self.browse.open_file(abs_path);
    }

    pub fn preview_text_dump(&self) -> String {
        self.browse.preview_text_dump()
    }

    pub fn preview_abs_path(&self) -> Option<PathBuf> {
        self.browse.preview_abs_path()
    }

    pub fn tree_root_names(&self) -> Vec<String> {
        self.browse.tree_root_names()
    }
}
