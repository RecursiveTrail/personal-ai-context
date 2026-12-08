//! Thin vertical drag handles between panes (tree | preview | Ghostty / browse).

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{
    define_class, msg_send, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly,
};
use objc2_app_kit::{NSBezierPath, NSCursor, NSEvent, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::cell::Cell;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

use super::theme::Rgb;

/// Visible + hit width (pt). Must stay ≥6; 10pt is grab-friendly over Ghostty edges.
pub const SPLIT_HIT_W: f64 = 10.0;

/// Log once per process when a drag is ignored (missing target / empty frame).
static SPLITTER_IGNORE_LOGGED: AtomicBool = AtomicBool::new(false);
static SPLITTER_MOUSE_DOWN_LOGGED: AtomicBool = AtomicBool::new(false);

pub struct SplitterIvars {
    kind: Cell<i64>,
    target: Cell<Option<*const AnyObject>>,
    last_x: Cell<f64>,
    line_color: Cell<Rgb>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "PaikuPaneSplitter"]
    #[ivars = SplitterIvars]
    pub struct PaneSplitter;

    unsafe impl NSObjectProtocol for PaneSplitter {}

    impl PaneSplitter {
        #[unsafe(method(isOpaque))]
        fn is_opaque(&self) -> bool {
            false
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let bounds = self.ns().bounds();
            let c = self.ivars().line_color.get();
            let line = c.ns_color();
            line.setFill();
            let lx = ((bounds.size.width - 1.0) * 0.5).floor();
            unsafe {
                let _: () = msg_send![
                    objc2::class!(NSBezierPath),
                    fillRect: NSRect::new(NSPoint::new(lx, 0.0), NSSize::new(1.0, bounds.size.height))
                ];
            }
            if bounds.size.height >= 36.0 {
                let grab = Rgb {
                    r: (c.r * 0.85).clamp(0.0, 1.0),
                    g: (c.g * 0.85).clamp(0.0, 1.0),
                    b: (c.b * 0.85).clamp(0.0, 1.0),
                };
                grab.ns_color().setFill();
                let gx = ((bounds.size.width - 2.0) * 0.5).floor();
                let gy = ((bounds.size.height - 18.0) * 0.5).floor();
                let pill = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                    NSRect::new(NSPoint::new(gx, gy), NSSize::new(2.0, 18.0)),
                    1.0,
                    1.0,
                );
                pill.fill();
            }
        }
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.ivars().last_x.set(event.locationInWindow().x);
            if SPLITTER_MOUSE_DOWN_LOGGED
                .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                eprintln!(
                    "paiku splitter mouseDown kind={} win_x={:.1}",
                    self.ivars().kind.get(),
                    event.locationInWindow().x
                );
            }
            unsafe {
                let cursor = NSCursor::columnResizeCursor();
                cursor.set();
            }
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: &NSEvent) -> bool {
            true
        }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            false
        }

        /// Prefer ourselves for any point in our (superview) frame — avoid falling
        /// through to Ghostty/preview under a thin handle.
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> *mut NSView {
            let ns = self.ns();
            if ns.isHidden() {
                return ptr::null_mut();
            }
            let f = ns.frame();
            let inside = point.x >= f.origin.x
                && point.y >= f.origin.y
                && point.x < f.origin.x + f.size.width
                && point.y < f.origin.y + f.size.height;
            if !inside {
                return ptr::null_mut();
            }
            ns as *const _ as *mut NSView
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
                log_splitter_ignored("no_target", self.ivars().kind.get());
                return;
            };
            if t.is_null() {
                log_splitter_ignored("null_target", self.ivars().kind.get());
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
            line_color: Cell::new(Rgb {
                r: 0.84,
                g: 0.81,
                b: 0.75,
            }),
        });
        let this: Retained<Self> = unsafe {
            msg_send![super(this), initWithFrame: NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(SPLIT_HIT_W, 100.0)
            )]
        };
        this
    }

    pub fn ns(&self) -> &NSView {
        self.as_super()
    }

    pub fn set_target(&self, target: &AnyObject) {
        self.ivars().target.set(Some(target as *const AnyObject));
    }

    pub fn paint(&self, rgb: Rgb) {
        self.ivars().line_color.set(rgb);
        unsafe {
            self.ns().setNeedsDisplay(true);
        }
    }

    /// Keep the handle above sibling chrome so outline/preview cannot bury the target.
    pub fn bring_to_front(&self) {
        unsafe {
            if let Some(super_v) = self.ns().superview() {
                super_v.addSubview(self.ns());
            }
        }
    }

    /// Host on the window content view (above Ghostty Metal host) and set frame.
    /// Ghostty `addSubview` on content would otherwise sit above Terminal-local handles.
    pub fn attach_on_content(&self, content: &NSView, frame: NSRect, hidden: bool) {
        unsafe {
            let ns = self.ns();
            let needs = ns.superview().as_deref() != Some(content);
            if needs {
                content.addSubview(ns);
            }
            ns.setFrame(frame);
            ns.setHidden(hidden);
            // Always raise after Ghostty layout_active re-adds the Metal host.
            content.addSubview(ns);
        }
    }

    /// Midpoint of this splitter in Cocoa screen coordinates (origin bottom-left).
    pub fn mid_point_on_screen(&self) -> Option<(f64, f64)> {
        unsafe {
            let ns = self.ns();
            let b = ns.bounds();
            let mid = NSPoint::new(
                b.origin.x + b.size.width * 0.5,
                b.origin.y + b.size.height * 0.5,
            );
            let win_pt = ns.convertPoint_toView(mid, None);
            let window = ns.window()?;
            let screen = window.convertPointToScreen(win_pt);
            Some((screen.x, screen.y))
        }
    }
}

fn log_splitter_ignored(reason: &str, kind: i64) {
    if SPLITTER_IGNORE_LOGGED
        .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
        .is_ok()
    {
        eprintln!("paiku splitter drag ignored reason={reason} kind={kind}");
    }
}

pub const SPLIT_TREE: i64 = 1;
pub const SPLIT_PREVIEW: i64 = 2;
/// Skills/Shelves explorer | preview handle.
pub const SPLIT_BROWSE: i64 = 3;
