#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod tray;

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::json;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Icon, WindowBuilder};
use url::Url;
use wry::{WebContext, WebViewBuilder};

const APP_URL: &str = "https://web.max.ru/";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const EMBEDDED_EXTENSION_VERSION: &str = env!("YEMAX_EMBEDDED_EXTENSION_VERSION");
const MAX_BRIDGE_BODY_BYTES: u64 = 2 * 1024 * 1024;
const EXTENSION_UPDATE_ZIP_LIMIT: u64 = 25 * 1024 * 1024;
const EXTENSION_UPDATE_MAX_FILES: usize = 5000;
const EXTENSION_UPDATE_MAX_TOTAL_BYTES: u64 = 50 * 1024 * 1024;
const EXTENSION_UPDATE_MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;
const EXTENSION_UPDATE_RESTART_DELAY: Duration = Duration::from_millis(2200);
const DEFAULT_WINDOW_WIDTH: f64 = 1280.0;
const DEFAULT_WINDOW_HEIGHT: f64 = 800.0;
const MIN_WINDOW_WIDTH: f64 = 640.0;
const MIN_WINDOW_HEIGHT: f64 = 480.0;
const APP_BACKGROUND_COLOR: (u8, u8, u8, u8) = (15, 15, 18, 255);
const APP_ICON_PNG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app_icon.png"));
#[cfg(windows)]
const WEBVIEW2_CLIENT_GUID: &str = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
#[cfg(windows)]
const WEBVIEW2_EVERGREEN_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
#[cfg(windows)]
const WEBVIEW2_DOWNLOAD_LIMIT: u64 = 20 * 1024 * 1024;
#[cfg(windows)]
const WEBVIEW2_BASE_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required --disable-background-networking --disable-component-update --disable-sync --no-first-run --disable-default-apps --disable-domain-reliability --disable-client-side-phishing-detection";

#[derive(Debug, Clone)]
enum UserEvent {
    Tray(String),
    Unread(bool),
    HttpResponse(String),
    ExtensionUpdateResult { script: String, installed: bool },
}

#[derive(Debug, Deserialize)]
struct BridgeRequest {
    kind: String,
    id: String,
    url: String,
    #[serde(default)]
    headers: HashMap<String, String>,
}

fn lock_instance(path: &Path, after_update: bool) -> std::io::Result<Option<fs::File>> {
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(fs::TryLockError::WouldBlock) => {
                if !after_update || start.elapsed() >= Duration::from_secs(10) {
                    return Ok(None);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(fs::TryLockError::Error(error)) => return Err(error),
        }
    }
}

fn acquire_instance() -> std::io::Result<Option<fs::File>> {
    let dir = dirs::data_local_dir()
        .or_else(dirs::home_dir)
        .ok_or_else(|| std::io::Error::other("No user data directory"))?
        .join("YeMax");
    fs::create_dir_all(&dir)?;
    let after_update = std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new("--after-update"));
    lock_instance(&dir.join("instance.lock"), after_update)
}

