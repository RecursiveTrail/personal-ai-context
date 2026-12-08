//! Skills — pack `skills/` explorer + read-only Markdown preview.

use crate::state::AppState;
use crate::ui::browse::PackBrowseController;
use crate::ui::theme::ThemePreset;
use objc2::runtime::AnyObject;
use objc2::{sel, MainThreadMarker};
use objc2_app_kit::NSView;
use objc2_foundation::NSRect;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct SkillsController {
    browse: PackBrowseController,
    state: Arc<AppState>,
}

impl SkillsController {
    pub fn new(mtm: MainThreadMarker, state: Arc<AppState>, frame: NSRect) -> Self {
        let root = state.host.pack_path().join("skills");
        let browse = PackBrowseController::new(
            mtm,
            frame,
            root,
            "Skills folder",
            "Select a skill markdown file.\nEdit skills from the Terminal.",
        );
        Self { browse, state }
    }

    pub fn view(&self) -> &NSView {
        self.browse.view()
    }

    pub fn set_frame(&mut self, frame: NSRect) {
        self.browse.set_frame(frame);
    }

    pub fn wire_actions(&self, target: &AnyObject) {
        self.browse
            .wire_actions(target, sel!(skillsCollapse:), sel!(skillsOutlineSelect:));
    }

    pub fn apply_theme(&mut self, workbench: &ThemePreset, editor: &ThemePreset) {
        self.browse.apply_theme(workbench, editor);
    }

    pub fn on_shown(&mut self) {
        let root = self.state.host.pack_path().join("skills");
        self.browse.set_root_path(root);
        let ws = self.state.workspace_cwd.lock().clone();
        let _ = self
            .state
            .host
            .auto_link_skills_to_agents(ws.as_deref());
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

    /// Non-HID: open an absolute pack skill path into the shared code-preview path.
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
