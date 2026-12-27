use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::fmt::Write;
use std::fs;
use std::path::{Component, Path, PathBuf};

fn data_url(path: &str, bytes: &[u8]) -> String {
    let mut url = format!("data:{};base64,", mime_for(path));
    STANDARD.encode_string(bytes, &mut url);
    url
}

fn mime_for(path: &str) -> &'static str {
    match path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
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

fn strip_bom(value: &str) -> &str {
    value.trim_start_matches('\u{feff}')
}

pub fn read_manifest_version_from_dir(dir: &Path) -> Result<String, String> {
    let raw = fs::read_to_string(dir.join("manifest.json"))
        .map_err(|e| format!("не удалось прочитать manifest.json: {e}"))?;
    let manifest: serde_json::Value =
        serde_json::from_str(strip_bom(&raw)).map_err(|e| format!("manifest.json: {e}"))?;
    manifest
        .get("version")
        .and_then(|value| value.as_str())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "в manifest.json отсутствует version".to_string())
}

fn safe_join_relative(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let rel_path = Path::new(relative);
    if rel_path.is_absolute() {
        return Err(format!("недопустимый абсолютный путь: {relative}"));
    }
    for component in rel_path.components() {
        if matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return Err(format!("недопустимый путь расширения: {relative}"));
        }
    }
    Ok(root.join(rel_path))
}

fn load_resources(root: &Path, manifest: &Value) -> Result<Value, String> {
    let mut resources = serde_json::Map::new();
    if let Some(groups) = manifest
        .get("web_accessible_resources")
        .and_then(|v| v.as_array())
    {
        for group in groups {
            let matches: Vec<&str> = group
                .get("matches")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().map(|m| m.as_str().unwrap_or_default()).collect())
                .unwrap_or_default();
            if !matches.iter().all(|m| m.starts_with("https://web.max.ru/")) {
                return Err(
                    "web_accessible_resources должен быть нацелен только на https://web.max.ru/"
                        .to_string(),
                );
            }
            if let Some(list) = group.get("resources").and_then(|v| v.as_array()) {
                for res in list {
                    let rel = res
                        .as_str()
                        .ok_or_else(|| "путь ресурса должен быть строкой".to_string())?;
                    let path = safe_join_relative(root, rel)?;
                    let bytes = fs::read(&path)
                        .map_err(|e| format!("не удалось прочитать {}: {e}", path.display()))?;
                    resources.insert(rel.to_string(), data_url(rel, &bytes).into());
                }
            }
        }
    }

    Ok(Value::Object(resources))
}

fn load_rulesets(root: &Path, manifest: &Value) -> Result<Value, String> {
    let mut rulesets: Vec<serde_json::Value> = Vec::new();
    if let Some(list) = manifest
        .get("declarative_net_request")
        .and_then(|d| d.get("rule_resources"))
        .and_then(|v| v.as_array())
    {
        for rs in list {
            let id = rs
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "у правила DNR отсутствует id".to_string())?;
            let rel = rs
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "у правила DNR отсутствует path".to_string())?;
            let path = safe_join_relative(root, rel)?;
            let rule_raw = fs::read_to_string(&path)
                .map_err(|e| format!("не удалось прочитать {}: {e}", path.display()))?;
            let rules: serde_json::Value = serde_json::from_str(strip_bom(&rule_raw))
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let enabled = rs.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
            rulesets.push(json!({"id": id, "enabled": enabled, "rules": rules}));
        }
    }

    Ok(Value::Array(rulesets))
}

fn append_background(root: &Path, source: &str, output: &mut String) -> Result<(), String> {
    for line in source.lines() {
        if let Some(call) = line.trim().strip_prefix("importScripts(") {
            let paths = call
                .trim_end_matches(';')
                .strip_suffix(')')
                .ok_or_else(|| format!("Unsupported import: {line}"))?;
            for arg in paths.split(',').map(str::trim) {
                let rel = arg
                    .strip_prefix('\'')
                    .and_then(|s| s.strip_suffix('\''))
                    .or_else(|| arg.strip_prefix('"').and_then(|s| s.strip_suffix('"')))
                    .ok_or_else(|| format!("Expected a local script: {arg}"))?;
                let path = safe_join_relative(root, rel)?;
                let script =
                    fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                output.push_str(strip_bom(&script));
                output.push_str("\n;\n");
            }
        } else {
            output.push_str(line);
            output.push('\n');
        }
    }
    Ok(())
}

