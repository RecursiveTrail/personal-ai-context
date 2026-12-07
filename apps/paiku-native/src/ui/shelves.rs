//! Native Shelves (desk) — shelf list + notes + editor, immediate pack writes.

use crate::state::AppState;
use crate::ui::actions::wire_button;
use crate::ui::widgets::{label, paint_cream, rounded_button};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSButton, NSScrollView, NSTextField, NSTextView, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use paiku_host::NoteInput;
use std::sync::Arc;

pub struct ShelvesController {
    pub root: Retained<NSView>,
    heading: Retained<NSTextField>,
    shelf_list: Retained<NSTextView>,
    note_list: Retained<NSTextView>,
    editor: Retained<NSTextView>,
    title_field: Retained<NSTextField>,
    shelf_field: Retained<NSTextField>,
    shelf_scroll: Retained<NSScrollView>,
    note_scroll: Retained<NSScrollView>,
    editor_scroll: Retained<NSScrollView>,
    btn_create: Retained<NSButton>,
    btn_new_shelf: Retained<NSButton>,
    btn_save: Retained<NSButton>,
    btn_open_shelf: Retained<NSButton>,
    btn_open_note: Retained<NSButton>,
    btn_delete: Retained<NSButton>,
    state: Arc<AppState>,
    selected_id: Option<String>,
    selected_shelf: Option<String>,
    shelf_names: Vec<String>,
    note_ids: Vec<String>,
}