fn main() {
    let _instance = match acquire_instance() {
        Ok(Some(file)) => file,
        Ok(None) => return,
        Err(error) => {
            eprintln!("YeMax instance lock: {error}");
            std::process::exit(1);
        }
    };
    if let Err(error) = run() {
        eprintln!("YeMax Desktop failed to start: {error}");
        #[cfg(windows)]
        show_message_box(
            "YeMax",
            &format!("{error}\n\nУстановите Microsoft Edge WebView2 Runtime вручную: https://developer.microsoft.com/microsoft-edge/webview2/"),
            true,
        );
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    #[cfg(windows)]
    ensure_webview2().map_err(|e| format!("Не удалось подготовить WebView2 Runtime: {e}"))?;

    let _ = std::thread::spawn(|| {
        use std::net::ToSocketAddrs;
        let _ = ("web.max.ru", 443).to_socket_addrs();
    });

    let data_dir = webview_data_dir();
    let extension_update_dir = extension_update_dir(&data_dir);
    let init_script = load_initial_extension_script(&extension_update_dir);

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let flag = data_dir.join("start-hidden");
    let start_hidden = flag.is_file() && !std::env::args_os().any(|a| a == "--show");
    let window = WindowBuilder::new()
        .with_title("YeMax")
        .with_visible(!start_hidden)
        .with_maximized(!start_hidden)
        .with_inner_size(LogicalSize::new(
            DEFAULT_WINDOW_WIDTH,
            DEFAULT_WINDOW_HEIGHT,
        ))
        .with_min_inner_size(LogicalSize::new(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT))
        .with_resizable(true)
        .with_window_icon(load_app_icon())
        .build(&event_loop)
        .map_err(|e| format!("window: {e}"))?;
    if !start_hidden {
        window.set_maximized(true);
    }

    let mut web_context = WebContext::new(Some(data_dir.clone()));

    let title_proxy = proxy.clone();
    let ipc_proxy = proxy.clone();
    let ipc_extension_dir = extension_update_dir.clone();
    let mut builder = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_url(APP_URL)
        .with_document_title_changed_handler(move |title| {
            let _ = title_proxy.send_event(UserEvent::Unread(tray::has_unread(&title)));
        })
        .with_background_color(APP_BACKGROUND_COLOR)
        .with_initialization_script(init_script)
        .with_ipc_handler(move |request| {
            handle_bridge_message(request.body(), ipc_proxy.clone(), ipc_extension_dir.clone());
        })
        .with_navigation_handler(|url| handle_navigation(&url))
        .with_new_window_req_handler(|url, _features| {
            if is_vk_auth(&url) {
                return wry::NewWindowResponse::Allow;
            }
            open_external(&url);
            wry::NewWindowResponse::Deny
        });

    let devtools = std::env::var("YEMAX_DEVTOOLS")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if devtools {
        builder = builder.with_devtools(true);
    }

    #[cfg(windows)]
    {
        use wry::WebViewBuilderExtWindows;
        builder = builder
            .with_browser_extensions_enabled(false)
            .with_default_context_menus(false)
            .with_browser_accelerator_keys(false)
            .with_additional_browser_args(build_webview2_args(debug_port_from_env().as_deref()));
    }

    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window
            .default_vbox()
            .ok_or_else(|| "GTK container is unavailable".to_string())?;
        builder
            .build_gtk(vbox)
            .map_err(|e| format!("webview: {e}"))?
    };

    #[cfg(not(target_os = "linux"))]
    let webview = builder
        .build(&window)
        .map_err(|e| format!("webview: {e}"))?;

    let mut tray = None;
    let mut unread = false;
    let mut first_show = start_hidden;
    let _web_context = web_context;
    let _webview = webview;
    let current_exe = std::env::current_exe().ok();
    let mut restart_at: Option<Instant> = None;
    let mut exiting = false;

    event_loop.run(move |event, _, control_flow| {
        if exiting {
            *control_flow = ControlFlow::Exit;
            return;
        }
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(tao::event::StartCause::Init) => {
                match tray::Tray::new(proxy.clone(), flag.clone()) {
                    Ok(mut item) => {
                        item.update(unread);
                        tray = Some(item);
                    }
                    Err(e) => eprintln!("YeMax tray: {e}"),
                }
                if start_hidden && (tray.is_none() || !tray::available()) {
                    first_show = false;
                    tray::show(&window);
                    window.set_maximized(true);
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if tray.is_some() && tray::available() {
                    window.set_visible(false);
                } else {
                    window.set_minimized(true);
                }
            }
            #[cfg(target_os = "macos")]
            Event::Reopen { .. } => tray::show(&window),
            Event::UserEvent(UserEvent::Unread(value)) => {
                unread = value;
                if let Some(item) = &mut tray {
                    item.update(value);
                }
            }
            Event::UserEvent(UserEvent::Tray(action)) => match action.as_str() {
                "open" => {
                    tray::show(&window);
                    if first_show {
                        window.set_maximized(true);
                        first_show = false;
                    }
                }
                "hide" => window.set_visible(false),
                "quit" => {
                    exiting = true;
                    *control_flow = ControlFlow::Exit;
                    return;
                }
                id => {
                    if let Some(item) = &tray {
                        if let Err(e) = item.setting(id) {
                            eprintln!("YeMax startup: {e}");
                            tray::show(&window);
                            let _ = _webview.evaluate_script(
                                "alert('YeMax: не удалось сохранить параметры запуска')",
                            );
                        }
                    }
                }
            },
            Event::UserEvent(UserEvent::HttpResponse(script)) => {
                let _ = _webview.evaluate_script(&script);
            }
            Event::UserEvent(UserEvent::ExtensionUpdateResult { script, installed }) => {
                let _ = _webview.evaluate_script(&script);
                if installed && restart_at.is_none() {
                    restart_at = Some(Instant::now() + EXTENSION_UPDATE_RESTART_DELAY);
                }
            }
            _ => {}
        }
        if let Some(at) = restart_at {
            if Instant::now() >= at {
                restart_at = None;
                exiting = true;
                *control_flow = ControlFlow::Exit;
                if let Some(exe) = &current_exe {
                    schedule_relaunch(exe);
                }
            } else {
                *control_flow = ControlFlow::WaitUntil(at);
            }
        }
    });
}

#[cfg(windows)]
fn debug_port_from_env() -> Option<String> {
    std::env::var("YEMAX_REMOTE_DEBUG_PORT")
        .ok()
        .and_then(|raw| raw.trim().parse::<u16>().ok())
        .filter(|port| *port != 0)
        .map(|port| port.to_string())
}

#[cfg(windows)]
fn build_webview2_args(debug_port: Option<&str>) -> String {
    let mut args = String::from(WEBVIEW2_BASE_ARGS);
    if let Some(port) = debug_port {
        args.push_str(" --remote-debugging-port=");
        args.push_str(port);
    }
    args
}

#[cfg(windows)]
fn show_message_box(title: &str, text: &str, is_error: bool) {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, flags: u32) -> i32;
    }
    let text_wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let title_wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let flags = if is_error { 0x10 } else { 0x40 };
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text_wide.as_ptr(),
            title_wide.as_ptr(),
            flags,
        );
    }
}

#[cfg(windows)]
fn registry_has_webview2_version(subkey: &str, hkcu: bool) -> bool {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;
    let root = if hkcu {
        HKEY_CURRENT_USER
    } else {
        HKEY_LOCAL_MACHINE
    };
    RegKey::predef(root)
        .open_subkey(subkey)
        .ok()
        .and_then(|key| key.get_value::<String, _>("pv").ok())
        .map(|version| {
            let version = version.trim();
            !version.is_empty() && version != "0.0.0.0"
        })
        .unwrap_or(false)
}

#[cfg(windows)]
fn is_webview2_available() -> bool {
    let client = format!(r"Microsoft\EdgeUpdate\Clients\{WEBVIEW2_CLIENT_GUID}");
    registry_has_webview2_version(&format!(r"Software\{client}"), true)
        || registry_has_webview2_version(&format!(r"SOFTWARE\WOW6432Node\{client}"), false)
        || registry_has_webview2_version(&format!(r"SOFTWARE\{client}"), false)
        || wry::webview_version().is_ok()
}

