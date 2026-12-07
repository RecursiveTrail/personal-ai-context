use objc2::encode::{Encoding, RefEncode};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBezelStyle, NSButton, NSColor, NSFont, NSImage, NSScrollView, NSTextField, NSTextView, NSView,
};
use objc2_foundation::{NSRect, NSSize, NSString};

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
        field.setFont(Some(&NSFont::systemFontOfSize(tokens::FONT_UI)));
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
        btn.setFont(Some(&NSFont::systemFontOfSize(tokens::FONT_UI)));
        btn.setContentTintColor(Some(&colors::ink()));
    }
    btn
}

pub fn rounded_button(mtm: MainThreadMarker, title: &str, frame: NSRect) -> Retained<NSButton> {
    chrome_button(mtm, title, frame)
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

/// Explorer Collapse (◀) vs Expand (▶) icons.
pub fn apply_explorer_collapse_icon(btn: &NSButton, collapsed: bool) {
    if collapsed {
        apply_symbol_icon(btn, "chevron.right", "Expand explorer");
    } else {
        apply_symbol_icon(btn, "chevron.left", "Collapse explorer");
    }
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
