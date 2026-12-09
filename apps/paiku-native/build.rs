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

fn main() {
    strip_apple_double(Path::new("src"));
    strip_apple_double(Path::new("vendor"));
    println!("cargo:rustc-check-cfg=cfg(ghostty_vt)");
    #[cfg(target_os = "macos")]
    {
        // Product Terminal: libghostty-vt only (GhosttyKit Metal surface removed).
        if let Some(lib) = ghostty_vt_lib() {
            link_ghostty_vt(&lib);
        }
    }
}
