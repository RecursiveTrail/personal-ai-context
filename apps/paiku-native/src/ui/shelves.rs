//! Shelves — pack folder explorer + read-only Markdown preview.

use crate::state::AppState;
use crate::ui::browse::PackBrowseController;
use crate::ui::theme::ThemePreset;
use objc2::runtime::AnyObject;
use objc2::{sel, MainThreadMarker};
use objc2_app_kit::NSView;
use objc2_foundation::NSRect;
use paiku_host::workspace_fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct ShelvesController {
    browse: PackBrowseController,
    state: Arc<AppState>,
}

impl ShelvesController {
    pub fn new(mtm: MainThreadMarker, state: Arc<AppState>, frame: NSRect) -> Self {
        let root = state.host.pack_path();
        let browse = PackBrowseController::new(
            mtm,
            frame,
            root,
            "Pack",
            "Shelves are folders of notes in your pack.\nSelect a markdown file to preview.\nEdit notes from the Terminal.",
        );
        // Skills owns `skills/`; Shelves shows shelf/note content only.
        browse.set_hidden_top_level(workspace_fs::SHELVES_HIDDEN_DIRS);
        Self { browse, state }
    }

    pub fn view(&self) -> &NSView {
        self.browse.view()
    }

    pub fn set_frame(&mut self, frame: NSRect) {
        self.browse.set_frame(frame);
    }

    pub fn wire_actions(&self, target: &AnyObject) {
        self.browse.wire_actions(
            target,
            sel!(shelvesCollapse:),
            sel!(shelvesOutlineSelect:),
        );
    }

    pub fn apply_theme(&mut self, workbench: &ThemePreset, editor: &ThemePreset) {
        self.browse.apply_theme(workbench, editor);
    }

    pub fn on_shown(&mut self) {
        self.browse.set_root_path(self.state.host.pack_path());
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
}