#[cfg(windows)]
fn run_webview2_bootstrapper(path: &std::path::Path) -> Result<(), String> {
    let mut child = std::process::Command::new(path)
        .args(["/silent", "/install"])
        .spawn()
        .map_err(|e| format!("не удалось запустить установщик WebView2: {e}"))?;
    let deadline = Instant::now() + Duration::from_secs(300);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    return Ok(());
                }
                return Err(format!(
                    "установщик WebView2 завершился с кодом {}",
                    status.code().unwrap_or(-1)
                ));
            }
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                return Err("установка WebView2 превысила лимит времени (5 минут)".to_string());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(300)),
            Err(error) => return Err(format!("ошибка ожидания установщика WebView2: {error}")),
        }
    }
}

#[cfg(windows)]
fn ensure_webview2() -> Result<(), String> {
    if is_webview2_available() {
        return Ok(());
    }

    if let Ok(local) = std::env::var("YEMAX_WEBVIEW2_BOOTSTRAPPER") {
        let local_path = PathBuf::from(local);
        if local_path.is_file() && run_webview2_bootstrapper(&local_path).is_ok() {
            for _ in 0..30 {
                if is_webview2_available() {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }

    let temp_dir = std::env::temp_dir().join("YeMax");
    fs::create_dir_all(&temp_dir)
        .map_err(|e| format!("не удалось создать временный каталог: {e}"))?;
    let setup_path = temp_dir.join("MicrosoftEdgeWebview2Setup.exe");
    let response = http_agent()
        .get(WEBVIEW2_EVERGREEN_URL)
        .timeout(Duration::from_secs(120))
        .call()
        .map_err(|e| format!("не удалось скачать установщик WebView2: {e}"))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(WEBVIEW2_DOWNLOAD_LIMIT)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("ошибка загрузки WebView2: {e}"))?;
    if bytes.len() < 100_000 || !bytes.starts_with(b"MZ") {
        return Err("загруженный установщик WebView2 повреждён".to_string());
    }
    fs::write(&setup_path, &bytes)
        .map_err(|e| format!("не удалось сохранить установщик WebView2: {e}"))?;

    let install_result = run_webview2_bootstrapper(&setup_path);
    let _ = fs::remove_file(&setup_path);
    install_result?;

    for _ in 0..30 {
        if is_webview2_available() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Err("WebView2 Runtime установлен, но ещё не обнаружен; перезапустите приложение".to_string())
}

fn http_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(5))
            .timeout(Duration::from_secs(20))
            .user_agent(&format!("YeMax-Desktop/{APP_VERSION}"))
            .build()
    })
}

fn load_app_icon() -> Option<Icon> {
    let (pixels, width, height) = app_pixels()?;
    Icon::from_rgba(pixels, width, height).ok()
}

fn app_pixels() -> Option<(Vec<u8>, u32, u32)> {
    let decoder = png::Decoder::new(std::io::Cursor::new(APP_ICON_PNG));
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    let pixels = buffer[..info.buffer_size()].to_vec();
    Some((pixels, info.width, info.height))
}

fn is_vk_auth(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https" && u.port().is_none() && u.host_str().is_some_and(|host| {
            ["vk.com", "vk.ru", "vkcaptcha.ru"].iter().any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
        })
    })
}

fn handle_navigation(url: &str) -> bool {
    match Url::parse(url) {
        Ok(parsed) => {
            if is_internal_url(&parsed) || is_vk_auth(url) {
                true
            } else {
                open_external(url);
                false
            }
        }
        Err(_) => false,
    }
}

fn is_internal_url(url: &Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    match url.host_str() {
        Some(host) => host == "web.max.ru" || host == "max.ru" || host.ends_with(".max.ru"),
        None => false,
    }
}

fn open_external(url: &str) {
    let Ok(parsed) = Url::parse(url) else {
        return;
    };
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return;
    }
    if is_internal_url(&parsed) {
        return;
    }
    let _ = open::that_detached(parsed.as_str());
}

fn extension_update_dir(data_dir: &Path) -> PathBuf {
    let custom_data_dir = std::env::var("YEMAX_DATA_DIR")
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false);
    if custom_data_dir {
        data_dir.join("yemax-extension")
    } else {
        data_dir
            .parent()
            .map(|parent| parent.join("yemax-extension"))
            .unwrap_or_else(|| data_dir.join("yemax-extension"))
    }
}

