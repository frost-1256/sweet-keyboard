//! Syncs Sweet Keyboard's color theme with Sweet IME's settings
//! (`~/.config/sweet-ime/config.txt` and `user_theme.txt`).

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sweet_keyboard_view::Theme;

/// `$XDG_CONFIG_HOME/sweet-ime`, falling back to `$HOME/.config/sweet-ime`.
/// Matches Sweet IME's `crates/engine/src/paths.rs`.
pub fn config_dir() -> Option<PathBuf> {
    config_dir_from(
        std::env::var_os("XDG_CONFIG_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    )
}

fn config_dir_from(
    xdg_config_home: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    let base = xdg_config_home
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            home.filter(|h| !h.is_empty())
                .map(|h| Path::new(h).join(".config"))
        })?;
    Some(base.join("sweet-ime"))
}

/// Watches Sweet IME's `config.txt` and `user_theme.txt` by modification time
/// and returns a new [`Theme`] whenever they change.
pub struct SweetThemeWatcher {
    dir: PathBuf,
    stamp: (Option<SystemTime>, Option<SystemTime>),
    last_dark: Option<bool>,
}

impl SweetThemeWatcher {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            stamp: (None, None),
            last_dark: None,
        }
    }

    /// Reads the current Sweet IME theme if files exist and changed (or on the
    /// first call). Returns `None` if nothing changed or Sweet IME has no config.
    pub fn refresh(&mut self, system_dark: bool) -> Option<Theme> {
        let cfg_path = self.dir.join("config.txt");
        let user_path = self.dir.join("user_theme.txt");
        let stamp = (mtime(&cfg_path), mtime(&user_path));
        if self.last_dark == Some(system_dark) && stamp == self.stamp {
            return None;
        }
        self.stamp = stamp;
        self.last_dark = Some(system_dark);
        load_from_dir(&self.dir, system_dark)
    }
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

/// Loads the active Sweet IME theme from `dir` (`config.txt` and, when
/// `theme = custom`, `user_theme.txt`).
pub fn load_from_dir(dir: &Path, system_dark: bool) -> Option<Theme> {
    let cfg = std::fs::read_to_string(dir.join("config.txt")).ok()?;
    let id = parse_config_theme(&cfg)?;
    if id.eq_ignore_ascii_case("custom") {
        let user_text = std::fs::read_to_string(dir.join("user_theme.txt")).unwrap_or_default();
        return Some(parse_user_theme(&user_text));
    }
    theme_from_sweet_id(&id, system_dark)
}

/// Extracts `theme = <id>` from Sweet IME's `config.txt`.
pub fn parse_config_theme(text: &str) -> Option<String> {
    let mut found = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if k.trim() == "theme" {
            let v = v.split('#').next().unwrap_or("").trim();
            if !v.is_empty() {
                found = Some(v.to_owned());
            }
        }
    }
    found
}

/// Maps a Sweet IME built-in theme id (`default`, `light`, `dark`, `sakura`,
/// `matcha`, `midnight`, `lavender`, `dracula`, `adwaita`) to a keyboard [`Theme`].
pub fn theme_from_sweet_id(id: &str, system_dark: bool) -> Option<Theme> {
    match id.trim().to_ascii_lowercase().as_str() {
        "default" | "adwaita" => Some(Theme::by_index(0, system_dark)),
        "light" => Some(Theme::by_index(1, false)),
        "dark" => Some(Theme::by_index(2, true)),
        "sakura" => Some(Theme::by_index(4, false)),
        "matcha" => Some(Theme::by_index(5, false)),
        "midnight" => Some(Theme::by_index(6, true)),
        "lavender" => Some(Theme::by_index(7, false)),
        "dracula" => Some(Theme::by_index(8, true)),
        _ => None,
    }
}

