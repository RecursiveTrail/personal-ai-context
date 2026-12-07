//! Safe wrappers around generated [`crate::ghostty_sys`] bindings.

use crate::ghostty_sys;

pub use ghostty_sys::{
    ghostty_app_t, ghostty_config_t, ghostty_info_s, ghostty_platform_e_GHOSTTY_PLATFORM_MACOS,
    ghostty_runtime_config_s, ghostty_surface_config_s, ghostty_surface_t, GHOSTTY_SUCCESS,
};

/// Call once on the main thread before other Ghostty APIs.
pub fn init() -> Result<(), String> {
    let rc = unsafe { ghostty_sys::ghostty_init(0, std::ptr::null_mut()) };
    if rc == GHOSTTY_SUCCESS as i32 {
        Ok(())
    } else {
        Err(format!("ghostty_init failed: {rc}"))
    }
}

pub fn version_string() -> String {
    let info = unsafe { ghostty_sys::ghostty_info() };
    if info.version.is_null() || info.version_len == 0 {
        return String::new();
    }
    let bytes =
        unsafe { std::slice::from_raw_parts(info.version as *const u8, info.version_len) };
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn build_mode_label() -> &'static str {
    match unsafe { ghostty_sys::ghostty_info() }.build_mode {
        ghostty_sys::ghostty_build_mode_e_GHOSTTY_BUILD_MODE_DEBUG => "debug",
        ghostty_sys::ghostty_build_mode_e_GHOSTTY_BUILD_MODE_RELEASE_SAFE => "release-safe",
        ghostty_sys::ghostty_build_mode_e_GHOSTTY_BUILD_MODE_RELEASE_FAST => "release-fast",
        ghostty_sys::ghostty_build_mode_e_GHOSTTY_BUILD_MODE_RELEASE_SMALL => "release-small",
        _ => "unknown",
    }
}

pub unsafe fn config_new() -> ghostty_config_t {
    ghostty_sys::ghostty_config_new()
}

pub unsafe fn config_finalize(cfg: ghostty_config_t) {
    ghostty_sys::ghostty_config_finalize(cfg);
}

pub unsafe fn config_free(cfg: ghostty_config_t) {
    ghostty_sys::ghostty_config_free(cfg);
}

pub unsafe fn app_new(
    runtime: *const ghostty_runtime_config_s,
    cfg: ghostty_config_t,
) -> ghostty_app_t {
    ghostty_sys::ghostty_app_new(runtime, cfg)
}

pub unsafe fn app_tick(app: ghostty_app_t) {
    ghostty_sys::ghostty_app_tick(app);
}

pub unsafe fn app_free(app: ghostty_app_t) {
    ghostty_sys::ghostty_app_free(app);
}

pub unsafe fn surface_config_new() -> ghostty_surface_config_s {
    ghostty_sys::ghostty_surface_config_new()
}

pub unsafe fn surface_new(
    app: ghostty_app_t,
    cfg: *const ghostty_surface_config_s,
) -> ghostty_surface_t {
    ghostty_sys::ghostty_surface_new(app, cfg)
}

pub unsafe fn surface_free(surface: ghostty_surface_t) {
    ghostty_sys::ghostty_surface_free(surface);
}

pub unsafe fn surface_set_size(surface: ghostty_surface_t, width: u32, height: u32) {
    ghostty_sys::ghostty_surface_set_size(surface, width, height);
}

pub unsafe fn surface_set_content_scale(surface: ghostty_surface_t, x: f64, y: f64) {
    ghostty_sys::ghostty_surface_set_content_scale(surface, x, y);
}

pub unsafe fn surface_set_focus(surface: ghostty_surface_t, focused: bool) {
    ghostty_sys::ghostty_surface_set_focus(surface, focused);
}

pub unsafe fn surface_set_occlusion(surface: ghostty_surface_t, occluded: bool) {
    ghostty_sys::ghostty_surface_set_occlusion(surface, occluded);
}

pub unsafe fn surface_refresh(surface: ghostty_surface_t) {
    ghostty_sys::ghostty_surface_refresh(surface);
}

pub unsafe fn surface_text(surface: ghostty_surface_t, text: *const i8, len: usize) {
    ghostty_sys::ghostty_surface_text(surface, text, len);
}

pub unsafe fn config_load_file(cfg: ghostty_config_t, path: &std::ffi::CStr) {
    ghostty_sys::ghostty_config_load_file(cfg, path.as_ptr());
}

pub unsafe fn app_update_config(app: ghostty_app_t, cfg: ghostty_config_t) {
    ghostty_sys::ghostty_app_update_config(app, cfg);
}

pub unsafe fn surface_update_config(surface: ghostty_surface_t, cfg: ghostty_config_t) {
    ghostty_sys::ghostty_surface_update_config(surface, cfg);
}

pub unsafe fn app_set_color_scheme(app: ghostty_app_t, dark: bool) {
    let scheme = if dark {
        ghostty_sys::ghostty_color_scheme_e_GHOSTTY_COLOR_SCHEME_DARK
    } else {
        ghostty_sys::ghostty_color_scheme_e_GHOSTTY_COLOR_SCHEME_LIGHT
    };
    ghostty_sys::ghostty_app_set_color_scheme(app, scheme);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghostty_init_and_reports_release_fast() {
        init().expect("ghostty_init");
        let mode = build_mode_label();
        let ver = version_string();
        assert_eq!(mode, "release-fast", "ver={ver}");
        assert!(!ver.is_empty(), "empty ghostty version");
    }
}
