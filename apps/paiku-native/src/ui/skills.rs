//! Native Skills — CRUD + Link/Unlink.

use crate::state::AppState;
use crate::ui::actions::wire_button;
use crate::ui::widgets::{label, paint_cream, rounded_button};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSButton, NSScrollView, NSTextField, NSTextView, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use paiku_host::skills::SkillInput;
use std::sync::Arc;

pub struct SkillsController {
    pub root: Retained<NSView>,
    heading: Retained<NSTextField>,
    list: Retained<NSTextView>,
    editor: Retained<NSTextView>,
    name_field: Retained<NSTextField>,
    list_scroll: Retained<NSScrollView>,
    editor_scroll: Retained<NSScrollView>,
    btn_create: Retained<NSButton>,
    btn_save: Retained<NSButton>,
    btn_open: Retained<NSButton>,
    btn_delete: Retained<NSButton>,
    btn_link: Retained<NSButton>,
    btn_unlink: Retained<NSButton>,
    state: Arc<AppState>,
    selected_id: Option<String>,
    skill_ids: Vec<String>,
    last_link_path: Option<String>,
}

impl SkillsController {
    pub fn new(mtm: MainThreadMarker, state: Arc<AppState>, frame: NSRect) -> Self {
        let root = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: frame];
            paint_cream(&v);
            v
        };
        let heading = label(
            mtm,
            "Skills",
            NSRect::new(NSPoint::new(16.0, 0.0), NSSize::new(200.0, 24.0)),
        );
        let btn_create = rounded_button(
            mtm,
            "New skill",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, 28.0)),
        );
        let btn_save = rounded_button(
            mtm,
            "Save",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(72.0, 28.0)),
        );
        let btn_open = rounded_button(
            mtm,
            "Open selected",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(120.0, 28.0)),
        );
        let btn_delete = rounded_button(
            mtm,
            "Delete",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(72.0, 28.0)),
        );
        let btn_link = rounded_button(
            mtm,
            "Link to…",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(90.0, 28.0)),
        );
        let btn_unlink = rounded_button(
            mtm,
            "Unlink",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(72.0, 28.0)),
        );

        let list_scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> =
                msg_send![s, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(260.0, 100.0))];
            s.setHasVerticalScroller(true);
            s
        };
        let list = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![t, initWithFrame: list_scroll.bounds()];
            t.setEditable(false);
            t
        };
        let name_field = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> =
                msg_send![f, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(360.0, 24.0))];
            f.setPlaceholderString(Some(&NSString::from_str("Skill title")));
            f
        };
        let editor_scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> =
                msg_send![s, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 100.0))];
            s.setHasVerticalScroller(true);
            s
        };
        let editor = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![t, initWithFrame: editor_scroll.bounds()];
            t.setEditable(true);
            t
        };
        unsafe {
            list_scroll.setDocumentView(Some(&list));
            editor_scroll.setDocumentView(Some(&editor));
            root.addSubview(&heading);
            root.addSubview(&btn_create);
            root.addSubview(&btn_save);
            root.addSubview(&btn_open);
            root.addSubview(&btn_delete);
            root.addSubview(&btn_link);
            root.addSubview(&btn_unlink);
            root.addSubview(&list_scroll);
            root.addSubview(&name_field);
            root.addSubview(&editor_scroll);
        }

        let mut me = Self {
            root,
            heading,
            list,
            editor,
            name_field,
            list_scroll,
            editor_scroll,
            btn_create,
            btn_save,
            btn_open,
            btn_delete,
            btn_link,
            btn_unlink,
            state,
            selected_id: None,
            skill_ids: Vec::new(),
            last_link_path: None,
        };
        me.relayout();
        me.reload();
        me
    }

    pub fn wire_actions(&self, target: &AnyObject) {
        wire_button(&self.btn_create, target, sel!(skillsCreate:));
        wire_button(&self.btn_save, target, sel!(skillsSave:));
        wire_button(&self.btn_open, target, sel!(skillsOpenSelected:));
        wire_button(&self.btn_delete, target, sel!(skillsDelete:));
        wire_button(&self.btn_link, target, sel!(skillsLink:));
        wire_button(&self.btn_unlink, target, sel!(skillsUnlink:));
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
        unsafe {
            self.heading
                .setFrame(NSRect::new(NSPoint::new(16.0, h - 36.0), NSSize::new(200.0, 24.0)));
            self.btn_create
                .setFrame(NSRect::new(NSPoint::new(16.0, h - 70.0), NSSize::new(100.0, 28.0)));
            self.btn_save
                .setFrame(NSRect::new(NSPoint::new(124.0, h - 70.0), NSSize::new(72.0, 28.0)));
            self.btn_open
                .setFrame(NSRect::new(NSPoint::new(204.0, h - 70.0), NSSize::new(120.0, 28.0)));
            self.btn_delete
                .setFrame(NSRect::new(NSPoint::new(332.0, h - 70.0), NSSize::new(72.0, 28.0)));
            self.btn_link
                .setFrame(NSRect::new(NSPoint::new(412.0, h - 70.0), NSSize::new(90.0, 28.0)));
            self.btn_unlink
                .setFrame(NSRect::new(NSPoint::new(510.0, h - 70.0), NSSize::new(72.0, 28.0)));
            self.list_scroll.setFrame(NSRect::new(
                NSPoint::new(16.0, 16.0),
                NSSize::new(260.0, (h - 100.0).max(80.0)),
            ));
            self.name_field.setFrame(NSRect::new(
                NSPoint::new(296.0, h - 110.0),
                NSSize::new((w - 320.0).max(200.0), 24.0),
            ));
            self.editor_scroll.setFrame(NSRect::new(
                NSPoint::new(296.0, 16.0),
                NSSize::new((w - 320.0).max(200.0), (h - 140.0).max(60.0)),
            ));
        }
    }

    pub fn reload(&mut self) {
        let skills = self.state.host.list_skills().unwrap_or_default();
        self.skill_ids = skills.iter().map(|s| s.id.clone()).collect();
        let mut lines = String::new();
        for (i, s) in skills.iter().enumerate() {
            lines.push_str(&format!("{}. {}\n", i + 1, s.title));
        }
        if lines.is_empty() {
            lines = "No skills yet.\n".into();
        }
        self.list.setString(&NSString::from_str(&lines));
    }

    pub fn create_skill(&mut self) {
        if let Ok(skill) = self.state.host.upsert_skill(SkillInput {
            id: None,
            title: "new-skill".into(),
            body: "# New skill\n".into(),
            tags: None,
        }) {
            self.selected_id = Some(skill.id.clone());
            self.name_field
                .setStringValue(&NSString::from_str(&skill.title));
            self.editor.setString(&NSString::from_str(&skill.body));
        }
        self.reload();
    }

    pub fn save_current(&mut self) {
        let title = self.name_field.stringValue().to_string();
        let body = self.editor.string().to_string();
        let _ = self.state.host.upsert_skill(SkillInput {
            id: self.selected_id.clone(),
            title,
            body,
            tags: None,
        });
        self.reload();
    }

    pub fn open_selected_line(&mut self) {
        let raw = self.list.string().to_string();
        let line_no = line_index_at(&raw, self.list.selectedRange().location);
        let Some(one_based) = line_no else { return };
        let Some(id) = self.skill_ids.get(one_based.saturating_sub(1)).cloned() else {
            return;
        };
        if let Ok(Some(skill)) = self.state.host.get_skill(&id) {
            self.selected_id = Some(skill.id);
            self.name_field
                .setStringValue(&NSString::from_str(&skill.title));
            self.editor.setString(&NSString::from_str(&skill.body));
        }
    }

    pub fn delete_current(&mut self) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        let _ = self.state.host.delete_skill(&id);
        self.selected_id = None;
        self.name_field.setStringValue(&NSString::from_str(""));
        self.editor.setString(&NSString::from_str(""));
        self.reload();
    }

    pub fn link_to(&mut self, target_dir: &str) -> Result<String, String> {
        let id = self
            .selected_id
            .clone()
            .ok_or_else(|| "select a skill first".to_string())?;
        let link = self.state.host.link_skill(&id, target_dir)?;
        self.last_link_path = Some(link.path.clone());
        Ok(link.path)
    }

    pub fn unlink_last(&mut self) -> Result<bool, String> {
        let id = self
            .selected_id
            .clone()
            .ok_or_else(|| "select a skill first".to_string())?;
        let path = self
            .last_link_path
            .clone()
            .or_else(|| {
                self.state
                    .host
                    .list_skill_links(&id)
                    .ok()
                    .and_then(|links| links.first().map(|l| l.path.clone()))
            })
            .ok_or_else(|| "no link to unlink".to_string())?;
        self.state.host.unlink_skill(&id, &path)
    }
}

fn line_index_at(text: &str, location: usize) -> Option<usize> {
    let loc = location.min(text.len());
    let prefix = text.get(..loc)?;
    Some(prefix.chars().filter(|c| *c == '\n').count() + 1)
}
