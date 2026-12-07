use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSBezelStyle, NSButton, NSColor, NSFont, NSTextField, NSView};
use objc2_foundation::{NSRect, NSString};

use super::colors;

pub fn paint_opaque(view: &NSView, r: f64, g: f64, b: f64) {
    unsafe {
        view.setWantsLayer(true);
        let layer: Option<&AnyObject> = msg_send![view, layer];
        if let Some(layer) = layer {
            let color = NSColor::colorWithCalibratedRed_green_blue_alpha(r, g, b, 1.0);
            let cg: *const std::ffi::c_void = msg_send![&*color, CGColor];
            let _: () = msg_send![layer, setBackgroundColor: cg];
        }
    }
}

pub fn paint_cream(view: &NSView) {
    paint_opaque(view, 0.96, 0.94, 0.90);
}

pub fn paint_term(view: &NSView) {
    paint_opaque(view, 0.12, 0.14, 0.18);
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
        field.setFont(Some(&NSFont::systemFontOfSize(13.0)));
        field.setTextColor(Some(&colors::ink()));
    }
    field
}

pub fn rounded_button(mtm: MainThreadMarker, title: &str, frame: NSRect) -> Retained<NSButton> {
    let btn = NSButton::alloc(mtm);
    let btn: Retained<NSButton> = unsafe { msg_send![btn, initWithFrame: frame] };
    unsafe {
        btn.setTitle(&NSString::from_str(title));
        btn.setBezelStyle(NSBezelStyle::Rounded);
        btn.setFont(Some(&NSFont::systemFontOfSize(12.0)));
    }
    btn
}
