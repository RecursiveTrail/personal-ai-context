//! ⌘P Quick Open — floating AppKit panel over the Terminal workspace (no WKWebView).
//!
//! Re-indexes the workspace on each open (capped walk in `paiku_host::workspace_fs`).

use crate::ui::actions::wire_button;
use crate::ui::tokens;
use crate::ui::widgets::{label, paint_cream, paint_rgb, rounded_button};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSButton, NSControl, NSControlTextEditingDelegate, NSEvent, NSEventMask, NSEventModifierFlags,
    NSFont, NSPanel, NSScrollView, NSTextField, NSTextFieldDelegate, NSTextView, NSView, NSWindow,
    NSWindowStyleMask,
};
use std::ptr::NonNull;
use objc2_foundation::{NSNotification, NSPoint, NSRect, NSSize, NSString};
use paiku_host::workspace_fs::{
    filter_quick_open_paths, index_workspace_files, QUICK_OPEN_INDEX_CAP, QUICK_OPEN_SHOW_CAP,
};
use std::cell::{Cell, RefCell};
use std::path::Path;

const PANEL_W: f64 = 520.0;
const PANEL_H: f64 = 360.0;
fn list_row_h() -> f64 {
    (28.0 * crate::ui::tokens::font_ui() / crate::ui::tokens::FONT_UI)
        .round()
        .max(28.0)
}
/// Carbon / AppKit virtual key codes (charactersIgnoringModifiers is empty for many synthetic keys).
const KEY_RETURN: u16 = 36;
const KEY_ESCAPE: u16 = 53;
const KEY_KEYPAD_ENTER: u16 = 76;

struct BridgeIvars {
    owner: Cell<Option<*mut QuickOpenController>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PaikuQuickOpenBridge"]
    #[ivars = BridgeIvars]
    struct QuickOpenBridge;

    unsafe impl NSObjectProtocol for QuickOpenBridge {}

    unsafe impl NSControlTextEditingDelegate for QuickOpenBridge {
        #[unsafe(method(controlTextDidChange:))]
        fn control_text_did_change(&self, _notification: &NSNotification) {
            if let Some(ptr) = self.ivars().owner.get() {
                unsafe {
                    (*ptr).refilter();
                }
            }
        }

        /// Field-editor path: Return / Esc while NSTextField is firstResponder (not firstResponder luck).
        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn control_text_view_do_command_by_selector(
            &self,
            _control: &NSControl,
            _text_view: &NSTextView,
            command_selector: Sel,
        ) -> Bool {
            let Some(ptr) = self.ivars().owner.get() else {
                return Bool::NO;
            };
            unsafe {
                if command_selector == sel!(insertNewline:)
                    || command_selector == sel!(insertNewlineIgnoringFieldEditor:)
                {
                    (*ptr).dispatch_confirm();
                    return Bool::YES;
                }
                if command_selector == sel!(cancelOperation:) {
                    (*ptr).dispatch_cancel();
                    return Bool::YES;
                }
            }
            Bool::NO
        }
    }

    unsafe impl NSTextFieldDelegate for QuickOpenBridge {}
);

impl QuickOpenBridge {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(BridgeIvars {
            owner: Cell::new(None),
        });
        unsafe { msg_send![super(this), init] }
    }
}

pub struct QuickOpenController {
    panel: Retained<NSPanel>,
    search: Retained<NSTextField>,
    empty: Retained<NSTextField>,
    list_host: Retained<NSView>,
    scroll: Retained<NSScrollView>,
    btn_open: Retained<NSButton>,
    btn_cancel: Retained<NSButton>,
    bridge: Retained<QuickOpenBridge>,
    indexed: RefCell<Vec<String>>,
    filtered: RefCell<Vec<String>>,
    selected: Cell<usize>,
    /// Path chosen by Enter / double-click; consumed by AppDelegate.
    pending_path: RefCell<Option<String>>,
    event_monitor: Cell<Option<*mut AnyObject>>,
    target: Cell<Option<*const AnyObject>>,
    mtm: MainThreadMarker,
}