impl ShelvesController {
    pub fn new(mtm: MainThreadMarker, state: Arc<AppState>, frame: NSRect) -> Self {
        let root = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: frame];
            paint_cream(&v);
            v
        };
        let heading = label(
            mtm,
            "Shelves",
            NSRect::new(NSPoint::new(16.0, 0.0), NSSize::new(200.0, 24.0)),
        );
        let btn_create = rounded_button(
            mtm,
            "Create note",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(110.0, 28.0)),
        );
        let btn_new_shelf = rounded_button(
            mtm,
            "New shelf",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, 28.0)),
        );
        let btn_save = rounded_button(
            mtm,
            "Save",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(72.0, 28.0)),
        );
        let btn_open_shelf = rounded_button(
            mtm,
            "Open shelf",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, 28.0)),
        );
        let btn_open_note = rounded_button(
            mtm,
            "Open note",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, 28.0)),
        );
        let btn_delete = rounded_button(
            mtm,
            "Delete",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(72.0, 28.0)),
        );

        let shelf_scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> =
                msg_send![s, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(180.0, 100.0))];
            s.setHasVerticalScroller(true);
            s
        };
        let shelf_list = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![t, initWithFrame: shelf_scroll.bounds()];
            t.setEditable(false);
            t
        };
        let note_scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> =
                msg_send![s, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(220.0, 100.0))];
            s.setHasVerticalScroller(true);
            s
        };
        let note_list = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![t, initWithFrame: note_scroll.bounds()];
            t.setEditable(false);
            t
        };
        let title_field = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> =
                msg_send![f, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(360.0, 24.0))];
            f.setPlaceholderString(Some(&NSString::from_str("Title")));
            f
        };
        let shelf_field = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> =
                msg_send![f, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(360.0, 24.0))];
            f.setPlaceholderString(Some(&NSString::from_str("Shelf")));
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
            shelf_scroll.setDocumentView(Some(&shelf_list));
            note_scroll.setDocumentView(Some(&note_list));
            editor_scroll.setDocumentView(Some(&editor));
            root.addSubview(&heading);
            root.addSubview(&btn_create);
            root.addSubview(&btn_new_shelf);
            root.addSubview(&btn_save);
            root.addSubview(&btn_open_shelf);
            root.addSubview(&btn_open_note);
            root.addSubview(&btn_delete);
            root.addSubview(&shelf_scroll);
            root.addSubview(&note_scroll);
            root.addSubview(&title_field);
            root.addSubview(&shelf_field);
            root.addSubview(&editor_scroll);
        }

        let mut me = Self {
            root,
            heading,
            shelf_list,
            note_list,
            editor,
            title_field,
            shelf_field,
            shelf_scroll,
            note_scroll,
            editor_scroll,
            btn_create,
            btn_new_shelf,
            btn_save,
            btn_open_shelf,
            btn_open_note,
            btn_delete,
            state,
            selected_id: None,
            selected_shelf: None,
            shelf_names: Vec::new(),
            note_ids: Vec::new(),
        };
        me.relayout();
        me.reload();
        me
    }

    pub fn wire_actions(&self, target: &AnyObject) {
        wire_button(&self.btn_create, target, sel!(shelvesCreate:));
        wire_button(&self.btn_new_shelf, target, sel!(shelvesNewShelf:));
        wire_button(&self.btn_save, target, sel!(shelvesSave:));
        wire_button(&self.btn_open_shelf, target, sel!(shelvesOpenShelf:));
        wire_button(&self.btn_open_note, target, sel!(shelvesOpenSelected:));
        wire_button(&self.btn_delete, target, sel!(shelvesDelete:));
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
        let top = h - 36.0;
        let tools = h - 70.0;
        let shelf_w = 180.0;
        let note_w = 220.0;
        let gap = 12.0;
        let editor_x = 16.0 + shelf_w + gap + note_w + gap;
        let editor_w = (w - editor_x - 16.0).max(200.0);
        let lists_h = (h - 100.0).max(80.0);
        unsafe {
            self.heading
                .setFrame(NSRect::new(NSPoint::new(16.0, top), NSSize::new(200.0, 24.0)));
            self.btn_create
                .setFrame(NSRect::new(NSPoint::new(16.0, tools), NSSize::new(110.0, 28.0)));
            self.btn_new_shelf
                .setFrame(NSRect::new(NSPoint::new(136.0, tools), NSSize::new(100.0, 28.0)));
            self.btn_save
                .setFrame(NSRect::new(NSPoint::new(246.0, tools), NSSize::new(72.0, 28.0)));
            self.btn_open_shelf
                .setFrame(NSRect::new(NSPoint::new(328.0, tools), NSSize::new(100.0, 28.0)));
            self.btn_open_note
                .setFrame(NSRect::new(NSPoint::new(438.0, tools), NSSize::new(100.0, 28.0)));
            self.btn_delete
                .setFrame(NSRect::new(NSPoint::new(548.0, tools), NSSize::new(72.0, 28.0)));
            self.shelf_scroll.setFrame(NSRect::new(
                NSPoint::new(16.0, 16.0),
                NSSize::new(shelf_w, lists_h),
            ));
            self.note_scroll.setFrame(NSRect::new(
                NSPoint::new(16.0 + shelf_w + gap, 16.0),
                NSSize::new(note_w, lists_h),
            ));
            self.title_field.setFrame(NSRect::new(
                NSPoint::new(editor_x, h - 110.0),
                NSSize::new(editor_w, 24.0),
            ));
            self.shelf_field.setFrame(NSRect::new(
                NSPoint::new(editor_x, h - 140.0),
                NSSize::new(editor_w, 24.0),
            ));
            self.editor_scroll.setFrame(NSRect::new(
                NSPoint::new(editor_x, 16.0),
                NSSize::new(editor_w, (h - 170.0).max(60.0)),
            ));
        }
    }

    pub fn reload(&mut self) {
        // Empty shelves stay hidden — host list_shelves only returns shelves with notes.
        self.shelf_names = self.state.host.list_shelves();
        let mut shelf_lines = String::new();
        for (i, name) in self.shelf_names.iter().enumerate() {
            let mark = if Some(name) == self.selected_shelf.as_ref() {
                "● "
            } else {
                "  "
            };
            shelf_lines.push_str(&format!("{}. {mark}{name}\n", i + 1));
        }
        if shelf_lines.is_empty() {
            shelf_lines = "No shelves yet.\n(Empty shelves stay hidden.)\n".into();
        }
        self.shelf_list
            .setString(&NSString::from_str(&shelf_lines));

        let notes = self
            .state
            .host
            .list_notes(self.selected_shelf.as_deref());
        self.note_ids = notes.iter().map(|n| n.id.clone()).collect();
        let mut note_lines = String::new();
        for (i, n) in notes.iter().enumerate() {
            let mark = if Some(&n.id) == self.selected_id.as_ref() {
                "● "
            } else {
                "  "
            };
            note_lines.push_str(&format!("{}. {mark}{}\n", i + 1, n.title));
        }
        if note_lines.is_empty() {
            note_lines = "No notes in this shelf.\n".into();
        }
        self.note_list.setString(&NSString::from_str(&note_lines));
    }

    pub fn create_note(&mut self, shelf: &str) {
        let shelf = if shelf.trim().is_empty() {
            self.selected_shelf
                .clone()
                .unwrap_or_else(|| "personal".into())
        } else {
            shelf.to_string()
        };
        if let Ok(note) = self.state.host.upsert_note(NoteInput {
            id: None,
            title: "Untitled".into(),
            shelf: shelf.clone(),
            body: String::new(),
            tags: None,
        }) {
            self.selected_shelf = Some(shelf);
            self.selected_id = Some(note.id.clone());
            self.title_field
                .setStringValue(&NSString::from_str(&note.title));
            self.shelf_field
                .setStringValue(&NSString::from_str(&note.shelf));
            self.editor.setString(&NSString::from_str(&note.body));
        }
        self.reload();
    }

    pub fn create_in_new_shelf(&mut self) {
        let shelf = self.shelf_field.stringValue().to_string();
        let shelf = if shelf.trim().is_empty() {
            "new-shelf".to_string()
        } else {
            shelf
        };
        self.create_note(&shelf);
    }

    pub fn save_current(&mut self) {
        let title = self.title_field.stringValue().to_string();
        let shelf = self.shelf_field.stringValue().to_string();
        let body = self.editor.string().to_string();
        if let Ok(note) = self.state.host.upsert_note(NoteInput {
            id: self.selected_id.clone(),
            title,
            shelf: shelf.clone(),
            body,
            tags: None,
        }) {
            self.selected_id = Some(note.id);
            self.selected_shelf = Some(shelf);
        }
        self.reload();
    }

    pub fn open_selected_shelf(&mut self) {
        let raw = self.shelf_list.string().to_string();
        let line_no = line_index_at(&raw, self.shelf_list.selectedRange().location);
        let Some(one_based) = line_no else { return };
        let Some(name) = self.shelf_names.get(one_based.saturating_sub(1)).cloned() else {
            return;
        };
        self.selected_shelf = Some(name.clone());
        self.shelf_field
            .setStringValue(&NSString::from_str(&name));
        self.selected_id = None;
        self.reload();
        if let Some(id) = self.note_ids.first().cloned() {
            self.load_note(&id);
        }
    }

    pub fn open_selected_line(&mut self) {
        let raw = self.note_list.string().to_string();
        let line_no = line_index_at(&raw, self.note_list.selectedRange().location);
        let Some(one_based) = line_no else { return };
        let Some(id) = self.note_ids.get(one_based.saturating_sub(1)).cloned() else {
            return;
        };
        self.load_note(&id);
    }

    fn load_note(&mut self, id: &str) {
        if let Some(note) = self.state.host.get_note(id) {
            self.selected_id = Some(note.id);
            self.selected_shelf = Some(note.shelf.clone());
            self.title_field
                .setStringValue(&NSString::from_str(&note.title));
            self.shelf_field
                .setStringValue(&NSString::from_str(&note.shelf));
            self.editor.setString(&NSString::from_str(&note.body));
            self.reload();
        }
    }

    pub fn delete_current(&mut self) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        let _ = self.state.host.delete_note(&id);
        self.selected_id = None;
        self.title_field.setStringValue(&NSString::from_str(""));
        self.editor.setString(&NSString::from_str(""));
        self.reload();
    }
}

fn line_index_at(text: &str, location: usize) -> Option<usize> {
    let loc = location.min(text.len());
    let prefix = text.get(..loc)?;
    Some(prefix.chars().filter(|c| *c == '\n').count() + 1)
}
