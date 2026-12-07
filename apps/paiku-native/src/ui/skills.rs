//! Native Skills — CRUD + Link/Unlink. Clickable list (not fragile text selection).

use crate::state::AppState;
use crate::ui::actions::wire_button;
use crate::ui::theme::{get_preset, ThemePreset};
use crate::ui::tokens;
use crate::ui::widgets::{
    apply_editor_colors, apply_label_ink, configure_scroll_no_hscroll, configure_wrapping_text_view,
    label, paint_rgb, primary_button, rounded_button,
};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSButton, NSFont, NSScrollView, NSTextField, NSTextView, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use paiku_host::skills::SkillInput;
use std::sync::Arc;

pub struct SkillsController {
    pub root: Retained<NSView>,
    heading: Retained<NSTextField>,
    list_host: Retained<NSView>,
    editor: Retained<NSTextView>,
    name_field: Retained<NSTextField>,
    list_scroll: Retained<NSScrollView>,
    editor_scroll: Retained<NSScrollView>,
    empty_hint: Retained<NSTextField>,
    btn_create: Retained<NSButton>,
    btn_save: Retained<NSButton>,
    btn_delete: Retained<NSButton>,
    btn_link: Retained<NSButton>,
    btn_unlink: Retained<NSButton>,
    row_buttons: Vec<Retained<NSButton>>,
    state: Arc<AppState>,
    selected_id: Option<String>,
    skill_ids: Vec<String>,
    last_link_path: Option<String>,
    mtm: MainThreadMarker,
    list_target: Option<*const AnyObject>,
}

