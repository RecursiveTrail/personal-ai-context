use objc2_app_kit::NSColor;
use objc2::rc::Retained;

/// Cream chrome matching prior Paiku (≈ #F5F0E6).
pub fn cream() -> Retained<NSColor> {
    unsafe { NSColor::colorWithCalibratedRed_green_blue_alpha(0.96, 0.94, 0.90, 1.0) }
}

pub fn cream_darker() -> Retained<NSColor> {
    unsafe { NSColor::colorWithCalibratedRed_green_blue_alpha(0.92, 0.89, 0.84, 1.0) }
}

pub fn ink() -> Retained<NSColor> {
    unsafe { NSColor::colorWithCalibratedRed_green_blue_alpha(0.15, 0.14, 0.13, 1.0) }
}

pub fn term_bg() -> Retained<NSColor> {
    unsafe { NSColor::colorWithCalibratedRed_green_blue_alpha(0.12, 0.14, 0.18, 1.0) }
}

pub fn accent() -> Retained<NSColor> {
    unsafe { NSColor::colorWithCalibratedRed_green_blue_alpha(0.25, 0.35, 0.45, 1.0) }
}
