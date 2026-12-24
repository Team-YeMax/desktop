#[path = "src/resource.rs"]
mod resource;

use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let desktop_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rerun-if-env-changed=YEMAX_EXTENSION_DIR");
    let extension_dir = std::env::var_os("YEMAX_EXTENSION_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| desktop_dir.join("../web/yemenyu"));
    println!(
        "cargo:rustc-env=YEMAX_EXTENSION_DIR={}",
        extension_dir.display()
    );
    let manifest_dir = extension_dir.canonicalize().unwrap_or(extension_dir);
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/resource.rs");
    println!("cargo:rerun-if-changed=js/runtime_shim.js");
    println!("cargo:rerun-if-changed={}", manifest_dir.display());

    let app_icon_path = manifest_dir.join("icons").join("icon128.png");
    println!("cargo:rerun-if-changed={}", app_icon_path.display());
    let app_icon = fs::read(&app_icon_path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", app_icon_path.display()));
    fs::create_dir_all(&out_dir).expect("create OUT_DIR");
    fs::write(out_dir.join("app_icon.png"), &app_icon).expect("write app_icon.png");

    let version =
        resource::read_manifest_version_from_dir(&manifest_dir).expect("read extension version");
    println!("cargo:rustc-env=YEMAX_EMBEDDED_EXTENSION_VERSION={version}");
    let generated =
        resource::build_extension_bundle(&manifest_dir).expect("build embedded extension");
    fs::write(out_dir.join("extension_bundle.js"), generated).expect("write extension_bundle.js");
    embed_windows_resources(&desktop_dir);
}

#[cfg(windows)]
fn embed_windows_resources(desktop_dir: &Path) {
    let icon = desktop_dir
        .join("packaging")
        .join("assets")
        .join("icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    if !icon.exists() {
        println!(
            "cargo:warning=Windows icon not found at {}; executable will have no embedded icon",
            icon.display()
        );
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(icon.to_str().expect("icon.ico path must be valid UTF-8"));
    resource.set("ProductName", "YeMax Desktop");
    resource.set("FileDescription", "YeMax Desktop");
    resource.set("ProductVersion", env!("CARGO_PKG_VERSION"));
    resource.set("FileVersion", env!("CARGO_PKG_VERSION"));
    if let Err(error) = resource.compile() {
        println!("cargo:warning=winresource failed to embed icon.ico: {error}");
    }
}

#[cfg(not(windows))]
fn embed_windows_resources(_desktop_dir: &Path) {}
