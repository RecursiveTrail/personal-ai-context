use std::path::{Path, PathBuf};

/// Pinned libghostty-vt release (must match `vendor/ghostty-vt.VERSION`).
const GHOSTTY_VT_PIN: &str = "1.0.2";

fn strip_apple_double(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("._") {
            if path.is_dir() {
                let _ = std::fs::remove_dir_all(&path);
            } else {
                let _ = std::fs::remove_file(&path);
            }
            continue;
        }
        if path.is_dir() {
            strip_apple_double(&path);
        }
    }
}

fn ghostty_kit_lib() -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").ok()?);
    let lib = root.join("vendor/GhosttyKit.xcframework/macos-arm64/libghostty-fat.a");
    lib.is_file().then_some(lib)
}

fn ghostty_vt_lib() -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").ok()?);
    let lib = root.join(
        "vendor/ghostty-vt.xcframework/macos-arm64_x86_64/libghostty-vt.a",
    );
    lib.is_file().then_some(lib)
}

fn ghostty_vt_version_file() -> Option<String> {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").ok()?);
    let path = root.join("vendor/ghostty-vt.VERSION");
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.trim().to_string())
}

fn link_ghostty_vt(lib: &Path) {
    let search = lib.parent().expect("lib parent");
    // Link vt *before* GhosttyKit: both ship simdutf/hwy objects; archive order
    // must prefer libghostty-vt.a or ld fails with duplicate symbols.
    println!("cargo:rustc-link-search=native={}", search.display());
    println!("cargo:rustc-link-lib=static=ghostty-vt");
    println!("cargo:rustc-link-lib=c++");
    println!("cargo:rerun-if-changed={}", lib.display());
    println!("cargo:rerun-if-changed=vendor/ghostty-vt.VERSION");
    println!("cargo:rerun-if-changed=vendor/ghostty-vt.SHA256");
    println!("cargo:rustc-cfg=ghostty_vt");

    let version = ghostty_vt_version_file().unwrap_or_else(|| GHOSTTY_VT_PIN.to_string());
    if version != GHOSTTY_VT_PIN {
        println!(
            "cargo:warning=ghostty-vt VERSION file ({version}) != build.rs pin ({GHOSTTY_VT_PIN})"
        );
    }
    println!("cargo:rustc-env=PAIKU_GHOSTTY_VT_VERSION={version}");
    println!("cargo:rustc-env=PAIKU_GHOSTTY_VT_PIN={GHOSTTY_VT_PIN}");
}

fn link_ghostty_kit(lib: &Path) {
    let search = lib.parent().expect("lib parent");
    println!("cargo:rustc-link-search=native={}", search.display());
    println!("cargo:rustc-link-lib=static=ghostty-fat");
    println!("cargo:rerun-if-changed={}", lib.display());
    for fw in [
        "AppKit",
        "Carbon",
        "CoreFoundation",
        "CoreGraphics",
        "CoreText",
        "CoreVideo",
        "Foundation",
        "IOKit",
        "IOSurface",
        "Metal",
        "MetalKit",
        "QuartzCore",
        "Security",
        "UniformTypeIdentifiers",
    ] {
        println!("cargo:rustc-link-lib=framework={fw}");
    }
    println!("cargo:rustc-link-lib=c++");
    println!("cargo:rustc-cfg=ghostty_kit");
}

fn main() {
    strip_apple_double(Path::new("src"));
    strip_apple_double(Path::new("vendor"));
    println!("cargo:rerun-if-env-changed=PAIKU_GHOSTTY");
    println!("cargo:rustc-check-cfg=cfg(ghostty_kit)");
    println!("cargo:rustc-check-cfg=cfg(ghostty_vt)");
    #[cfg(target_os = "macos")]
    {
        // FR1: always link libghostty-vt when the vendored XCFramework is present.
        if let Some(lib) = ghostty_vt_lib() {
            link_ghostty_vt(&lib);
        }

        let opt_out = matches!(
            std::env::var("PAIKU_GHOSTTY").as_deref(),
            Ok("0") | Ok("false") | Ok("FALSE") | Ok("off") | Ok("OFF")
        );
        if !opt_out {
            if let Some(lib) = ghostty_kit_lib() {
                link_ghostty_kit(&lib);
            }
        }
    }
}