impl SkillsController {
    pub fn new(mtm: MainThreadMarker, state: Arc<AppState>, frame: NSRect) -> Self {
        let root = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: frame];
            v
        };
        let heading = label(
            mtm,
            "Skills",
            NSRect::new(NSPoint::new(tokens::SPACE_4, 0.0), NSSize::new(200.0, 24.0)),
        );
        let btn_create = primary_button(
            mtm,
            "New skill",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, tokens::CHROME_BTN_H)),
        );
        let btn_save = primary_button(
            mtm,
            "Save",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(72.0, tokens::CHROME_BTN_H)),
        );
        let btn_delete = rounded_button(
            mtm,
            "Delete",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(72.0, 28.0)),
        );
        let btn_link = primary_button(
            mtm,
            "Link to…",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(90.0, tokens::CHROME_BTN_H)),
        );
        let btn_unlink = rounded_button(
            mtm,
            "Unlink",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(72.0, 28.0)),
        );

        let list_scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> = msg_send![
                s,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(280.0, 100.0))
            ];
            configure_scroll_no_hscroll(&s);
            s.setDrawsBackground(true);
            s
        };
        let list_host = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![
                v,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(260.0, 100.0))
            ];
            v
        };
        let name_field = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> = msg_send![
                f,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(360.0, 24.0))
            ];
            f.setPlaceholderString(Some(&NSString::from_str("Skill title")));
            f
        };
        let editor_scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> = msg_send![
                s,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 100.0))
            ];
            configure_scroll_no_hscroll(&s);
            s
        };
        let editor = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![t, initWithFrame: editor_scroll.bounds()];
            t.setEditable(true);
            t.setFont(Some(&NSFont::systemFontOfSize(tokens::FONT_UI + 1.0)));
            t
        };
        let empty_hint = label(
            mtm,
            "Select a skill on the left to preview, or create a new one.",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(360.0, 40.0)),
        );

        unsafe {
            list_scroll.setDocumentView(Some(&list_host));
            editor_scroll.setDocumentView(Some(&editor));
            root.addSubview(&heading);
            root.addSubview(&btn_create);
            root.addSubview(&btn_save);
            root.addSubview(&btn_delete);
            root.addSubview(&btn_link);
            root.addSubview(&btn_unlink);
            root.addSubview(&list_scroll);
            root.addSubview(&name_field);
            root.addSubview(&editor_scroll);
            root.addSubview(&empty_hint);
        }

        let mut me = Self {
            root,
            heading,
            list_host,
            editor,
            name_field,
            list_scroll,
            editor_scroll,
            empty_hint,
            btn_create,
            btn_save,
            btn_delete,
            btn_link,
            btn_unlink,
            row_buttons: Vec::new(),
            state,
            selected_id: None,
            skill_ids: Vec::new(),
            last_link_path: None,
            mtm,
            list_target: None,
        };
        me.relayout();
        me.reload();
        let soft = get_preset("paiku-soft");
        me.apply_theme(soft, soft);
        me
    }

    pub fn wire_actions(&self, target: &AnyObject) {
        wire_button(&self.btn_create, target, sel!(skillsCreate:));
        wire_button(&self.btn_save, target, sel!(skillsSave:));
        wire_button(&self.btn_delete, target, sel!(skillsDelete:));
        wire_button(&self.btn_link, target, sel!(skillsLink:));
        wire_button(&self.btn_unlink, target, sel!(skillsUnlink:));
    }

    /// Call after wire_actions so row buttons can target the app delegate.
    pub fn set_list_target(&mut self, target: &AnyObject) {
        self.list_target = Some(target as *const AnyObject);
        self.rewire_rows();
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

    pub fn apply_theme(&mut self, workbench: &ThemePreset, editor: &ThemePreset) {
        paint_rgb(&self.root, workbench.workbench.canvas);
        paint_rgb(&self.list_host, workbench.workbench.surface);
        apply_label_ink(&self.heading, workbench.workbench.ink);
        apply_label_ink(&self.empty_hint, workbench.workbench.ink_muted);
        apply_editor_colors(
            &self.editor,
            editor.editor.background,
            editor.editor.foreground,
        );
        unsafe {
            self.list_scroll.setBackgroundColor(&workbench.workbench.surface.ns_color());
        }
    }

    pub fn relayout(&mut self) {
        let bounds = unsafe { self.root.bounds() };
        let w = bounds.size.width;
        let h = bounds.size.height;
        let pad = tokens::SPACE_4;
        let list_w = 280.0;
        unsafe {
            self.heading
                .setFrame(NSRect::new(NSPoint::new(pad, h - 36.0), NSSize::new(200.0, 24.0)));
            self.btn_create
                .setFrame(NSRect::new(NSPoint::new(pad, h - 70.0), NSSize::new(100.0, 28.0)));
            self.btn_save
                .setFrame(NSRect::new(NSPoint::new(pad + 108.0, h - 70.0), NSSize::new(72.0, 28.0)));
            self.btn_delete
                .setFrame(NSRect::new(NSPoint::new(pad + 188.0, h - 70.0), NSSize::new(72.0, 28.0)));
            self.btn_link
                .setFrame(NSRect::new(NSPoint::new(pad + 268.0, h - 70.0), NSSize::new(90.0, 28.0)));
            self.btn_unlink
                .setFrame(NSRect::new(NSPoint::new(pad + 366.0, h - 70.0), NSSize::new(72.0, 28.0)));
            self.list_scroll.setFrame(NSRect::new(
                NSPoint::new(pad, pad),
                NSSize::new(list_w, (h - 100.0).max(80.0)),
            ));
            let editor_x = pad + list_w + tokens::SPACE_3;
            let editor_w = (w - editor_x - pad).max(200.0);
            self.name_field.setFrame(NSRect::new(
                NSPoint::new(editor_x, h - 110.0),
                NSSize::new(editor_w, 24.0),
            ));
            self.empty_hint.setFrame(NSRect::new(
                NSPoint::new(editor_x, h - 160.0),
                NSSize::new(editor_w, 40.0),
            ));
            self.editor_scroll.setFrame(NSRect::new(
                NSPoint::new(editor_x, pad),
                NSSize::new(editor_w, (h - 180.0).max(60.0)),
            ));
            configure_wrapping_text_view(&self.editor, editor_w, tokens::SPACE_3);
            let show_hint = self.selected_id.is_none();
            self.empty_hint.setHidden(!show_hint);
            self.name_field.setHidden(show_hint);
            self.editor_scroll.setHidden(show_hint);
        }
        self.layout_rows(list_w);
    }

    fn layout_rows(&self, list_w: f64) {
        let row_h = 36.0;
        let n = self.row_buttons.len().max(1);
        let content_h = (n as f64) * row_h + tokens::SPACE_2;
        unsafe {
            // When the document is shorter than the clip, AppKit pins it to the
            // bottom — stretch the host to the visible height so rows sit at top.
            let clip: Retained<NSView> = msg_send![&*self.list_scroll, contentView];
            let visible_h = clip.bounds().size.height.max(80.0);
            let host_h = content_h.max(visible_h);
            self.list_host.setFrame(NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(list_w - 4.0, host_h),
            ));
            for (i, btn) in self.row_buttons.iter().enumerate() {
                // Top of document = high Y (AppKit non-flipped).
                let y = host_h - ((i as f64) + 1.0) * row_h;
                btn.setFrame(NSRect::new(
                    NSPoint::new(tokens::SPACE_2, y),
                    NSSize::new((list_w - tokens::SPACE_4).max(100.0), row_h - 6.0),
                ));
            }
            let top_y = (host_h - visible_h).max(0.0);
            let _: () = msg_send![&*clip, scrollToPoint: NSPoint::new(0.0, top_y)];
            let _: () = msg_send![&*self.list_scroll, reflectScrolledClipView: &*clip];
        }
    }

    fn rewire_rows(&self) {
        let Some(t) = self.list_target else {
            return;
        };
        unsafe {
            let target = &*t;
            for b in &self.row_buttons {
                b.setTarget(Some(target));
                b.setAction(Some(sel!(skillsPick:)));
            }
        }
    }

    pub fn reload(&mut self) {
        let skills = self.state.host.list_skills().unwrap_or_default();
        self.skill_ids = skills.iter().map(|s| s.id.clone()).collect();

        unsafe {
            for b in &self.row_buttons {
                b.removeFromSuperview();
            }
            // Drop any empty-state labels from a prior reload.
            let subviews = self.list_host.subviews();
            for v in subviews.iter() {
                v.removeFromSuperview();
            }
        }
        self.row_buttons.clear();

        if skills.is_empty() {
            let placeholder = label(
                self.mtm,
                "No skills yet. Create one to teach agents a workflow.",
                NSRect::new(NSPoint::new(8.0, 40.0), NSSize::new(240.0, 48.0)),
            );
            unsafe {
                self.list_host.addSubview(&placeholder);
            }
        } else {
            for (i, s) in skills.iter().enumerate() {
                let mark = if Some(&s.id) == self.selected_id.as_ref() {
                    "● "
                } else {
                    "  "
                };
                let title = format!("{mark}{}", s.title);
                let btn = rounded_button(
                    self.mtm,
                    &title,
                    NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(240.0, 30.0)),
                );
                unsafe {
                    btn.setTag(i as isize);
                    btn.setBordered(true);
                    self.list_host.addSubview(&btn);
                }
                self.row_buttons.push(btn);
            }
            self.rewire_rows();
        }

        let list_w = unsafe { self.list_scroll.bounds().size.width }.max(200.0);
        self.layout_rows(list_w);
        let show_hint = self.selected_id.is_none();
        unsafe {
            self.empty_hint.setHidden(!show_hint);
            self.name_field.setHidden(show_hint);
            self.editor_scroll.setHidden(show_hint);
        }
    }

    pub fn pick_index(&mut self, index: usize) {
        let Some(id) = self.skill_ids.get(index).cloned() else {
            return;
        };
        if let Ok(Some(skill)) = self.state.host.get_skill(&id) {
            self.selected_id = Some(skill.id);
            self.name_field
                .setStringValue(&NSString::from_str(&skill.title));
            self.editor.setString(&NSString::from_str(&skill.body));
            unsafe {
                self.empty_hint.setHidden(true);
                self.name_field.setHidden(false);
                self.editor_scroll.setHidden(false);
            }
            self.reload();
        }
    }

    pub fn create_skill(&mut self) {
        if let Ok(skill) = self.state.host.upsert_skill(SkillInput {
            id: None,
            title: "new-skill".into(),
            body: "# New skill\n\nDescribe the workflow agents should follow.\n".into(),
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