fn schedule_relaunch(exe: &Path) {
    let mut command = std::process::Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = command
        .arg("--after-update")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

fn version_parts(value: &str) -> Vec<u64> {
    value
        .trim()
        .trim_start_matches('v')
        .split('.')
        .map(|part| {
            part.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u64>()
                .unwrap_or(0)
        })
        .collect()
}

fn version_greater(candidate: &str, current: &str) -> bool {
    let a = version_parts(candidate);
    let b = version_parts(current);
    let length = a.len().max(b.len()).max(3);
    for index in 0..length {
        let left = *a.get(index).unwrap_or(&0);
        let right = *b.get(index).unwrap_or(&0);
        if left != right {
            return left > right;
        }
    }
    false
}

fn strip_bom(value: &str) -> &str {
    value.trim_start_matches('\u{feff}')
}

fn read_manifest_version_from_dir(dir: &Path) -> Result<String, String> {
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

fn load_initial_extension_script(override_dir: &Path) -> String {
    let embedded = include_str!(concat!(env!("OUT_DIR"), "/extension_bundle.js")).to_string();
    let Ok(installed_version) = read_manifest_version_from_dir(override_dir) else {
        return embedded;
    };
    if !version_greater(&installed_version, EMBEDDED_EXTENSION_VERSION) {
        return embedded;
    }
    match build_extension_bundle(override_dir) {
        Ok(script) => script,
        Err(error) => {
            eprintln!("[YeMax] ignoring invalid extension override: {error}");
            embedded
        }
    }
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

fn mime_for_path(path: &str) -> &'static str {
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

fn base64_encode_bytes(input: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        output.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        output.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        output.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        output.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    output
}

fn build_extension_bundle(root: &Path) -> Result<String, String> {
    let manifest_path = root.join("manifest.json");
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("не удалось прочитать {}: {e}", manifest_path.display()))?;
    let manifest: serde_json::Value =
        serde_json::from_str(strip_bom(&raw)).map_err(|e| format!("manifest.json: {e}"))?;
    if manifest.get("manifest_version").and_then(|v| v.as_u64()) != Some(3) {
        return Err("поддерживается только manifest_version = 3".to_string());
    }

    let mut content_entries: Vec<serde_json::Value> = Vec::new();
    let mut styles: Vec<String> = Vec::new();
    let mut embedded_scripts: Vec<(String, String, String, String, String)> = Vec::new();

    if let Some(scripts) = manifest.get("content_scripts").and_then(|v| v.as_array()) {
        for (index, entry) in scripts.iter().enumerate() {
            let matches: Vec<&str> = entry
                .get("matches")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|m| m.as_str()).collect())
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
                        strip_bom(&source).to_string(),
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
    let background_source = strip_bom(
        &fs::read_to_string(&background_path)
            .map_err(|e| format!("не удалось прочитать {}: {e}", background_path.display()))?,
    )
    .to_string();

    let mut resources = serde_json::Map::new();
    if let Some(groups) = manifest
        .get("web_accessible_resources")
        .and_then(|v| v.as_array())
    {
        for group in groups {
            let matches: Vec<&str> = group
                .get("matches")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|m| m.as_str()).collect())
                .unwrap_or_default();
            if !matches.iter().all(|m| m.starts_with("https://web.max.ru/")) {
                return Err("web_accessible_resources должен быть нацелен только на https://web.max.ru/".to_string());
            }
            if let Some(list) = group.get("resources").and_then(|v| v.as_array()) {
                for res in list {
                    let rel = res
                        .as_str()
                        .ok_or_else(|| "путь ресурса должен быть строкой".to_string())?;
                    let path = safe_join_relative(root, rel)?;
                    let bytes = fs::read(&path)
                        .map_err(|e| format!("не удалось прочитать {}: {e}", path.display()))?;
                    let encoded = base64_encode_bytes(&bytes);
                    resources.insert(
                        rel.to_string(),
                        serde_json::Value::String(format!(
                            "data:{};base64,{encoded}",
                            mime_for_path(rel)
                        )),
                    );
                }
            }
        }
    }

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

    let bundle = json!({
        "manifest": manifest,
        "styles": styles,
        "resources": resources,
        "rulesets": rulesets,
        "content": content_entries,
        "host": "https://web.max.ru/",
    });
    let bundle_json = serde_json::to_string(&bundle).map_err(|e| e.to_string())?;

    let mut background_fn = String::from(
        "function __yemaxBackground(chrome, fetch, setTimeout, clearTimeout, setInterval, clearInterval, console, navigator, location, Response) {\n",
    );
    let import = "importScripts('archive.js');";
    if background_source.contains(import) {
        let archive = fs::read_to_string(root.join("archive.js")).map_err(|e| format!("archive.js: {e}"))?;
        background_fn.push_str(&background_source.replace(import, &archive));
    } else {
        background_fn.push_str(&background_source);
    }
    background_fn.push_str("\n}\n");

    let mut content_fns = String::new();
    let mut content_meta = Vec::new();
    for (index, (id, rel, world, run_at, source)) in embedded_scripts.iter().enumerate() {
        let fn_name = format!("__yemaxContent{index}");
        content_fns.push_str(&format!(
            "function {fn_name}(chrome, fetch, setTimeout, clearTimeout, setInterval, clearInterval, console, Response) {{\n"
        ));
        content_fns.push_str(source);
        content_fns.push_str("\n}\n");
        content_meta.push(format!(
            "{{ id: {}, name: {}, world: {}, runAt: {}, run: {fn_name} }}",
            serde_json::to_string(id).map_err(|e| e.to_string())?,
            serde_json::to_string(rel).map_err(|e| e.to_string())?,
            serde_json::to_string(world).map_err(|e| e.to_string())?,
            serde_json::to_string(run_at).map_err(|e| e.to_string())?,
        ));
    }
    let content_meta_js = format!(
        "const __YEMAX_CONTENT_SCRIPTS__ = [{}];\n",
        content_meta.join(",\n")
    );

    let shim = include_str!("../js/runtime_shim.js");
    let bundle_data = format!("const __YEMAX_BUNDLE__ = {bundle_json};\n");
    let generated = shim
        .replace("__YEMAX_BUNDLE_DATA__;", &bundle_data)
        .replace("__YEMAX_BACKGROUND_FN__;", &background_fn)
        .replace(
            "__YEMAX_CONTENT_FNS__;",
            &format!("{content_fns}{content_meta_js}"),
        );
    if generated.contains("__YEMAX_BUNDLE_DATA__;") || generated.contains("__YEMAX_BACKGROUND_FN__;") || generated.contains("__YEMAX_CONTENT_FNS__;") {
        return Err("runtime_shim.js содержит неразрешённый плейсхолдер".to_string());
    }
    Ok(generated)
}

