//! Native Shelves (desk) — shelf list + notes + editor, immediate pack writes.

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
use paiku_host::NoteInput;
use std::sync::Arc;

const SUGGESTED_SHELVES: &[&str] = &[
    "preferences",
    "routines",
    "ai-collaboration",
    "goals",
    "work",
    "personal",
];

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
    empty_panel: Retained<NSView>,
    empty_title: Retained<NSTextField>,
    empty_body: Retained<NSTextView>,
    empty_hint: Retained<NSTextField>,
    btn_create: Retained<NSButton>,
    btn_new_shelf: Retained<NSButton>,
    btn_save: Retained<NSButton>,
    btn_open_shelf: Retained<NSButton>,
    btn_open_note: Retained<NSButton>,
    btn_delete: Retained<NSButton>,
    btn_empty_create: Retained<NSButton>,
    btn_empty_new_shelf: Retained<NSButton>,
    suggested_btns: Vec<Retained<NSButton>>,
    state: Arc<AppState>,
    selected_id: Option<String>,
    selected_shelf: Option<String>,
    shelf_names: Vec<String>,
    note_ids: Vec<String>,
    creating: bool,
    suppress_selection: bool,
}

impl ShelvesController {
    pub fn new(mtm: MainThreadMarker, state: Arc<AppState>, frame: NSRect) -> Self {
        let root = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: frame];
            v
        };
        let heading = label(
            mtm,
            "Shelves",
            NSRect::new(NSPoint::new(tokens::SPACE_4, 0.0), NSSize::new(200.0, 24.0)),
        );
        let btn_create = primary_button(
            mtm,
            "Create note",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(110.0, tokens::CHROME_BTN_H)),
        );
        let btn_new_shelf = primary_button(
            mtm,
            "New shelf",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, tokens::CHROME_BTN_H)),
        );
        let btn_save = primary_button(
            mtm,
            "Save",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(72.0, tokens::CHROME_BTN_H)),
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
            let s: Retained<NSScrollView> = msg_send![
                s,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(180.0, 100.0))
            ];
            configure_scroll_no_hscroll(&s);
            s
        };
        let shelf_list = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![t, initWithFrame: shelf_scroll.bounds()];
            t.setEditable(false);
            t.setSelectable(true);
            t.setFont(Some(&NSFont::systemFontOfSize(tokens::FONT_UI)));
            t
        };
        let note_scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> = msg_send![
                s,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(220.0, 100.0))
            ];
            configure_scroll_no_hscroll(&s);
            s
        };
        let note_list = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![t, initWithFrame: note_scroll.bounds()];
            t.setEditable(false);
            t.setSelectable(true);
            t.setFont(Some(&NSFont::systemFontOfSize(tokens::FONT_UI)));
            t
        };
        let title_field = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> = msg_send![
                f,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(360.0, 24.0))
            ];
            f.setPlaceholderString(Some(&NSString::from_str("Title")));
            f
        };
        let shelf_field = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> = msg_send![
                f,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(360.0, 24.0))
            ];
            f.setPlaceholderString(Some(&NSString::from_str("Shelf")));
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

        let empty_panel = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![
                v,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 300.0))
            ];
            v
        };
        let empty_title = label(
            mtm,
            "Shelves",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(360.0, 28.0)),
        );
        unsafe {
            empty_title.setFont(Some(&NSFont::boldSystemFontOfSize(18.0)));
        }
        let empty_body = unsafe {
            let t = NSTextView::alloc(mtm);
            let t: Retained<NSTextView> = msg_send![
                t,
                initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(360.0, 120.0))
            ];
            t.setEditable(false);
            t.setSelectable(true);
            t.setDrawsBackground(false);
            t.setFont(Some(&NSFont::systemFontOfSize(tokens::FONT_UI)));
            t.setString(&NSString::from_str(
                "Shelves are top-level folders that group your notes (for example preferences or work). Agents search and write context by shelf name.\n\nA shelf appears in the sidebar when it has at least one note. Saving a note into a new shelf name creates that folder automatically.",
            ));
            t
        };
        let empty_hint = label(
            mtm,
            "Or start from a suggested shelf:",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(360.0, 18.0)),
        );
        let btn_empty_create = primary_button(
            mtm,
            "Create note",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(110.0, tokens::CHROME_BTN_H)),
        );
        let btn_empty_new_shelf = primary_button(
            mtm,
            "New shelf",
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, tokens::CHROME_BTN_H)),
        );
        let mut suggested_btns = Vec::new();
        for (i, name) in SUGGESTED_SHELVES.iter().enumerate() {
            let btn = rounded_button(
                mtm,
                name,
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(140.0, 26.0)),
            );
            unsafe {
                btn.setTag(i as isize);
            }
            suggested_btns.push(btn);
        }

        unsafe {
            shelf_scroll.setDocumentView(Some(&shelf_list));
            note_scroll.setDocumentView(Some(&note_list));
            editor_scroll.setDocumentView(Some(&editor));
            empty_panel.addSubview(&empty_title);
            empty_panel.addSubview(&empty_body);
            empty_panel.addSubview(&empty_hint);
            empty_panel.addSubview(&btn_empty_create);
            empty_panel.addSubview(&btn_empty_new_shelf);
            for b in &suggested_btns {
                empty_panel.addSubview(b);
            }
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
            root.addSubview(&empty_panel);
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
            empty_panel,
            empty_title,
            empty_body,
            empty_hint,
            btn_create,
            btn_new_shelf,
            btn_save,
            btn_open_shelf,
            btn_open_note,
            btn_delete,
            btn_empty_create,
            btn_empty_new_shelf,
            suggested_btns,
            state,
            selected_id: None,
            selected_shelf: None,
            shelf_names: Vec::new(),
            note_ids: Vec::new(),
            creating: false,
            suppress_selection: false,
        };
        me.relayout();
        me.reload();
        let soft = get_preset("paiku-soft");
        me.apply_theme(soft, soft);
        me.update_empty_visibility();
        me
    }

    pub fn wire_actions(&self, target: &AnyObject) {
        wire_button(&self.btn_create, target, sel!(shelvesCreate:));
        wire_button(&self.btn_new_shelf, target, sel!(shelvesNewShelf:));
        wire_button(&self.btn_save, target, sel!(shelvesSave:));
        wire_button(&self.btn_open_shelf, target, sel!(shelvesOpenShelf:));
        wire_button(&self.btn_open_note, target, sel!(shelvesOpenSelected:));
        wire_button(&self.btn_delete, target, sel!(shelvesDelete:));
        wire_button(&self.btn_empty_create, target, sel!(shelvesCreate:));
        wire_button(&self.btn_empty_new_shelf, target, sel!(shelvesNewShelf:));
        for b in &self.suggested_btns {
            wire_button(b, target, sel!(shelvesSuggested:));
        }
    }

    pub fn view(&self) -> &NSView {
        &self.root
    }

    pub fn note_list_view(&self) -> &NSTextView {
        &self.note_list
    }

    pub fn set_frame(&mut self, frame: NSRect) {
        unsafe {
            self.root.setFrame(frame);
        }
        self.relayout();
    }

    pub fn apply_theme(&mut self, workbench: &ThemePreset, editor: &ThemePreset) {
        paint_rgb(&self.root, workbench.workbench.canvas);
        paint_rgb(&self.empty_panel, workbench.workbench.surface);
        apply_label_ink(&self.heading, workbench.workbench.ink);
        apply_label_ink(&self.empty_title, workbench.workbench.ink);
        apply_label_ink(&self.empty_hint, workbench.workbench.ink_muted);
        // Empty education body: surface panel + muted ink (not editor chrome).
        unsafe {
            self.empty_body.setDrawsBackground(false);
            self.empty_body
                .setTextColor(Some(&workbench.workbench.ink_muted.ns_color()));
        }
        apply_editor_colors(
            &self.shelf_list,
            editor.editor.background,
            editor.editor.foreground,
        );
        apply_editor_colors(
            &self.note_list,
            editor.editor.background,
            editor.editor.foreground,
        );
        apply_editor_colors(
            &self.editor,
            editor.editor.background,
            editor.editor.foreground,
        );
    }

    pub fn relayout(&mut self) {
        let bounds = unsafe { self.root.bounds() };
        let w = bounds.size.width;
        let h = bounds.size.height;
        let pad = tokens::SPACE_4;
        let top = h - 36.0;
        let tools = h - 70.0;
        let shelf_w = 180.0;
        let note_w = 220.0;
        let gap = tokens::SPACE_3;
        let editor_x = pad + shelf_w + gap + note_w + gap;
        let editor_w = (w - editor_x - pad).max(200.0);
        let lists_h = (h - 100.0).max(80.0);
        unsafe {
            self.heading
                .setFrame(NSRect::new(NSPoint::new(pad, top), NSSize::new(200.0, 24.0)));
            self.btn_create
                .setFrame(NSRect::new(NSPoint::new(pad, tools), NSSize::new(110.0, 28.0)));
            self.btn_new_shelf
                .setFrame(NSRect::new(NSPoint::new(pad + 120.0, tools), NSSize::new(100.0, 28.0)));
            self.btn_save
                .setFrame(NSRect::new(NSPoint::new(pad + 230.0, tools), NSSize::new(72.0, 28.0)));
            self.btn_open_shelf
                .setFrame(NSRect::new(NSPoint::new(pad + 312.0, tools), NSSize::new(100.0, 28.0)));
            self.btn_open_note
                .setFrame(NSRect::new(NSPoint::new(pad + 422.0, tools), NSSize::new(100.0, 28.0)));
            self.btn_delete
                .setFrame(NSRect::new(NSPoint::new(pad + 532.0, tools), NSSize::new(72.0, 28.0)));
            self.shelf_scroll.setFrame(NSRect::new(
                NSPoint::new(pad, pad),
                NSSize::new(shelf_w, lists_h),
            ));
            self.note_scroll.setFrame(NSRect::new(
                NSPoint::new(pad + shelf_w + gap, pad),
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
                NSPoint::new(editor_x, pad),
                NSSize::new(editor_w, (h - 170.0).max(60.0)),
            ));
            // Empty panel occupies the whole detail column (and must stay on top).
            let ep_h = lists_h.max(220.0);
            self.empty_panel.setFrame(NSRect::new(
                NSPoint::new(editor_x, pad),
                NSSize::new(editor_w, ep_h),
            ));
            // Top-down stack so copy + chips stay on-canvas at default window sizes.
            let inset = tokens::SPACE_4;
            let content_w = (editor_w - inset * 2.0).max(160.0);
            let mut y = ep_h - inset - 28.0;
            self.empty_title.setFrame(NSRect::new(
                NSPoint::new(inset, y),
                NSSize::new(content_w, 28.0),
            ));
            y -= tokens::SPACE_3 + 110.0;
            self.empty_body.setFrame(NSRect::new(
                NSPoint::new(inset, y),
                NSSize::new(content_w, 110.0),
            ));
            configure_wrapping_text_view(&self.empty_body, content_w, 0.0);
            y -= tokens::SPACE_3 + 28.0;
            self.btn_empty_create.setFrame(NSRect::new(
                NSPoint::new(inset, y),
                NSSize::new(110.0, 28.0),
            ));
            self.btn_empty_new_shelf.setFrame(NSRect::new(
                NSPoint::new(inset + 120.0, y),
                NSSize::new(100.0, 28.0),
            ));
            y -= tokens::SPACE_3 + 18.0;
            self.empty_hint.setFrame(NSRect::new(
                NSPoint::new(inset, y),
                NSSize::new(content_w, 18.0),
            ));
            y -= tokens::SPACE_2 + 26.0;
            for (i, b) in self.suggested_btns.iter().enumerate() {
                let col = (i % 3) as f64;
                let row = (i / 3) as f64;
                b.setFrame(NSRect::new(
                    NSPoint::new(inset + col * 148.0, y - row * 32.0),
                    NSSize::new(140.0, 26.0),
                ));
            }
            configure_wrapping_text_view(&self.shelf_list, shelf_w, tokens::SPACE_2);
            configure_wrapping_text_view(&self.note_list, note_w, tokens::SPACE_2);
            configure_wrapping_text_view(&self.editor, editor_w, tokens::SPACE_3);
        }
        self.ensure_empty_panel_front();
    }

    fn ensure_empty_panel_front(&self) {
        unsafe {
            if !self.empty_panel.isHidden() {
                self.root.addSubview(&self.empty_panel);
            }
        }
    }

    fn show_editor(&self, show: bool) {
        unsafe {
            self.title_field.setHidden(!show);
            self.shelf_field.setHidden(!show);
            self.editor_scroll.setHidden(!show);
            self.empty_panel.setHidden(show);
            if !show {
                self.root.addSubview(&self.empty_panel);
            }
        }
    }

    fn update_empty_visibility(&mut self) {
        let show_editor = self.selected_id.is_some() || self.creating;
        self.show_editor(show_editor);
    }

    pub fn reload(&mut self) {
        self.suppress_selection = true;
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
        self.suppress_selection = false;
        self.update_empty_visibility();
    }

    pub fn create_note(&mut self, shelf: &str) {
        self.creating = true;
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
            self.creating = false;
            self.title_field
                .setStringValue(&NSString::from_str(&note.title));
            self.shelf_field
                .setStringValue(&NSString::from_str(&note.shelf));
            self.editor.setString(&NSString::from_str(&note.body));
        }
        self.reload();
    }

    pub fn create_suggested(&mut self, index: usize) {
        if let Some(name) = SUGGESTED_SHELVES.get(index) {
            self.shelf_field
                .setStringValue(&NSString::from_str(name));
            self.create_note(name);
        }
    }

    pub fn create_in_new_shelf(&mut self) {
        self.creating = true;
        self.selected_id = None;
        self.title_field
            .setStringValue(&NSString::from_str("Untitled"));
        let shelf = self.shelf_field.stringValue().to_string();
        let shelf = if shelf.trim().is_empty() {
            "new-shelf".to_string()
        } else {
            shelf
        };
        self.shelf_field
            .setStringValue(&NSString::from_str(&shelf));
        self.editor.setString(&NSString::from_str(""));
        self.update_empty_visibility();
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
            self.creating = false;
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
        self.creating = false;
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

    /// Called when note-list selection changes (click → preview).
    pub fn note_selection_changed(&mut self) {
        if self.suppress_selection {
            return;
        }
        self.open_selected_line();
    }

    fn load_note(&mut self, id: &str) {
        if let Some(note) = self.state.host.get_note(id) {
            self.selected_id = Some(note.id);
            self.selected_shelf = Some(note.shelf.clone());
            self.creating = false;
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
        self.creating = false;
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
