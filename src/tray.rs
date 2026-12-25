use crate::{app_pixels, UserEvent};
use auto_launch::{AutoLaunch, AutoLaunchBuilder, WindowsEnableMode};
use std::path::{Path, PathBuf};
use tao::event_loop::EventLoopProxy;
use tao::window::Window;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub struct Tray {
    icon: TrayIcon,
    normal: Icon,
    marked: Icon,
    unread: bool,
    startup: Option<AutoLaunch>,
    auto: CheckMenuItem,
    hidden: CheckMenuItem,
    flag: PathBuf,
}

pub fn has_unread(title: &str) -> bool {
    let title = title.trim_start();
    let number = title.trim_start_matches(['(', '[']);
    let rest = number.trim_start_matches(|c: char| c.is_ascii_digit());
    let digits = &number[..number.len() - rest.len()];
    if !digits.bytes().any(|b| b != b'0') {
        return false;
    }

    let suffix = rest.trim_start_matches('+').trim_start();
    if title.starts_with(['(', '[']) && suffix.starts_with([')', ']']) {
        return true;
    }

    let suffix = suffix.to_lowercase();
    suffix.starts_with("непрочитан")
        || suffix.starts_with("новых сообщ")
        || suffix.starts_with("новое сообщ")
        || suffix.starts_with("новых чат")
        || suffix.starts_with("unread")
        || suffix.starts_with("new message")
}

fn startup() -> Option<AutoLaunch> {
    let path = std::env::var_os("APPIMAGE")
        .filter(|_| cfg!(target_os = "linux"))
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_file())
        .or_else(|| std::env::current_exe().ok())?;
    AutoLaunchBuilder::new()
        .set_app_name("YeMax")
        .set_app_path(path.to_str()?)
        .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
        .build()
        .ok()
}

fn mark(pixels: &mut [u8], width: u32, height: u32) {
    for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let x = (i as u32 % width) as f32 / width as f32 - 0.79;
        let y = (i as u32 / width) as f32 / height as f32 - 0.21;
        let d = x * x + y * y;
        if d <= 0.20 * 0.20 {
            pixel.copy_from_slice(if d <= 0.16 * 0.16 {
                &[245, 47, 67, 255]
            } else {
                &[255, 255, 255, 255]
            });
        }
    }
}

pub fn show(window: &Window) {
    window.set_visible(true);
    window.set_minimized(false);
    window.set_focus();
}

pub fn available() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--timeout",
                "2",
                "--dest",
                "org.kde.StatusNotifierWatcher",
                "--object-path",
                "/StatusNotifierWatcher",
                "--method",
                "org.freedesktop.DBus.Properties.Get",
                "org.kde.StatusNotifierWatcher",
                "IsStatusNotifierHostRegistered",
            ])
            .output()
            .is_ok_and(|r| {
                r.status.success() && String::from_utf8_lossy(&r.stdout).contains("true")
            })
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

impl Tray {
    pub fn new(
        proxy: EventLoopProxy<UserEvent>,
        flag: PathBuf,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let (mut pixels, w, h) = app_pixels().ok_or("invalid tray PNG")?;
        let normal = Icon::from_rgba(pixels.clone(), w, h)?;
        mark(&mut pixels, w, h);
        let marked = Icon::from_rgba(pixels, w, h)?;
        let startup = startup();
        let enabled = startup.as_ref().and_then(|a| a.is_enabled().ok());
        let auto = CheckMenuItem::with_id(
            "auto",
            "Запускать с системой",
            enabled.is_some(),
            enabled.unwrap_or(false),
            None,
        );
        let hidden = CheckMenuItem::with_id(
            "hidden",
            "Запускать свёрнутым в трей",
            true,
            flag.is_file(),
            None,
        );
        let menu = Menu::new();
        menu.append_items(&[
            &MenuItem::with_id("open", "Открыть YeMax", true, None),
            &MenuItem::with_id("hide", "Скрыть в трей", true, None),
            &PredefinedMenuItem::separator(),
            &auto,
            &hidden,
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("quit", "Выход", true, None),
        ])?;
        let icon = TrayIconBuilder::new()
            .with_tooltip("YeMax")
            .with_icon(normal.clone())
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(cfg!(target_os = "macos"))
            .build()?;
        let clicks = proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if !cfg!(target_os = "macos")
                && matches!(
                    event,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                )
            {
                let _ = clicks.send_event(UserEvent::Tray("open".into()));
            }
        }));
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
            let _ = proxy.send_event(UserEvent::Tray(event.id.0));
        })));
        Ok(Self {
            icon,
            normal,
            marked,
            unread: false,
            startup,
            auto,
            hidden,
            flag,
        })
    }

    pub fn update(&mut self, unread: bool) {
        if self.unread == unread {
            return;
        }
        let icon = if unread { &self.marked } else { &self.normal };
        if self.icon.set_icon(Some(icon.clone())).is_ok() {
            self.unread = unread;
            let _ = self.icon.set_tooltip(Some(if unread {
                "YeMax — непрочитанные сообщения"
            } else {
                "YeMax"
            }));
        }
    }

    pub fn setting(&self, id: &str) -> Result<(), Box<dyn std::error::Error>> {
        match id {
            "auto" => {
                let app = self.startup.as_ref().ok_or("autostart unavailable")?;
                let result = if self.auto.is_checked() {
                    app.enable()
                } else {
                    app.disable()
                };
                self.auto.set_checked(app.is_enabled().unwrap_or(false));
                result?;
            }
            "hidden" => {
                let result = set_hidden(&self.flag, self.hidden.is_checked());
                self.hidden.set_checked(self.flag.is_file());
                result?;
            }
            _ => {}
        }
        Ok(())
    }
}

fn set_hidden(flag: &Path, hidden: bool) -> std::io::Result<()> {
    if hidden {
        std::fs::write(flag, b"1")
    } else if flag.is_file() {
        std::fs::remove_file(flag)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn titles() {
        for title in [
            "32 непрочитанных чата",
            "1 непрочитанный чат",
            "(2) MAX",
            "[99+] MAX",
            "8 unread chats",
            "  2 НЕПРОЧИТАННЫХ чата",
            "4 New Messages",
        ] {
            assert!(has_unread(title), "{title}");
        }
        for title in [
            "MAX",
            "0 непрочитанных чатов",
            "(0) MAX",
            "2026 новости",
            "",
        ] {
            assert!(!has_unread(title), "{title}");
        }
    }

    #[test]
    fn indicator_preserves_app_icon() {
        let (mut p, w, h) = app_pixels().unwrap();
        let original = p.clone();
        mark(&mut p, w, h);
        assert_ne!(p, original);
        assert_eq!(&p[p.len() / 2..], &original[p.len() / 2..]);
    }

    #[test]
    fn hidden_preference() {
        let dir = std::env::temp_dir().join(format!("yemax-pref-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let flag = dir.join("start-hidden");
        set_hidden(&flag, true).unwrap();
        assert!(flag.is_file());
        set_hidden(&flag, false).unwrap();
        assert!(!flag.exists());
        std::fs::remove_dir(dir).unwrap();
    }
}
