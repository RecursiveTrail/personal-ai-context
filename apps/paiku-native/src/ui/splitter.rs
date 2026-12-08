//! Thin vertical drag handles between panes (tree | preview | Ghostty / browse).

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{
    define_class, msg_send, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly,
};
use objc2_app_kit::{NSCursor, NSEvent, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::cell::Cell;

use super::theme::Rgb;
use super::widgets::paint_rgb;

pub struct SplitterIvars {
    kind: Cell<i64>,
    target: Cell<Option<*const AnyObject>>,
    last_x: Cell<f64>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "PaikuPaneSplitter"]
    #[ivars = SplitterIvars]
    pub struct PaneSplitter;

    unsafe impl NSObjectProtocol for PaneSplitter {}

    impl PaneSplitter {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.ivars().last_x.set(event.locationInWindow().x);
            unsafe {
                let cursor = NSCursor::columnResizeCursor();
                cursor.set();
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let x = event.locationInWindow().x;
            let dx = x - self.ivars().last_x.get();
            self.ivars().last_x.set(x);
            // Coalesce tiny moves to cut layout thrash during drag.
            if dx.abs() < 1.0 {
                return;
            }
            let Some(t) = self.ivars().target.get() else {
                return;
            };
            if t.is_null() {
                return;
            }
            let kind = self.ivars().kind.get();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                unsafe {
                    let _: () = msg_send![&*t, termSplitDragKind: kind, delta: dx];
                }
            }));
            if result.is_err() {
                eprintln!("paiku splitter mouseDragged panic (suppressed)");
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            if let Some(t) = self.ivars().target.get() {
                if !t.is_null() {
                    let kind = self.ivars().kind.get();
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        unsafe {
                            let _: () = msg_send![&*t, paneSplitDragEndedKind: kind];
                        }
                    }));
                    if result.is_err() {
                        eprintln!("paiku splitter mouseUp panic (suppressed)");
                    }
                }
            }
            unsafe {
                let cursor = NSCursor::arrowCursor();
                cursor.set();
            }
        }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            unsafe {
                let cursor = NSCursor::columnResizeCursor();
                let _: () = msg_send![
                    self,
                    addCursorRect: self.bounds(),
                    cursor: &*cursor
                ];
            }
        }
    }
);

impl PaneSplitter {
    pub fn new(mtm: MainThreadMarker, kind: i64) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(SplitterIvars {
            kind: Cell::new(kind),
            target: Cell::new(None),
            last_x: Cell::new(0.0),
        });
        let this: Retained<Self> = unsafe {
            msg_send![super(this), initWithFrame: NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(6.0, 100.0)
            )]
        };
        unsafe {
            let _: () = msg_send![&*this, setWantsLayer: true];
        }
        this
    }

    pub fn ns(&self) -> &NSView {
        self.as_super()
    }

    pub fn set_target(&self, target: &AnyObject) {
        self.ivars().target.set(Some(target as *const AnyObject));
    }

    pub fn paint(&self, rgb: Rgb) {
        paint_rgb(self.ns(), rgb);
    }
}

pub const SPLIT_TREE: i64 = 1;
pub const SPLIT_PREVIEW: i64 = 2;
/// Skills/Shelves explorer | preview handle.
pub const SPLIT_BROWSE: i64 = 3;
