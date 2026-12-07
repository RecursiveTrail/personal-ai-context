//! Shared AppKit action wiring helpers.

use objc2::runtime::{AnyObject, Sel};
use objc2_app_kit::NSButton;

pub fn wire_button(btn: &NSButton, target: &AnyObject, action: Sel) {
    unsafe {
        btn.setTarget(Some(target));
        btn.setAction(Some(action));
    }
}