fn is_safe_zip_entry(name: &str) -> bool {
    if name.is_empty() || name.starts_with('/') || name.starts_with('\\') || name.contains('\\') {
        return false;
    }
    if name.contains(':') {
        return false;
    }
    !Path::new(name).components().any(|component| {
        matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    })
}

fn extract_extension_zip(bytes: &[u8], staging: &Path) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| format!("не удалось открыть zip-архив обновления: {e}"))?;
    if archive.len() > EXTENSION_UPDATE_MAX_FILES {
        return Err("в архиве обновления слишком много файлов".to_string());
    }
    let mut total_bytes: u64 = 0;
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|e| format!("ошибка чтения zip-архива: {e}"))?;
        let name = file.name().replace('\\', "/");
        if name.starts_with("__MACOSX/") || name.ends_with(".DS_Store") {
            continue;
        }
        if !is_safe_zip_entry(&name) {
            return Err(format!("недопустимый путь в архиве обновления: {name}"));
        }
        if name.ends_with('/') {
            fs::create_dir_all(staging.join(&name))
                .map_err(|e| format!("не удалось создать каталог {}: {e}", name))?;
            continue;
        }
        if file.size() > EXTENSION_UPDATE_MAX_FILE_BYTES {
            return Err(format!("файл {name} слишком большой для обновления расширения"));
        }
        let target = staging.join(&name);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("не удалось создать каталог {}: {e}", parent.display()))?;
        }
        let mut content = Vec::new();
        (&mut file)
            .take(EXTENSION_UPDATE_MAX_FILE_BYTES + 1)
            .read_to_end(&mut content)
            .map_err(|e| format!("не удалось распаковать {name}: {e}"))?;
        if content.len() as u64 > EXTENSION_UPDATE_MAX_FILE_BYTES {
            return Err(format!("файл {name} слишком большой для обновления расширения"));
        }
        total_bytes += content.len() as u64;
        if total_bytes > EXTENSION_UPDATE_MAX_TOTAL_BYTES {
            return Err("распакованный архив обновления слишком большой".to_string());
        }
        fs::write(&target, &content)
            .map_err(|e| format!("не удалось записать {}: {e}", target.display()))?;
    }
    Ok(())
}

fn find_extension_root(staging: &Path) -> Option<PathBuf> {
    if staging.join("manifest.json").is_file() {
        return Some(staging.to_path_buf());
    }
    let mut dirs: Vec<PathBuf> = fs::read_dir(staging)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name() != "__MACOSX")
        .filter(|entry| entry.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|entry| entry.path())
        .collect();
    if dirs.len() == 1 {
        let candidate = dirs.remove(0);
        if candidate.join("manifest.json").is_file() {
            return Some(candidate);
        }
    }
    None
}

static EXTENSION_UPDATE_LOCK: Mutex<()> = Mutex::new(());

fn install_extension_zip(bytes: &[u8], override_dir: &Path) -> Result<String, String> {
    let parent = override_dir
        .parent()
        .ok_or_else(|| "не удалось определить каталог для обновления расширения".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("не удалось создать {}: {e}", parent.display()))?;

    let staging = parent.join("yemax-extension-staging");
    let backup = parent.join("yemax-extension-old");
    if staging.exists() {
        fs::remove_dir_all(&staging)
            .map_err(|e| format!("не удалось очистить {}: {e}", staging.display()))?;
    }
    fs::create_dir_all(&staging)
        .map_err(|e| format!("не удалось создать {}: {e}", staging.display()))?;

    if let Err(error) = extract_extension_zip(bytes, &staging) {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    let root = match find_extension_root(&staging) {
        Some(root) => root,
        None => {
            let _ = fs::remove_dir_all(&staging);
            return Err("в архиве обновления не найден manifest.json".to_string());
        }
    };
    let version = match read_manifest_version_from_dir(&root) {
        Ok(version) => version,
        Err(error) => {
            let _ = fs::remove_dir_all(&staging);
            return Err(error);
        }
    };
    let current_version = read_manifest_version_from_dir(override_dir)
        .unwrap_or_else(|_| EMBEDDED_EXTENSION_VERSION.to_string());
    if !version_greater(&version, &current_version) {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!(
            "архив содержит версию {version}, она не новее установленной {current_version}"
        ));
    }
    if let Err(error) = build_extension_bundle(&root) {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("архив обновления не прошёл проверку: {error}"));
    }

    let _ = fs::remove_dir_all(&backup);
    let had_old = override_dir.exists();
    if had_old {
        if let Err(error) = fs::rename(override_dir, &backup) {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!("не удалось сохранить старую версию расширения: {error}"));
        }
    }
    if let Err(error) = fs::rename(&root, override_dir) {
        if had_old {
            let _ = fs::rename(&backup, override_dir);
        }
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("не удалось установить обновление расширения: {error}"));
    }
    let _ = fs::remove_dir_all(&staging);
    let _ = fs::remove_dir_all(&backup);
    Ok(version)
}

fn is_allowed_extension_update_url(url: &str) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "https" || parsed.username() != "" || parsed.password().is_some() || parsed.port().is_some() {
        return false;
    }
    if parsed.host_str() != Some("github.com") {
        return false;
    }
    let path = parsed.path().to_ascii_lowercase();
    path.starts_with("/team-yemax/web/releases/download/") && path.ends_with("/yemax-browser.zip")
}

