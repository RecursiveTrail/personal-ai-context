//! Skills — pack `skills/` explorer + read-only Markdown preview + link status prompt.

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
use paiku_host::skill_links::AutoLinkReport;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct SkillsController {
    pub root: Retained<NSView>,
    browse: PackBrowseController,
    banner: ActionBanner,
    last_report: AutoLinkReport,
    state: Arc<AppState>,
}

impl SkillsController {
    pub fn new(mtm: MainThreadMarker, state: Arc<AppState>, frame: NSRect) -> Self {
        let root = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: frame];
            v
        };
        let skills_root = state.host.pack_path().map(|p| p.join("skills"));
        let browse = PackBrowseController::new(
            mtm,
            NSRect::new(NSPoint::new(0.0, 0.0), frame.size),
            skills_root,
            "Skills folder",
            "Select a skill markdown file.\nEdit skills from the Terminal.",
            "No skills under skills/ yet.\nCreate skills from the Terminal.",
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
            last_report: AutoLinkReport::default(),
            state,
        };
        let soft = get_preset("paiku-soft");
        me.apply_theme(soft, soft);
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
            .wire_actions(target, sel!(skillsCollapse:), sel!(skillsOutlineSelect:));
        self.banner.wire_actions(
            target,
            sel!(skillsCopyLinkCmd:),
            sel!(skillsAddLinkToTerminal:),
        );
    }

    pub fn apply_theme(&mut self, workbench: &ThemePreset, editor: &ThemePreset) {
        paint_rgb(&self.root, workbench.workbench.canvas);
        self.browse.apply_theme(workbench, editor);
        self.banner.apply_theme(workbench, editor);
    }

    pub fn on_shown(&mut self) {
        let _ = self.state.host.list_skills();
        let root = self.state.host.pack_path().map(|p| p.join("skills"));
        self.browse.set_root_path(root);
        let ws = self.state.workspace_cwd.lock().clone();
        let report = self.state.host.auto_link_skills_to_agents(ws.as_deref());
        self.apply_link_report(report);
    }

    pub fn refresh_pack_with_report(&mut self, report: AutoLinkReport) {
        let root = self.state.host.pack_path().map(|p| p.join("skills"));
        self.browse.set_root_path(root);
        self.apply_link_report(report);
    }

    pub fn apply_link_report(&mut self, report: AutoLinkReport) {
        if !report.is_healthy() {
            self.banner.set_content(
                &report.summary_line(),
                &report.details_text(),
                &report.combined_command(),
            );
        } else {
            self.banner.clear();
        }
        self.last_report = report;
        self.relayout();
    }

    pub fn copy_link_command(&self) -> bool {
        self.banner.copy_command()
    }

    pub fn link_command_text(&self) -> String {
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

    pub fn tree_root_names(&self) -> Vec<String> {
        self.browse.tree_root_names()
    }
}