impl QuickOpenController {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(PANEL_W, PANEL_H));
        let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable;
        let panel = unsafe {
            let w = NSPanel::alloc(mtm);
            let w: Retained<NSPanel> = msg_send![
                w,
                initWithContentRect: frame,
                styleMask: style,
                backing: 2usize,
                defer: false
            ];
            w.setTitle(&NSString::from_str("Go to File"));
            let _: () = msg_send![&*w, setFloatingPanel: true];
            let _: () = msg_send![&*w, setBecomesKeyOnlyIfNeeded: false];
            let _: () = msg_send![&*w, setHidesOnDeactivate: true];
            w.setReleasedWhenClosed(false);
            w
        };
        let content = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![v, initWithFrame: frame];
            paint_cream(&v);
            panel.setContentView(Some(&v));
            v
        };

        let search = unsafe {
            let f = NSTextField::alloc(mtm);
            let f: Retained<NSTextField> = msg_send![
                f,
                initWithFrame: NSRect::new(
                    NSPoint::new(tokens::SPACE_4, PANEL_H - 52.0),
                    NSSize::new(PANEL_W - 32.0, 28.0)
                )
            ];
            f.setPlaceholderString(Some(&NSString::from_str("Type a file path…")));
            f.setFont(Some(&NSFont::systemFontOfSize(tokens::font_ui())));
            f
        };

        let empty = label(
            mtm,
            "Open a Terminal folder first",
            NSRect::new(
                NSPoint::new(tokens::SPACE_4, PANEL_H / 2.0 - 12.0),
                NSSize::new(PANEL_W - 32.0, 24.0),
            ),
        );

        let scroll = unsafe {
            let s = NSScrollView::alloc(mtm);
            let s: Retained<NSScrollView> = msg_send![
                s,
                initWithFrame: NSRect::new(
                    NSPoint::new(tokens::SPACE_3, 48.0),
                    NSSize::new(PANEL_W - 24.0, PANEL_H - 110.0)
                )
            ];
            s.setBorderType(objc2_app_kit::NSBorderType::NoBorder);
            s.setHasVerticalScroller(true);
            s.setHasHorizontalScroller(false);
            s.setAutohidesScrollers(true);
            s
        };
        let list_host = unsafe {
            let v = NSView::alloc(mtm);
            let v: Retained<NSView> = msg_send![
                v,
                initWithFrame: NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(PANEL_W - 24.0, 40.0)
                )
            ];
            paint_cream(&v);
            scroll.setDocumentView(Some(&*v));
            v
        };

        let btn_open = rounded_button(
            mtm,
            "Open",
            NSRect::new(
                NSPoint::new(PANEL_W - 160.0, 12.0),
                NSSize::new(64.0, tokens::CHROME_BTN_H),
            ),
        );
        let btn_cancel = rounded_button(
            mtm,
            "Cancel",
            NSRect::new(
                NSPoint::new(PANEL_W - 88.0, 12.0),
                NSSize::new(72.0, tokens::CHROME_BTN_H),
            ),
        );
        unsafe {
            btn_cancel.setKeyEquivalent(&NSString::from_str("\u{1b}"));
            // Keep Return key equivalent as backup; field-editor Enter is handled via
            // control:textView:doCommandBySelector: (NSTextField eats Return otherwise).
            btn_open.setKeyEquivalent(&NSString::from_str("\r"));
            // Controllers are created at launch — stay hidden until show() (QA: no early CG window).
            panel.orderOut(None);
        }

        let bridge = QuickOpenBridge::new(mtm);

        unsafe {
            content.addSubview(&search);
            content.addSubview(&empty);
            content.addSubview(&scroll);
            content.addSubview(&btn_open);
            content.addSubview(&btn_cancel);
            search.setDelegate(Some(ProtocolObject::from_ref(&*bridge)));
        }

        Self {
            panel,
            search,
            empty,
            list_host,
            scroll,
            btn_open,
            btn_cancel,
            bridge,
            indexed: RefCell::new(Vec::new()),
            filtered: RefCell::new(Vec::new()),
            selected: Cell::new(0),
            pending_path: RefCell::new(None),
            event_monitor: Cell::new(None),
            target: Cell::new(None),
            mtm,
        }
    }

    pub fn wire_actions(&self, target: &AnyObject) {
        self.target.set(Some(target as *const AnyObject));
        wire_button(&self.btn_open, target, sel!(quickOpenConfirm:));
        wire_button(&self.btn_cancel, target, sel!(quickOpenCancel:));
        // Bridge → self for filter; row buttons target AppDelegate.
        let owner = self as *const QuickOpenController as *mut QuickOpenController;
        self.bridge.ivars().owner.set(Some(owner));
    }

    pub fn is_visible(&self) -> bool {
        unsafe { self.panel.isVisible() }
    }

    /// Invoke AppDelegate confirm (same path as Enter / Open button).
    fn dispatch_confirm(&self) {
        if let Some(target) = self.target.get() {
            unsafe {
                let _: () = msg_send![&*target, quickOpenConfirm: Option::<&AnyObject>::None];
            }
        }
    }

    /// Invoke AppDelegate cancel (same path as Esc / Cancel button).
    fn dispatch_cancel(&self) {
        if let Some(target) = self.target.get() {
            unsafe {
                let _: () = msg_send![&*target, quickOpenCancel: Option::<&AnyObject>::None];
            }
        } else {
            self.hide();
        }
    }

    /// Dev/QA smoke: stage a relative path as the pending confirm selection.
    pub fn stage_path_for_confirm(&self, relative: &str) -> bool {
        let norm = relative.replace('\\', "/");
        let indexed = self.indexed.borrow();
        if !indexed.iter().any(|p| p == &norm) {
            // Allow staging even if not in index (smoke fixtures).
            drop(indexed);
            *self.pending_path.borrow_mut() = Some(norm);
            return true;
        }
        drop(indexed);
        *self.pending_path.borrow_mut() = Some(norm);
        true
    }

    /// Show panel; re-index workspace when `cwd` is Some. Empty-state when None (FR1).
    pub fn show(&self, parent: &NSWindow, cwd: Option<&Path>) {
        self.search
            .setFont(Some(&NSFont::systemFontOfSize(tokens::font_ui())));
        *self.pending_path.borrow_mut() = None;
        self.search.setStringValue(&NSString::from_str(""));
        self.selected.set(0);

        match cwd {
            Some(root) => {
                let indexed = index_workspace_files(root, QUICK_OPEN_INDEX_CAP);
                *self.indexed.borrow_mut() = indexed;
                unsafe {
                    self.empty.setHidden(true);
                    self.scroll.setHidden(false);
                }
                self.refilter();
            }
            None => {
                *self.indexed.borrow_mut() = Vec::new();
                *self.filtered.borrow_mut() = Vec::new();
                unsafe {
                    self.empty.setStringValue(&NSString::from_str(
                        "Open a Terminal folder first",
                    ));
                    self.empty.setHidden(false);
                    self.scroll.setHidden(true);
                }
                self.clear_rows();
            }
        }

        unsafe {
            let parent_frame = parent.frame();
            let x = parent_frame.origin.x
                + ((parent_frame.size.width - PANEL_W) / 2.0).max(0.0);
            let y = parent_frame.origin.y
                + ((parent_frame.size.height - PANEL_H) / 2.0).max(40.0);
            self.panel.setFrame_display(
                NSRect::new(NSPoint::new(x, y), NSSize::new(PANEL_W, PANEL_H)),
                true,
            );
            parent.addChildWindow_ordered(&self.panel, objc2_app_kit::NSWindowOrderingMode::Above);
            self.panel.makeKeyAndOrderFront(None);
            // NSResponder.becomeFirstResponder returns Bool — never msg_send as ().
            let _accepted = self.panel.makeFirstResponder(Some(self.search.as_ref()));
        }
        self.install_key_monitor();
    }

    pub fn hide(&self) {
        self.remove_key_monitor();
        unsafe {
            let parent = self.panel.parentWindow();
            if let Some(ref p) = parent {
                p.removeChildWindow(&self.panel);
            }
            self.panel.orderOut(None);
            if let Some(ref p) = parent {
                p.makeKeyAndOrderFront(None);
            }
        }
    }

    pub fn take_pending_path(&self) -> Option<String> {
        self.pending_path.borrow_mut().take()
    }

    /// Confirm current selection (or consume a pending pick) and hide.
    pub fn confirm_and_take(&self) -> Option<String> {
        if let Some(path) = self.pending_path.borrow_mut().take() {
            self.hide();
            return Some(path);
        }
        let filtered = self.filtered.borrow();
        if filtered.is_empty() {
            drop(filtered);
            self.hide();
            return None;
        }
        let idx = self.selected.get().min(filtered.len() - 1);
        let path = filtered[idx].clone();
        drop(filtered);
        self.hide();
        Some(path)
    }

    pub fn pick_row(&self, one_based: isize) {
        if one_based <= 0 {
            return;
        }
        let idx = (one_based as usize) - 1;
        let filtered = self.filtered.borrow();
        if idx >= filtered.len() {
            return;
        }
        let path = filtered[idx].clone();
        drop(filtered);
        *self.pending_path.borrow_mut() = Some(path);
    }

    pub fn move_selection(&self, delta: isize) {
        let len = self.filtered.borrow().len();
        if len == 0 {
            return;
        }
        let cur = self.selected.get() as isize;
        let next = (cur + delta).rem_euclid(len as isize) as usize;
        self.selected.set(next);
        self.rebuild_rows();
    }

    fn refilter(&self) {
        let query = self.search.stringValue().to_string();
        let indexed = self.indexed.borrow();
        if indexed.is_empty() && query.is_empty() {
            // Still empty workspace case handled in show().
        }
        let hits: Vec<String> = filter_quick_open_paths(&indexed, &query, QUICK_OPEN_SHOW_CAP)
            .into_iter()
            .map(|s| s.to_string())
            .collect();
        drop(indexed);
        let empty_msg = if hits.is_empty() {
            if self.indexed.borrow().is_empty() {
                "Open a Terminal folder first"
            } else {
                "No matching files"
            }
        } else {
            ""
        };
        *self.filtered.borrow_mut() = hits;
        self.selected.set(0);
        if empty_msg.is_empty() {
            unsafe {
                self.empty.setHidden(true);
                self.scroll.setHidden(false);
            }
        } else {
            unsafe {
                self.empty.setStringValue(&NSString::from_str(empty_msg));
                self.empty.setHidden(false);
                // Keep scroll visible when workspace exists but filter empty.
                let hide_list = self.indexed.borrow().is_empty();
                self.scroll.setHidden(hide_list);
            }
        }
        self.rebuild_rows();
    }

    fn clear_rows(&self) {
        unsafe {
            let subviews = self.list_host.subviews();
            for v in subviews.iter() {
                v.removeFromSuperview();
            }
        }
    }

    fn rebuild_rows(&self) {
        self.clear_rows();
        let filtered = self.filtered.borrow().clone();
        let selected = self.selected.get();
        let row_count = filtered.len().max(1);
        let content_h = (row_count as f64 * list_row_h()).max(list_row_h());
        let width = PANEL_W - 24.0;
        unsafe {
            self.list_host.setFrame(NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(width, content_h),
            ));
        }
        for (i, path) in filtered.iter().enumerate() {
            let y = content_h - ((i as f64 + 1.0) * list_row_h());
            let title = if i == selected {
                format!("● {path}")
            } else {
                format!("  {path}")
            };
            let btn = rounded_button(
                self.mtm,
                &title,
                NSRect::new(NSPoint::new(4.0, y), NSSize::new(width - 8.0, list_row_h() - 2.0)),
            );
            unsafe {
                btn.setTag((i as isize) + 1);
                btn.setFont(Some(&NSFont::systemFontOfSize(tokens::font_small())));
                if i == selected {
                    paint_rgb(
                        btn.as_ref(),
                        crate::ui::theme::Rgb {
                            r: tokens::CREAM_DARK_R,
                            g: tokens::CREAM_DARK_G,
                            b: tokens::CREAM_DARK_B,
                        },
                    );
                }
                if let Some(target) = self.target.get() {
                    btn.setTarget(Some(&*target));
                    btn.setAction(Some(sel!(quickOpenPickRow:)));
                }
                self.list_host.addSubview(&btn);
            }
        }
        let _ = &self.scroll;
    }

    fn install_key_monitor(&self) {
        self.remove_key_monitor();
        let owner = self as *const QuickOpenController as usize;
        let monitor = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(
                NSEventMask::KeyDown,
                &block2::RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
                    let ev = event.as_ref();
                    let ctrl = owner as *mut QuickOpenController;
                    if ctrl.is_null() {
                        return event.as_ptr();
                    }
                    let key = ev
                        .charactersIgnoringModifiers()
                        .map(|s| s.to_string())
                        .unwrap_or_default();
                    let flags = ev.modifierFlags();
                    // Leave Cmd chords alone (incl. Cmd+V paste into the search field).
                    if flags.contains(NSEventModifierFlags::Command) {
                        return event.as_ptr();
                    }
                    let code = ev.keyCode();
                    // Prefer keyCode — synthetic/CGEvent keys often have empty characters.
                    if code == KEY_ESCAPE || key == "\u{1b}" {
                        (*ctrl).dispatch_cancel();
                        return std::ptr::null_mut();
                    }
                    if code == KEY_RETURN || code == KEY_KEYPAD_ENTER || key == "\r" || key == "\n"
                    {
                        (*ctrl).dispatch_confirm();
                        return std::ptr::null_mut();
                    }
                    // Down=125, Up=126
                    if code == 125 {
                        (*ctrl).move_selection(1);
                        std::ptr::null_mut()
                    } else if code == 126 {
                        (*ctrl).move_selection(-1);
                        std::ptr::null_mut()
                    } else {
                        event.as_ptr()
                    }
                }),
            )
        };
        if let Some(m) = monitor {
            self.event_monitor
                .set(Some(Retained::into_raw(m) as *mut AnyObject));
        }
    }

    fn remove_key_monitor(&self) {
        if let Some(raw) = self.event_monitor.take() {
            unsafe {
                let retained: Retained<AnyObject> = Retained::from_raw(raw).unwrap();
                NSEvent::removeMonitor(&retained);
            }
        }
    }
}

impl Drop for QuickOpenController {
    fn drop(&mut self) {
        self.remove_key_monitor();
    }
}