fn is_allowed_extension_asset_final_url(url: &str) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    parsed.scheme() == "https"
        && parsed.port().is_none()
        && parsed
            .host_str()
            .map(|host| host == "github.com" || host.ends_with(".githubusercontent.com"))
            .unwrap_or(false)
}

fn fetch_extension_update_zip(url: &str) -> Result<Vec<u8>, String> {
    if !is_allowed_extension_update_url(url) {
        return Err("ссылка на обновление расширения не разрешена".to_string());
    }
    let response = http_agent()
        .get(url)
        .timeout(Duration::from_secs(60))
        .call()
        .map_err(|e| format!("не удалось скачать обновление расширения: {e}"))?;
    if !is_allowed_extension_asset_final_url(response.get_url()) {
        return Err("перенаправление на недопустимый хост при загрузке обновления".to_string());
    }
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(EXTENSION_UPDATE_ZIP_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("ошибка загрузки обновления расширения: {e}"))?;
    if bytes.len() as u64 > EXTENSION_UPDATE_ZIP_LIMIT {
        return Err("архив обновления расширения слишком большой".to_string());
    }
    if !bytes.starts_with(b"PK") {
        return Err("загруженный файл обновления не является zip-архивом".to_string());
    }
    Ok(bytes)
}

fn install_extension_update(url: &str, override_dir: &Path) -> Result<serde_json::Value, String> {
    let _guard = EXTENSION_UPDATE_LOCK
        .try_lock()
        .map_err(|_| "обновление расширения уже выполняется".to_string())?;
    let bytes = fetch_extension_update_zip(url)?;
    let version = install_extension_zip(&bytes, override_dir)?;
    Ok(json!({"ok": true, "version": version}))
}

fn webview_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("YEMAX_DATA_DIR") {
        let custom = custom.trim();
        if !custom.is_empty() {
            let path = PathBuf::from(custom);
            if ensure_writable_dir(&path) {
                return path;
            }
        }
    }

    #[cfg(windows)]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.join("portable.flag").exists() {
                    let path = dir.join("data").join("webview");
                    if ensure_writable_dir(&path) {
                        return path;
                    }
                }
            }
        }
    }

    let standard = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("YeMax")
        .join("webview");
    if ensure_writable_dir(&standard) {
        return standard;
    }

    let fallback = std::env::temp_dir().join("yemax-desktop-webview");
    let _ = fs::create_dir_all(&fallback);
    fallback
}