/// Builds a keyboard [`Theme`] from Sweet IME's `user_theme.txt` colors.
pub fn parse_user_theme(text: &str) -> Theme {
    let mut bg = [0x1e_u8, 0x20, 0x28];
    let mut text_rgb = [0xf2_u8, 0xf4, 0xf8];
    let mut sub = [0xa6_u8, 0xac, 0xbe];
    let mut accent = [0x60_u8, 0xa5, 0xfa];
    let mut border = None;

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim();
        let v = v.find(char::is_whitespace).map_or(v, |i| &v[..i]);
        match k.trim() {
            "bg" => {
                if let Some(c) = parse_hex(v) {
                    bg = c;
                }
            }
            "text" => {
                if let Some(c) = parse_hex(v) {
                    text_rgb = c;
                }
            }
            "sub" => {
                if let Some(c) = parse_hex(v) {
                    sub = c;
                }
            }
            "accent" => {
                if let Some(c) = parse_hex(v) {
                    accent = c;
                }
            }
            "border" => {
                if let Some(c) = parse_hex(v) {
                    border = Some(c);
                }
            }
            _ => {}
        }
    }

    let dark = is_dark_rgb(bg);
    let key = if dark {
        blend(bg, [255, 255, 255], 0.10)
    } else {
        blend(bg, [255, 255, 255], 0.65)
    };
    let special_base = border.unwrap_or(key);
    let special_key = blend(special_base, accent, if dark { 0.22 } else { 0.20 });
    let pressed = blend(key, accent, if dark { 0.35 } else { 0.30 });

    Theme::palette(
        dark,
        pack_rgb(bg),
        pack_rgb(key),
        pack_rgb(special_key),
        pack_rgb(pressed),
        pack_rgb(text_rgb),
        pack_rgb(sub),
        pack_rgb(accent),
    )
}

fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let hex = s.strip_prefix('#').unwrap_or(s);
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

fn pack_rgb(c: [u8; 3]) -> u32 {
    ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32)
}

fn blend(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let mix = |x: u8, y: u8| -> u8 {
        ((x as f32) * (1.0 - t) + (y as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2])]
}

fn is_dark_rgb(c: [u8; 3]) -> bool {
    let lin = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]) < 0.179
}

/// Queries `org.freedesktop.portal.Settings` for the desktop color scheme
/// (`1` = prefer dark). Falls back to `false` when unavailable.
#[cfg(target_os = "linux")]
pub fn system_prefers_dark() -> bool {
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::OwnedValue;

    let Ok(conn) = Connection::session() else {
        return false;
    };
    let Ok(proxy) = Proxy::new(
        &conn,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    ) else {
        return false;
    };
    let Ok(val) =
        proxy.call::<_, _, OwnedValue>("ReadOne", &("org.freedesktop.appearance", "color-scheme"))
    else {
        return false;
    };
    u32::try_from(val).ok() == Some(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_config_txt_theme_line() {
        let src = "# Sweet IME settings\nzenz = true\ntheme = dracula # comment\n";
        assert_eq!(parse_config_theme(src).as_deref(), Some("dracula"));
        assert_eq!(parse_config_theme("# empty\n"), None);
    }

    #[test]
    fn maps_builtin_sweet_ime_ids() {
        assert_eq!(
            theme_from_sweet_id("light", true),
            Some(Theme::sweet(false))
        );
        assert_eq!(theme_from_sweet_id("dark", false), Some(Theme::sweet(true)));
        assert_eq!(
            theme_from_sweet_id("default", true),
            Some(Theme::sweet(true))
        );
        assert_eq!(
            theme_from_sweet_id("dracula", false),
            Some(Theme::by_index(8, false))
        );
        assert_eq!(
            theme_from_sweet_id("sakura", true),
            Some(Theme::by_index(4, true))
        );
        assert_eq!(theme_from_sweet_id("unknown", false), None);
    }

    #[test]
    fn parses_custom_user_theme_txt() {
        let src =
            "bg = #101420\ntext = #eef2ff\nsub = #94a3b8\naccent = #ff66aa\nborder = #263044\n";
        let t = parse_user_theme(src);
        assert!(t.dark);
        assert_eq!(t.background.to_array(), [0x10, 0x14, 0x20, 0xff]);
        assert_eq!(t.text.to_array(), [0xee, 0xf2, 0xff, 0xff]);
        assert_eq!(t.accent.to_array(), [0xff, 0x66, 0xaa, 0xff]);
    }

    #[test]
    fn watcher_reloads_from_temp_dir() {
        let dir =
            std::env::temp_dir().join(format!("sweet-keyboard-sync-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.txt"), "theme = matcha\n").unwrap();

        let mut watcher = SweetThemeWatcher::new(dir.clone());
        assert_eq!(watcher.refresh(false), Some(Theme::by_index(5, false)));
        // Unchanged files return None.
        assert_eq!(watcher.refresh(false), None);

        // Changing system_dark forces re-evaluation for default themes.
        std::fs::write(dir.join("config.txt"), "theme = default\n").unwrap();
        assert_eq!(watcher.refresh(true), Some(Theme::sweet(true)));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
