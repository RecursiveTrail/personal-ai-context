//! IBM Plex Sans registration for Paiku chrome (not TermView).

use objc2::rc::Retained;
use objc2_app_kit::NSFont;
use objc2_foundation::{NSString, NSURL};
use std::path::{Path, PathBuf};
use std::sync::Once;

static REGISTER: Once = Once::new();

/// Register bundled IBM Plex Sans once (bundle Resources or cargo resources/).
pub fn register_paiku_fonts() {
    REGISTER.call_once(|| {
        for dir in font_search_dirs() {
            for name in [
                "IBMPlexSans-Regular.otf",
                "IBMPlexSans-SemiBold.otf",
                "IBMPlexSans-Bold.otf",
            ] {
                let path = dir.join(name);
                if path.is_file() {
                    register_font_file(&path);
                }
            }
        }
    });
}

fn font_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        // Paiku.app/Contents/MacOS/Paiku → Resources/fonts
        if let Some(macos) = exe.parent() {
            if let Some(contents) = macos.parent() {
                dirs.push(contents.join("Resources/fonts"));
            }
        }
    }
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/fonts"));
    dirs
}

fn register_font_file(path: &Path) {
    #[link(name = "CoreText", kind = "framework")]
    extern "C" {
        fn CTFontManagerRegisterFontsForURL(
            font_url: *const std::ffi::c_void,
            scope: u32,
            error: *mut *const std::ffi::c_void,
        ) -> bool;
    }
    const SCOPE_PROCESS: u32 = 1;
    let ns_path = NSString::from_str(&path.display().to_string());
    let url = NSURL::fileURLWithPath(&ns_path);
    let mut err: *const std::ffi::c_void = std::ptr::null();
    let ok = unsafe {
        CTFontManagerRegisterFontsForURL(
            Retained::as_ptr(&url) as *const std::ffi::c_void,
            SCOPE_PROCESS,
            &mut err,
        )
    };
    if !ok {
        eprintln!("paiku fonts: failed to register {}", path.display());
    }
}

/// Chrome UI font (IBM Plex Sans when registered; else system).
pub fn ui_font(size: f64) -> Retained<NSFont> {
    register_paiku_fonts();
    font_named("IBMPlexSans-Regular", size)
        .or_else(|| font_named("IBM Plex Sans", size))
        .unwrap_or_else(|| NSFont::systemFontOfSize(size))
}

pub fn ui_font_bold(size: f64) -> Retained<NSFont> {
    register_paiku_fonts();
    font_named("IBMPlexSans-SemiBold", size)
        .or_else(|| font_named("IBMPlexSans-Bold", size))
        .or_else(|| font_named("IBM Plex Sans", size))
        .unwrap_or_else(|| NSFont::boldSystemFontOfSize(size))
}

fn font_named(name: &str, size: f64) -> Option<Retained<NSFont>> {
    NSFont::fontWithName_size(&NSString::from_str(name), size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plex_font_files_exist_in_repo_resources() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/fonts");
        assert!(
            dir.join("IBMPlexSans-Regular.otf").is_file(),
            "missing Regular otf in {}",
            dir.display()
        );
        assert!(dir.join("IBMPlexSans-Bold.otf").is_file());
    }
}
