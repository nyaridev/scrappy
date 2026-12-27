//! Gives the Windows program its icon, for Explorer and the taskbar, its name and version, and its stack.

use std::path::Path;

use rune_update::win_install::resources::{Resources, embed};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    // As much stack as macOS and Linux give: drawing the tray's menu goes past Windows' 1 MB in a debug build.
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:{}", 8 << 20);
    }
    let (icon, manifest) = (Path::new("../../build/icon.ico"), Path::new("app.manifest"));
    let resources = Resources::new(icon, manifest, "scrappy.exe", env!("CARGO_PKG_VERSION"));
    if let Err(error) = embed(&resources.names("Scrappy", "Scrappy", "nyaridev")) {
        panic!("{error}");
    }
}
