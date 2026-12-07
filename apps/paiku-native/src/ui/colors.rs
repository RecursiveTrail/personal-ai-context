//! Color helpers — thin wrappers over [`super::tokens`].

use objc2::rc::Retained;
use objc2_app_kit::NSColor;

use super::tokens;

pub fn cream() -> Retained<NSColor> {
    tokens::cream()
}

pub fn cream_darker() -> Retained<NSColor> {
    tokens::cream_darker()
}

pub fn ink() -> Retained<NSColor> {
    tokens::ink()
}

pub fn term_bg() -> Retained<NSColor> {
    tokens::term_bg()
}

pub fn accent() -> Retained<NSColor> {
    tokens::accent()
}
