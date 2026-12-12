use objc2::encode::{Encoding, RefEncode};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send, MainThreadMarker, MainThreadOnly};
// `class!` / `AnyObject` used by dock template NSImage alloc.
use objc2_app_kit::{
    NSBezelStyle, NSBezierPath, NSButton, NSColor, NSFont, NSImage, NSScrollView, NSTextField,
    NSTextView, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use super::colors;
use super::theme::Rgb;
use super::tokens;

/// Opaque CFType stub so `msg_send![color, CGColor]` matches AppKit's encoding.
#[repr(C)]
struct CgColor {
    _priv: [u8; 0],
}

// SAFETY: CGColor is a CFType referenced by pointer only.
unsafe impl RefEncode for CgColor {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGColor", &[]));
}

pub fn paint_opaque(view: &NSView, r: f64, g: f64, b: f64) {
    unsafe {
        view.setWantsLayer(true);
        let layer: Option<&AnyObject> = msg_send![view, layer];
        if let Some(layer) = layer {
            let color = NSColor::colorWithCalibratedRed_green_blue_alpha(r, g, b, 1.0);
            let cg: Option<&CgColor> = msg_send![&*color, CGColor];
            let _: () = msg_send![layer, setBackgroundColor: cg];
        }
    }
}

/// Filled capsule / pill (circular ends): `cornerRadius = height/2`.
pub fn paint_pill(view: &NSView, rgb: Rgb, height: f64) {
    paint_pill_styled(view, rgb, None, height);
}

/// Capsule / pill with optional 1pt border.
pub fn paint_pill_styled(view: &NSView, rgb: Rgb, border: Option<Rgb>, height: f64) {
    let radius = (height * 0.5).max(1.0);
    unsafe {
        view.setWantsLayer(true);
        let layer: Option<&AnyObject> = msg_send![view, layer];
        if let Some(layer) = layer {
            let color =
                NSColor::colorWithCalibratedRed_green_blue_alpha(rgb.r, rgb.g, rgb.b, 1.0);
            let cg: Option<&CgColor> = msg_send![&*color, CGColor];
            let _: () = msg_send![layer, setBackgroundColor: cg];
            let _: () = msg_send![layer, setCornerRadius: radius];
            let _: () = msg_send![layer, setMasksToBounds: true];
            if let Some(b) = border {
                let bc = NSColor::colorWithCalibratedRed_green_blue_alpha(b.r, b.g, b.b, 1.0);
                let bcg: Option<&CgColor> = msg_send![&*bc, CGColor];
                let _: () = msg_send![layer, setBorderColor: bcg];
                let _: () = msg_send![layer, setBorderWidth: 1.0_f64];
            } else {
                let _: () = msg_send![layer, setBorderWidth: 0.0_f64];
            }
        }
    }
}

/// Soft outline pill for inactive chrome tabs (subtle fill + rounded ends).
pub fn paint_pill_quiet(view: &NSView, fill: Rgb, height: f64) {
    paint_pill(view, fill, height);
}

/// 1pt hairline divider view.
pub fn hairline(mtm: MainThreadMarker, frame: NSRect, rgb: Rgb) -> Retained<NSView> {
    let v = unsafe {
        let v = NSView::alloc(mtm);
        let v: Retained<NSView> = msg_send![v, initWithFrame: frame];
        v
    };
    paint_rgb(&v, rgb);
    v
}

/// Paint a rounded card container (e.g. MCP prompt/JSON cards) with 1pt border.
pub fn paint_card(view: &NSView, fill: Rgb, border: Rgb, radius: f64) {
    unsafe {
        view.setWantsLayer(true);
        let layer: Option<&AnyObject> = msg_send![view, layer];
        if let Some(layer) = layer {
            let fc = NSColor::colorWithCalibratedRed_green_blue_alpha(fill.r, fill.g, fill.b, 1.0);
            let fcg: Option<&CgColor> = msg_send![&*fc, CGColor];
            let bc =
                NSColor::colorWithCalibratedRed_green_blue_alpha(border.r, border.g, border.b, 1.0);
            let bcg: Option<&CgColor> = msg_send![&*bc, CGColor];
            let _: () = msg_send![layer, setBackgroundColor: fcg];
            let _: () = msg_send![layer, setBorderColor: bcg];
            let _: () = msg_send![layer, setBorderWidth: 1.0_f64];
            let _: () = msg_send![layer, setCornerRadius: radius];
            let _: () = msg_send![layer, setMasksToBounds: true];
        }
    }
}

pub fn paint_cream(view: &NSView) {
    paint_opaque(view, tokens::CREAM_R, tokens::CREAM_G, tokens::CREAM_B);
}

pub fn paint_term(view: &NSView) {
    paint_opaque(view, tokens::TERM_R, tokens::TERM_G, tokens::TERM_B);
}

pub fn label(mtm: MainThreadMarker, text: &str, frame: NSRect) -> Retained<NSTextField> {
    let field = NSTextField::alloc(mtm);
    let field: Retained<NSTextField> = unsafe { msg_send![field, initWithFrame: frame] };
    unsafe {
        field.setStringValue(&NSString::from_str(text));
        field.setBezeled(false);
        field.setDrawsBackground(false);
        field.setEditable(false);
        field.setSelectable(false);
        field.setFont(Some(&super::fonts::ui_font(tokens::FONT_UI)));
        field.setTextColor(Some(&colors::ink()));
    }
    field
}

/// Soft text control — matches Paiku deskNav links, not stacked system pills.
pub fn chrome_button(mtm: MainThreadMarker, title: &str, frame: NSRect) -> Retained<NSButton> {
    let btn = NSButton::alloc(mtm);
    let btn: Retained<NSButton> = unsafe { msg_send![btn, initWithFrame: frame] };
    unsafe {
        btn.setTitle(&NSString::from_str(title));
        btn.setBezelStyle(NSBezelStyle::Inline);
        btn.setBordered(false);
        btn.setFont(Some(&super::fonts::ui_font(tokens::FONT_UI)));
        btn.setContentTintColor(Some(&colors::ink()));
    }
    btn
}

pub fn rounded_button(mtm: MainThreadMarker, title: &str, frame: NSRect) -> Retained<NSButton> {
    chrome_button(mtm, title, frame)
}

/// Capsule route / session tab control (circular ends via layer corner radius).
pub fn pill_button(mtm: MainThreadMarker, title: &str, frame: NSRect) -> Retained<NSButton> {
    let btn = chrome_button(mtm, title, frame);
    let h = frame.size.height.max(1.0);
    paint_pill(
        btn.as_ref(),
        Rgb {
            r: tokens::CREAM_R,
            g: tokens::CREAM_G,
            b: tokens::CREAM_B,
        },
        h,
    );
    btn
}

/// Style a top-level route pill: high-contrast INK fill when selected, quiet cream when inactive.
pub fn style_pill_tab(btn: &NSButton, selected: bool, ink: Rgb, muted: Rgb, surface: Rgb) {
    let h = unsafe { btn.frame().size.height }.max(22.0);
    let view: &NSView = btn;
    if selected {
        unsafe {
            btn.setFont(Some(&super::fonts::ui_font_bold(tokens::font_ui())));
        }
        tint_chrome_button(btn, surface);
        paint_pill_styled(view, ink, None, h);
    } else {
        unsafe {
            btn.setFont(Some(&super::fonts::ui_font(tokens::font_ui())));
        }
        tint_chrome_button(btn, muted);
        let quiet = Rgb {
            r: (surface.r * 0.94 + ink.r * 0.06).clamp(0.0, 1.0),
            g: (surface.g * 0.94 + ink.g * 0.06).clamp(0.0, 1.0),
            b: (surface.b * 0.94 + ink.b * 0.06).clamp(0.0, 1.0),
        };
        paint_pill_styled(view, quiet, None, h);
    }
}

/// Style a Terminal session/preview tab pill: warm CREAM_DARK + 1pt border when active
/// (visually subordinate to the solid INK route pill).
pub fn style_session_pill(btn: &NSButton, selected: bool, ink: Rgb, muted: Rgb, surface: Rgb) {
    let h = unsafe { btn.frame().size.height }.max(20.0);
    let view: &NSView = btn;
    if selected {
        unsafe {
            btn.setFont(Some(&super::fonts::ui_font_bold(tokens::font_tree())));
        }
        tint_chrome_button(btn, ink);
        let fill = Rgb {
            r: (surface.r * 0.91 + ink.r * 0.09).clamp(0.0, 1.0),
            g: (surface.g * 0.91 + ink.g * 0.09).clamp(0.0, 1.0),
            b: (surface.b * 0.91 + ink.b * 0.09).clamp(0.0, 1.0),
        };
        let border = Rgb {
            r: (surface.r * 0.80 + ink.r * 0.20).clamp(0.0, 1.0),
            g: (surface.g * 0.80 + ink.g * 0.20).clamp(0.0, 1.0),
            b: (surface.b * 0.80 + ink.b * 0.20).clamp(0.0, 1.0),
        };
        paint_pill_styled(view, fill, Some(border), h);
    } else {
        unsafe {
            btn.setFont(Some(&super::fonts::ui_font(tokens::font_tree())));
        }
        tint_chrome_button(btn, muted);
        let quiet = Rgb {
            r: (surface.r * 0.96 + ink.r * 0.04).clamp(0.0, 1.0),
            g: (surface.g * 0.96 + ink.g * 0.04).clamp(0.0, 1.0),
            b: (surface.b * 0.96 + ink.b * 0.04).clamp(0.0, 1.0),
        };
        paint_pill_styled(view, quiet, None, h);
    }
}

/// Icon-only chrome button (SF Symbol). Falls back to a short title if the symbol is missing.
pub fn icon_button(
    mtm: MainThreadMarker,
    symbol: &str,
    accessibility: &str,
    frame: NSRect,
) -> Retained<NSButton> {
    let btn = chrome_button(mtm, "", frame);
    apply_symbol_icon(&btn, symbol, accessibility);
    btn
}

pub fn apply_symbol_icon(btn: &NSButton, symbol: &str, accessibility: &str) {
    unsafe {
        let img: Option<Retained<NSImage>> = msg_send![
            class!(NSImage),
            imageWithSystemSymbolName: &*NSString::from_str(symbol),
            accessibilityDescription: &*NSString::from_str(accessibility)
        ];
        btn.setTitle(&NSString::from_str(""));
        btn.setImage(img.as_deref());
        // NSImageOnly = 2
        let _: () = msg_send![btn, setImagePosition: 2u64];
        let _: () = msg_send![btn, setToolTip: &*NSString::from_str(accessibility)];
    }
}

/// Explorer Collapse (`dock_to_left`) vs Expand (`dock_to_right`) — Material-style templates.
pub fn apply_explorer_collapse_icon(btn: &NSButton, collapsed: bool) {
    let (img, tip) = if collapsed {
        (dock_template_image(false), "Expand explorer")
    } else {
        (dock_template_image(true), "Collapse explorer")
    };
    unsafe {
        btn.setTitle(&NSString::from_str(""));
        btn.setImage(Some(&img));
        let _: () = msg_send![btn, setImagePosition: 2u64]; // NSImageOnly
        let _: () = msg_send![btn, setToolTip: &*NSString::from_str(tip)];
    }
}

/// Drawn Material-like dock_to_left (`to_left=true`) / dock_to_right template (18×18).
fn dock_template_image(to_left: bool) -> Retained<NSImage> {
    let size = NSSize::new(18.0, 18.0);
    let img = unsafe {
        let alloc: *mut AnyObject = msg_send![class!(NSImage), alloc];
        let init: *mut AnyObject = msg_send![alloc, initWithSize: size];
        Retained::<NSImage>::from_raw(init as *mut NSImage).expect("NSImage initWithSize")
    };
    unsafe {
        let _: () = msg_send![&*img, lockFocus];
    }
    // Outer rounded rect (panel)
    let frame = NSRect::new(NSPoint::new(1.5, 1.5), NSSize::new(15.0, 15.0));
    let path = unsafe { NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(frame, 2.0, 2.0) };
    unsafe {
        NSColor::blackColor().setStroke();
        path.setLineWidth(1.25);
        path.stroke();
    }
    // Docked strip on left or right
    let strip = if to_left {
        NSRect::new(NSPoint::new(2.5, 2.5), NSSize::new(4.5, 13.0))
    } else {
        NSRect::new(NSPoint::new(11.0, 2.5), NSSize::new(4.5, 13.0))
    };
    unsafe {
        NSColor::blackColor().setFill();
        let fill = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(strip, 1.0, 1.0);
        fill.fill();
        let _: () = msg_send![&*img, unlockFocus];
        let _: () = msg_send![&*img, setTemplate: true];
    }
    img
}

/// Primary action control — clearer bezel for Copy / Save / Create.
pub fn primary_button(mtm: MainThreadMarker, title: &str, frame: NSRect) -> Retained<NSButton> {
    let btn = NSButton::alloc(mtm);
    let btn: Retained<NSButton> = unsafe { msg_send![btn, initWithFrame: frame] };
    unsafe {
        btn.setTitle(&NSString::from_str(title));
        btn.setBezelStyle(NSBezelStyle::Rounded);
        btn.setBordered(true);
        btn.setFont(Some(&NSFont::systemFontOfSize(tokens::FONT_UI)));
    }
    btn
}

pub fn paint_rgb(view: &NSView, rgb: Rgb) {
    paint_opaque(view, rgb.r, rgb.g, rgb.b);
}

/// No horizontal scroller; vertical only. Call after creating scroll views.
pub fn configure_scroll_no_hscroll(scroll: &NSScrollView) {
    unsafe {
        scroll.setHasHorizontalScroller(false);
        scroll.setHasVerticalScroller(true);
        scroll.setAutohidesScrollers(true);
    }
}

/// Wrap text to scroll width and inset content for readability.
pub fn configure_wrapping_text_view(tv: &NSTextView, width: f64, inset: f64) {
    let w = width.max(40.0);
    unsafe {
        let _: () = msg_send![tv, setHorizontallyResizable: false];
        let _: () = msg_send![tv, setVerticallyResizable: true];
        let _: () = msg_send![tv, setAutoresizingMask: 18u64];
        let container: Option<&AnyObject> = msg_send![tv, textContainer];
        if let Some(container) = container {
            let _: () = msg_send![container, setWidthTracksTextView: true];
            let _: () = msg_send![container, setContainerSize: NSSize::new(w, f64::MAX)];
        }
        let _: () = msg_send![tv, setTextContainerInset: NSSize::new(inset, inset)];
        let _: () = msg_send![tv, setMaxSize: NSSize::new(f64::MAX, f64::MAX)];
        let _: () = msg_send![tv, setMinSize: NSSize::new(0.0, 0.0)];
    }
}

pub fn apply_editor_colors(tv: &NSTextView, bg: Rgb, fg: Rgb) {
    let bg_c = bg.ns_color();
    let fg_c = fg.ns_color();
    tv.setDrawsBackground(true);
    tv.setBackgroundColor(&bg_c);
    tv.setTextColor(Some(&fg_c));
    tv.setInsertionPointColor(Some(&fg_c));
}

pub fn apply_label_ink(field: &NSTextField, ink: Rgb) {
    unsafe {
        field.setTextColor(Some(&ink.ns_color()));
    }
}

pub fn tint_chrome_button(btn: &NSButton, ink: Rgb) {
    unsafe {
        btn.setContentTintColor(Some(&ink.ns_color()));
    }
}