pub fn build_extension_bundle(root: &Path) -> Result<String, String> {
    let manifest_path = root.join("manifest.json");
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("не удалось прочитать {}: {e}", manifest_path.display()))?;
    let manifest: serde_json::Value =
        serde_json::from_str(strip_bom(&raw)).map_err(|e| format!("manifest.json: {e}"))?;
    if manifest.get("manifest_version").and_then(|v| v.as_u64()) != Some(3) {
        return Err("поддерживается только manifest_version = 3".to_string());
    }

    let mut content_entries = Vec::new();
    let mut styles: Vec<String> = Vec::new();
    let mut embedded_scripts = Vec::new();

    if let Some(scripts) = manifest.get("content_scripts").and_then(|v| v.as_array()) {
        for (index, entry) in scripts.iter().enumerate() {
            let matches: Vec<&str> = entry
                .get("matches")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().map(|m| m.as_str().unwrap_or_default()).collect())
                .unwrap_or_default();
            let targets_app = matches
                .iter()
                .any(|m| *m == "https://web.max.ru/*" || *m == "https://web.max.ru/");
            if !targets_app {
                continue;
            }
            if !matches.iter().all(|m| m.starts_with("https://web.max.ru/")) {
                return Err(format!(
                    "content_scripts[{index}] содержит хосты вне https://web.max.ru/"
                ));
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
                    let rel = js
                        .as_str()
                        .ok_or_else(|| "путь content script должен быть строкой".to_string())?;
                    let path = safe_join_relative(root, rel)?;
                    let source = fs::read_to_string(&path)
                        .map_err(|e| format!("не удалось прочитать {}: {e}", path.display()))?;
                    let id = format!("content_{index}_{}", names.len());
                    names.push(id.clone());
                    embedded_scripts.push((
                        id,
                        rel.to_string(),
                        world.clone(),
                        run_at.clone(),
                        source,
                    ));
                }
            }
            if let Some(css_files) = entry.get("css").and_then(|v| v.as_array()) {
                for css in css_files {
                    let rel = css
                        .as_str()
                        .ok_or_else(|| "путь css должен быть строкой".to_string())?;
                    let path = safe_join_relative(root, rel)?;
                    let source = fs::read_to_string(&path)
                        .map_err(|e| format!("не удалось прочитать {}: {e}", path.display()))?;
                    styles.push(strip_bom(&source).to_string());
                }
            }
            content_entries.push(json!({
                "js": names,
                "run_at": run_at,
                "world": world,
            }));
        }
    }

    let background_rel = manifest
        .get("background")
        .and_then(|b| b.get("service_worker"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| "в manifest.json отсутствует background.service_worker".to_string())?;
    let background_path = safe_join_relative(root, background_rel)?;
    let background = fs::read_to_string(&background_path)
        .map_err(|e| format!("{}: {e}", background_path.display()))?;
    let background_source = strip_bom(&background);

    let resources = load_resources(root, &manifest)?;
    let rulesets = load_rulesets(root, &manifest)?;
    let mut bundle = json!({
        "desktopVersion": env!("CARGO_PKG_VERSION"),
        "host": "https://web.max.ru/",
    });
    let runtime = root.join("content/addons/runtime.js");
    if runtime.is_file() {
        bundle["addonRuntime"] = fs::read_to_string(&runtime)
            .map_err(|e| format!("{}: {e}", runtime.display()))?
            .into();
    }
    bundle["manifest"] = manifest;
    bundle["styles"] = styles.into();
    bundle["resources"] = resources;
    bundle["rulesets"] = rulesets;
    bundle["content"] = content_entries.into();
    let mut output = String::from("const __YEMAX_BUNDLE__ = ");
    write!(output, "{bundle}").map_err(|error| error.to_string())?;
    drop(bundle);
    output.push_str(";\nfunction __yemaxBackground(chrome, fetch, setTimeout, clearTimeout, setInterval, clearInterval, console, navigator, location, Response) {\n");
    append_background(root, background_source, &mut output)?;
    output.push_str("\n}\n");

    drop(background);
    let mut content_meta = Vec::with_capacity(embedded_scripts.len());
    output.reserve(
        embedded_scripts
            .iter()
            .map(|entry| entry.4.len())
            .sum::<usize>(),
    );
    for (index, (id, rel, world, run_at, source)) in embedded_scripts.into_iter().enumerate() {
        let fn_name = format!("__yemaxContent{index}");
        output.push_str(&format!(
            "function {fn_name}(chrome, fetch, setTimeout, clearTimeout, setInterval, clearInterval, console, Response) {{\n"
        ));
        output.push_str(strip_bom(&source));
        output.push_str("\n}\n");
        content_meta.push(format!(
            "{{ id: {}, name: {}, world: {}, runAt: {}, run: {fn_name} }}",
            serde_json::to_string(&id).map_err(|e| e.to_string())?,
            serde_json::to_string(&rel).map_err(|e| e.to_string())?,
            serde_json::to_string(&world).map_err(|e| e.to_string())?,
            serde_json::to_string(&run_at).map_err(|e| e.to_string())?,
        ));
    }
    output.push_str("const __YEMAX_CONTENT_SCRIPTS__ = [");
    output.push_str(&content_meta.join(",\n"));
    output.push_str("];\n");
    output.push_str(include_str!("../js/runtime_shim.js"));
    Ok(output)
}

#[cfg(test)]
mod tests {
    #[test]
    fn data_url_includes_type_and_padding() {
        assert_eq!(
            super::data_url("icon.PNG", b"hi"),
            "data:image/png;base64,aGk="
        );
        assert_eq!(
            super::data_url("file", b""),
            "data:application/octet-stream;base64,"
        );
    }
}