fn ensure_writable_dir(path: &std::path::Path) -> bool {
    if fs::create_dir_all(path).is_err() {
        return false;
    }
    let probe = path.join(".yemax-write-test");
    match fs::write(&probe, b"ok") {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn is_allowed_bridge_url(url: &str) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "https" || parsed.username() != "" || parsed.password().is_some() {
        return false;
    }
    match (parsed.host_str(), parsed.path()) {
        (
            Some("hub.mos.ru"),
            "/ratcraft/max-badges/raw/main/badges.txt",
        ) => true,
        (
            Some("api.github.com"),
            "/repos/Team-YeMax/web/releases/latest",
        ) => true,
        _ => false,
    }
}

fn handle_bridge_message(body: &str, proxy: EventLoopProxy<UserEvent>, extension_dir: PathBuf) {
    let Ok(request) = serde_json::from_str::<BridgeRequest>(body) else {
        return;
    };
    if request.id.is_empty() {
        return;
    }
    match request.kind.as_str() {
        "http" => {
            std::thread::spawn(move || {
                let payload = match fetch_bridge(&request) {
                    Ok(response) => response,
                    Err(error) => json!({
                        "id": request.id,
                        "error": error,
                    }),
                };
                let script = format!(
                    "window.__YEMAX_NATIVE_DELIVER__ && window.__YEMAX_NATIVE_DELIVER__({});",
                    payload
                );
                let _ = proxy.send_event(UserEvent::HttpResponse(script));
            });
        }
        "install_extension_update" => {
            std::thread::spawn(move || {
                let (script, installed) = match install_extension_update(&request.url, &extension_dir)
                {
                    Ok(mut value) => {
                        if let Some(object) = value.as_object_mut() {
                            object.insert("id".to_string(), json!(request.id));
                        }
                        let script = format!(
                            "window.__YEMAX_NATIVE_DELIVER__ && window.__YEMAX_NATIVE_DELIVER__({});",
                            value
                        );
                        (script, true)
                    }
                    Err(error) => {
                        let payload = json!({
                            "id": request.id,
                            "error": error,
                        });
                        let script = format!(
                            "window.__YEMAX_NATIVE_DELIVER__ && window.__YEMAX_NATIVE_DELIVER__({});",
                            payload
                        );
                        (script, false)
                    }
                };
                let _ = proxy.send_event(UserEvent::ExtensionUpdateResult { script, installed });
            });
        }
        _ => {}
    }
}

fn fetch_bridge(request: &BridgeRequest) -> Result<serde_json::Value, String> {
    if !is_allowed_bridge_url(&request.url) {
        return Err("URL is not allowed by the YeMax desktop bridge".to_string());
    }

    let mut call = http_agent().get(&request.url);
    for (name, value) in &request.headers {
        let lower = name.to_ascii_lowercase();
        if lower == "accept" || lower == "x-github-api-version" {
            call = call.set(name, value);
        }
    }

    match call.call() {
        Ok(response) => read_bridge_response(response, request.id.clone()),
        Err(ureq::Error::Status(code, response)) => {
            let status_text = response.status_text().to_string();
            let final_url = response.get_url().to_string();
            let body = read_limited_body(response).unwrap_or_default();
            Ok(json!({
                "id": request.id,
                "ok": false,
                "status": code,
                "statusText": status_text,
                "url": final_url,
                "body": body,
            }))
        }
        Err(error) => Err(format!("network request failed: {error}")),
    }
}

fn read_bridge_response(
    response: ureq::Response,
    id: String,
) -> Result<serde_json::Value, String> {
    let status = response.status();
    let status_text = response.status_text().to_string();
    let final_url = response.get_url().to_string();
    let body = read_limited_body(response)?;
    Ok(json!({
        "id": id,
        "ok": (200..300).contains(&status),
        "status": status,
        "statusText": status_text,
        "url": final_url,
        "body": body,
    }))
}

fn read_limited_body(response: ureq::Response) -> Result<String, String> {
    let mut body = String::new();
    response
        .into_reader()
        .take(MAX_BRIDGE_BODY_BYTES)
        .read_to_string(&mut body)
        .map_err(|e| format!("cannot read response: {e}"))?;
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_process_is_blocked_until_exit() {
        const PROBE: &str = "YEMAX_TEST_INSTANCE_PATH";
        if let Some(path) = std::env::var_os(PROBE) {
            assert!(lock_instance(Path::new(&path), false).unwrap().is_none());
            return;
        }
        let dir = unique_test_dir("instance");
        let path = dir.join("instance.lock");
        let first = lock_instance(&path, false).unwrap().unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::duplicate_process_is_blocked_until_exit"])
            .env(PROBE, &path)
            .output()
            .unwrap();
        assert!(child.status.success());
        assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
        drop(first);
        assert!(lock_instance(&path, false).unwrap().is_some());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn update_relaunch_waits_for_previous_instance() {
        let dir = unique_test_dir("relaunch");
        let path = dir.join("instance.lock");
        let first = lock_instance(&path, false).unwrap().unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            drop(first);
        });
        assert!(lock_instance(&path, true).unwrap().is_some());
        release.join().unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bridge_allows_only_the_two_read_only_feeds() {
        assert!(is_allowed_bridge_url(
            "https://hub.mos.ru/ratcraft/max-badges/raw/main/badges.txt"
        ));
        assert!(is_allowed_bridge_url(
            "https://api.github.com/repos/Team-YeMax/web/releases/latest"
        ));
        assert!(!is_allowed_bridge_url(
            "http://api.github.com/repos/Team-YeMax/web/releases/latest"
        ));
        assert!(!is_allowed_bridge_url(
            "https://api.github.com/repos/Other/Repo/releases/latest"
        ));
        assert!(!is_allowed_bridge_url(
            "https://hub.mos.ru/ratcraft/max-badges/raw/main/other.txt"
        ));
        assert!(!is_allowed_bridge_url(
            "https://user:pass@api.github.com/repos/Team-YeMax/web/releases/latest"
        ));
        assert!(!is_allowed_bridge_url("https://example.com/"));
        assert!(!is_allowed_bridge_url("file:///etc/passwd"));
    }

    #[cfg(windows)]
    #[test]
    fn webview2_args_keep_defaults_and_append_optional_port() {
        let base = build_webview2_args(None);
        assert!(base.contains("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection"));
        assert!(base.contains("--autoplay-policy=no-user-gesture-required"));
        assert!(!base.contains("--remote-debugging-port"));

        let with_port = build_webview2_args(Some("19333"));
        assert!(with_port.ends_with("--remote-debugging-port=19333"));
    }

    #[test]
    fn internal_navigation_is_limited_to_max_hosts_over_https() {
        assert!(is_internal_url(&Url::parse("https://web.max.ru/").unwrap()));
        assert!(is_internal_url(&Url::parse("https://web.max.ru/0").unwrap()));
        assert!(is_internal_url(&Url::parse("https://max.ru/").unwrap()));
        assert!(is_internal_url(&Url::parse("https://id.max.ru/login").unwrap()));
        assert!(!is_internal_url(&Url::parse("http://web.max.ru/").unwrap()));
        assert!(!is_internal_url(&Url::parse("https://web.max.ru.evil.example/").unwrap()));
        assert!(!is_internal_url(&Url::parse("https://evil.example/").unwrap()));
        assert!(!is_internal_url(&Url::parse("javascript:alert(1)").unwrap()));
        assert!(!is_internal_url(&Url::parse("file:///C:/Windows/win.ini").unwrap()));
    }

    fn add_zip_entry(
        writer: &mut zip::ZipWriter<std::io::Cursor<Vec<u8>>>,
        name: &str,
        data: &[u8],
    ) {
        use std::io::Write;
        let options = zip::write::FileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        writer.start_file(name, options).unwrap();
        writer.write_all(data).unwrap();
    }

    fn make_extension_zip(version: &str, extra: Option<(&str, &[u8])>) -> Vec<u8> {
        let manifest = json!({
            "manifest_version": 3,
            "name": "YeMax",
            "version": version,
            "background": {"service_worker": "background.js"},
            "content_scripts": [{
                "matches": ["https://web.max.ru/*"],
                "js": ["content/page-guard.js", "content/content.js"],
                "css": ["content/content.css"],
                "run_at": "document_start",
                "world": "MAIN"
            }],
            "web_accessible_resources": [{
                "resources": ["icons/supporter.gif"],
                "matches": ["https://web.max.ru/*"]
            }],
            "declarative_net_request": {
                "rule_resources": [{"id": "analytics", "enabled": true, "path": "rules/analytics.json"}]
            }
        });
        let manifest_bytes = serde_json::to_vec(&manifest).unwrap();
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        add_zip_entry(&mut writer, "manifest.json", &manifest_bytes);
        add_zip_entry(&mut writer, "background.js", b"console.log('bg');");
        add_zip_entry(&mut writer, "content/page-guard.js", b"window.__pg = true;");
        add_zip_entry(&mut writer, "content/content.js", b"window.__c = true;");
        add_zip_entry(&mut writer, "content/content.css", b"body {}");
        add_zip_entry(&mut writer, "icons/supporter.gif", b"GIF89a");
        add_zip_entry(&mut writer, "rules/analytics.json", b"[]");
        if let Some((name, data)) = extra {
            add_zip_entry(&mut writer, name, data);
        }
        writer.finish().unwrap().into_inner()
    }

    fn unique_test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "yemax-update-test-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn vk_auth_stays_in_webview() {
        assert!(is_vk_auth("https://id.vk.com/captcha"));
        assert!(is_vk_auth("https://captcha.vk.ru/"));
        assert!(!is_vk_auth("https://vk.com.example.org/"));
        assert!(!is_vk_auth("http://id.vk.com/"));
    }

    #[test]
    fn windows_zip_paths_and_portable_assets() {
        let dir = unique_test_dir("windows");
        let bytes = make_extension_zip("9999.1", Some((r"icons\test.png", b"test")));
        extract_extension_zip(&bytes, &dir).unwrap();
        assert!(dir.join("icons/test.png").is_file());
        let bad = make_extension_zip("9999.1", Some((r"..\evil.txt", b"bad")));
        assert!(extract_extension_zip(&bad, &dir).is_err());
        assert!(!is_allowed_extension_update_url(
            "https://github.com/Team-YeMax/web/releases/download/v2/YeMax-portable.zip"
        ));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bundled_extension_can_also_be_loaded_as_update() {
        let bundle = build_extension_bundle(Path::new(env!("YEMAX_EXTENSION_DIR"))).unwrap();
        assert!(!bundle.contains("importScripts('archive.js')"));
        assert!(bundle.contains("yemax-archive"));
    }

    #[test]
    fn version_comparison_handles_numeric_parts() {
        assert!(version_greater("1.6.3", "1.6.2"));
        assert!(version_greater("1.10.0", "1.9.9"));
        assert!(version_greater("v2.0", "1.99.99"));
        assert!(!version_greater("1.6.2", "1.6.2"));
        assert!(!version_greater("1.6.1", "1.6.2"));
    }

    #[test]
    fn update_urls_are_restricted_to_the_official_github_release_zip() {
        assert!(!is_allowed_extension_update_url(
            "https://github.com/Team-YeMax/desktop/releases/download/v1.11.2/yemax-browser.zip"
        ));
        assert!(is_allowed_extension_update_url(
            "https://github.com/Team-YeMax/web/releases/download/v1.6.3/yemax-browser.zip"
        ));
        assert!(is_allowed_extension_update_url(
            "https://github.com/Team-YeMax/web/releases/download/v1.6.3/yemax-browser.zip?download=1"
        ));
        assert!(!is_allowed_extension_update_url(
            "http://github.com/Team-YeMax/web/releases/download/v1.6.3/yemax-browser.zip"
        ));
        assert!(!is_allowed_extension_update_url(
            "https://github.com/Other/Repo/releases/download/v1.6.3/yemax-browser.zip"
        ));
        assert!(!is_allowed_extension_update_url(
            "https://github.com/Team-YeMax/web/releases/download/v1.6.3/yemenyu-extension.crx"
        ));
        assert!(!is_allowed_extension_update_url(
            "https://user:pass@github.com/Team-YeMax/web/releases/download/v1.6.3/x.zip"
        ));
        assert!(is_allowed_extension_asset_final_url(
            "https://objects.githubusercontent.com/github-production-release-asset-123/file.zip"
        ));
        assert!(!is_allowed_extension_asset_final_url(
            "https://objects.githubusercontent.com.evil.example/file.zip"
        ));
    }

    #[test]
    fn extension_zip_installs_validates_and_rejects_bad_archives() {
        let base = unique_test_dir("valid");
        let override_dir = base.join("yemax-extension");

        let zip_v1 = make_extension_zip("9999.0.0", None);
        assert_eq!(
            install_extension_zip(&zip_v1, &override_dir).unwrap(),
            "9999.0.0"
        );
        assert!(override_dir.join("manifest.json").is_file());
        let override_script = load_initial_extension_script(&override_dir);
        assert!(override_script.contains("\"version\":\"9999.0.0\""));
        assert!(override_script.contains("__yemaxContent0"));

        assert!(install_extension_zip(&zip_v1, &override_dir).is_err());

        let zip_v2 = make_extension_zip("9999.0.1", None);
        assert_eq!(
            install_extension_zip(&zip_v2, &override_dir).unwrap(),
            "9999.0.1"
        );
        assert!(build_extension_bundle(&override_dir)
            .unwrap()
            .contains("\"version\":\"9999.0.1\""));
        let _ = fs::remove_dir_all(&base);

        let base_bad = unique_test_dir("traversal");
        let bad_override = base_bad.join("yemax-extension");
        let bad_zip = make_extension_zip("9999.0.0", Some(("../evil.txt", b"bad")));
        assert!(install_extension_zip(&bad_zip, &bad_override).is_err());
        assert!(!base_bad.join("evil.txt").exists());
        assert!(!bad_override.exists());
        let _ = fs::remove_dir_all(&base_bad);
    }
}
