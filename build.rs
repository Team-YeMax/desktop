use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let desktop_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rerun-if-env-changed=YEMAX_EXTENSION_DIR");
    let extension_dir = std::env::var_os("YEMAX_EXTENSION_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| desktop_dir.join("../web/yemenyu"));
    println!("cargo:rustc-env=YEMAX_EXTENSION_DIR={}", extension_dir.display());
    let manifest_dir = extension_dir.canonicalize().unwrap_or(extension_dir);
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=js/runtime_shim.js");
    println!("cargo:rerun-if-changed={}", manifest_dir.display());

    // App icon comes from the extension's own icon set. It is decoded at runtime for the
    // native window/taskbar icon and embedded into the Windows executable via winresource.
    let app_icon_path = manifest_dir.join("icons").join("icon128.png");
    println!("cargo:rerun-if-changed={}", app_icon_path.display());
    let app_icon = fs::read(&app_icon_path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", app_icon_path.display()));
    fs::create_dir_all(&out_dir).expect("create OUT_DIR");
    fs::write(out_dir.join("app_icon.png"), &app_icon).expect("write app_icon.png");

    let manifest_path = manifest_dir.join("manifest.json");
    let manifest_raw = fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", manifest_path.display()));
    let manifest_raw = manifest_raw.trim_start_matches('\u{feff}');
    let manifest: serde_json::Value = serde_json::from_str(manifest_raw)
        .unwrap_or_else(|e| panic!("manifest.json is not valid JSON: {e}"));
    let embedded_extension_version = manifest
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("0.0.0");
    println!("cargo:rustc-env=YEMAX_EMBEDDED_EXTENSION_VERSION={embedded_extension_version}");

    let mut watched = Vec::new();
    let metadata = fs::metadata(&manifest_path).unwrap_or_else(|e| panic!("manifest stat: {e}"));
    if let Ok(modified) = metadata.modified() {
        let _ = modified;
    }

    // Only scripts that target web.max.ru are part of the embedded bundle. This is a hard
    // build-time check: a future manifest change cannot silently run extension code on other sites.
    let mut content_entries: Vec<serde_json::Value> = Vec::new();
    let mut styles: Vec<String> = Vec::new();
    let mut embedded_scripts: Vec<(String, String, String, String)> = Vec::new();

    if let Some(scripts) = manifest.get("content_scripts").and_then(|v| v.as_array()) {
        for (index, entry) in scripts.iter().enumerate() {
            let matches = entry
                .get("matches")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let targets_app = matches.iter().any(|m| {
                m.as_str()
                    .map(|s| s == "https://web.max.ru/*" || s == "https://web.max.ru/")
                    .unwrap_or(false)
            });
            if !targets_app {
                continue;
            }
            let only_app = matches.iter().all(|m| {
                m.as_str()
                    .map(|s| s.starts_with("https://web.max.ru/"))
                    .unwrap_or(false)
            });
            if !only_app {
                panic!(
                    "content_scripts[{index}] targets hosts outside https://web.max.ru/: {matches:?}"
                );
            }
            let run_at = entry
                .get("run_at")
                .and_then(|v| v.as_str())
                .unwrap_or("document_idle")
                .to_string();
            let world = entry
                .get("world")
                .and_then(|v| v.as_str())
                .unwrap_or("ISOLATED")
                .to_string();

            let mut names = Vec::new();
            if let Some(js_files) = entry.get("js").and_then(|v| v.as_array()) {
                for js in js_files {
                    let rel = js.as_str().expect("content script path must be a string");
                    let path = safe_join(&manifest_dir, rel);
                    watched.push(path.clone());
                    let source = fs::read_to_string(&path)
                        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
                    let id = format!("content_{index}_{}", names.len());
                    names.push(id.clone());
                    embedded_scripts.push((id, rel.to_string(), world.clone(), strip_bom(&source)));
                }
            }
            if let Some(css_files) = entry.get("css").and_then(|v| v.as_array()) {
                for css in css_files {
                    let rel = css.as_str().expect("css path must be a string");
                    let path = safe_join(&manifest_dir, rel);
                    watched.push(path.clone());
                    let source = fs::read_to_string(&path)
                        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
                    styles.push(strip_bom(&source));
                }
            }
            content_entries.push(serde_json::json!({
                "js": names,
                "run_at": run_at,
                "world": world,
            }));
        }
    }

    // Background service worker (only embedded; never fetched at runtime).
    let background_rel = manifest
        .get("background")
        .and_then(|b| b.get("service_worker"))
        .and_then(|v| v.as_str())
        .expect("manifest.background.service_worker is required");
    let background_path = safe_join(&manifest_dir, background_rel);
    watched.push(background_path.clone());
    let background_source = strip_bom(
        &fs::read_to_string(&background_path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", background_path.display())),
    );

    // Web-accessible resources become data: URLs so the page CSP (img-src data:) allows them.
    let mut resources = serde_json::Map::new();
    if let Some(groups) = manifest
        .get("web_accessible_resources")
        .and_then(|v| v.as_array())
    {
        for group in groups {
            let matches = group
                .get("matches")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let only_app = matches.iter().all(|m| {
                m.as_str()
                    .map(|s| s.starts_with("https://web.max.ru/"))
                    .unwrap_or(false)
            });
            if !only_app {
                panic!("web_accessible_resources must target only https://web.max.ru/: {matches:?}");
            }
            if let Some(list) = group.get("resources").and_then(|v| v.as_array()) {
                for res in list {
                    let rel = res.as_str().expect("resource path must be a string");
                    let path = safe_join(&manifest_dir, rel);
                    watched.push(path.clone());
                    let bytes = fs::read(&path)
                        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
                    let mime = mime_for(rel);
                    let encoded = base64_encode(&bytes);
                    resources.insert(rel.to_string(), serde_json::Value::String(format!("data:{mime};base64,{encoded}")));
                }
            }
        }
    }

    // Declarative Net Request rulesets are embedded as plain JSON. The runtime uses them for
    // request blocking inside the webview; no network proxy or DNS override is involved.
    let mut rulesets: Vec<serde_json::Value> = Vec::new();
    if let Some(resources_list) = manifest
        .get("declarative_net_request")
        .and_then(|d| d.get("rule_resources"))
        .and_then(|v| v.as_array())
    {
        for rs in resources_list {
            let id = rs
                .get("id")
                .and_then(|v| v.as_str())
                .expect("rule resource id is required");
            let rel = rs
                .get("path")
                .and_then(|v| v.as_str())
                .expect("rule resource path is required");
            let path = safe_join(&manifest_dir, rel);
            watched.push(path.clone());
            let raw = fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            let rules: serde_json::Value = serde_json::from_str(raw.trim_start_matches('\u{feff}'))
                .unwrap_or_else(|e| panic!("{} is not valid JSON: {e}", path.display()));
            let enabled = rs.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
            rulesets.push(serde_json::json!({
                "id": id,
                "enabled": enabled,
                "rules": rules,
            }));
        }
    }

    let bundle = serde_json::json!({
        "manifest": manifest,
        "styles": styles,
        "resources": resources,
        "rulesets": rulesets,
        "content": content_entries,
        "host": "https://web.max.ru/",
    });
    let bundle_json = serde_json::to_string(&bundle).expect("serialize bundle metadata");

    let shim_abs = desktop_dir.join("js").join("runtime_shim.js");
    println!("cargo:rerun-if-changed={}", shim_abs.display());
    let shim = fs::read_to_string(&shim_abs)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", shim_abs.display()));

    let mut background_fn = String::new();
    background_fn.push_str(
        "function __yemaxBackground(chrome, fetch, setTimeout, clearTimeout, setInterval, clearInterval, console, navigator, location, Response) {\n",
    );
    let archive = fs::read_to_string(manifest_dir.join("archive.js")).expect("archive.js");
    background_fn.push_str(&background_source.replace("importScripts('archive.js');", &archive));
    background_fn.push_str("\n}\n");

    let mut content_fns = String::new();
    let mut content_meta = Vec::new();
    for (idx, (id, rel, world, source)) in embedded_scripts.iter().enumerate() {
        let fn_name = format!("__yemaxContent{idx}");
        content_fns.push_str(&format!(
            "function {fn_name}(chrome, fetch, setTimeout, clearTimeout, setInterval, clearInterval, console, Response) {{\n"
        ));
        content_fns.push_str(source);
        content_fns.push_str("\n}\n");
        let run_at = content_entries
            .iter()
            .find(|e| {
                e.get("js")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().any(|x| x.as_str() == Some(id)))
                    .unwrap_or(false)
            })
            .and_then(|e| e.get("run_at"))
            .and_then(|v| v.as_str())
            .unwrap_or("document_start");
        content_meta.push(format!(
            "{{ id: {}, name: {}, world: {}, runAt: {}, run: {fn_name} }}",
            js_string(id),
            js_string(rel),
            js_string(world),
            js_string(run_at)
        ));
    }
    let content_meta_js = format!("const __YEMAX_CONTENT_SCRIPTS__ = [{}];\n", content_meta.join(",\n"));

    let bundle_data = format!("const __YEMAX_BUNDLE__ = {bundle_json};\n");
    let generated = shim
        .replace("/*__YEMAX_BUNDLE_DATA__*/", &bundle_data)
        .replace("/*__YEMAX_BACKGROUND_FN__*/", &background_fn)
        .replace("/*__YEMAX_CONTENT_FNS__*/", &format!("{content_fns}{content_meta_js}"));

    if generated.contains("/*__YEMAX_") {
        panic!("runtime_shim.js still contains an unresolved build placeholder");
    }

    fs::write(out_dir.join("extension_bundle.js"), generated).expect("write extension_bundle.js");

    for path in watched {
        println!("cargo:rerun-if-changed={}", path.display());
    }

    embed_windows_resources(&desktop_dir);
}

#[cfg(windows)]
fn embed_windows_resources(desktop_dir: &Path) {
    let icon = desktop_dir.join("packaging").join("assets").join("icon.ico");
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

fn safe_join(root: &Path, rel: &str) -> PathBuf {
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        panic!("extension path must be relative: {rel}");
    }
    for component in rel_path.components() {
        if matches!(component, std::path::Component::ParentDir) {
            panic!("extension path must not contain '..': {rel}");
        }
    }
    root.join(rel_path)
}

fn strip_bom(value: &str) -> String {
    value.trim_start_matches('\u{feff}').to_string()
}

fn mime_for(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "gif" => "image/gif",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "css" => "text/css",
        "js" => "text/javascript",
        "json" => "application/json",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        _ => "application/octet-stream",
    }
}

fn js_string(value: &str) -> String {
    serde_json::to_string(value).expect("serialize string")
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((triple >> 6) & 0x3F) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(triple & 0x3F) as usize] as char } else { '=' });
    }
    out
}
