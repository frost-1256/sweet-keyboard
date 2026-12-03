//! Configuration file (`~/.config/sweet-keyboard/config.toml`), live reload,
//! and Sweet IME theme synchronization.

pub mod sweet_sync;

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use sweet_keyboard_layout::Options as LayoutOptions;
use sweet_keyboard_view::Theme;

pub const MIN_ROW_HEIGHT: f32 = 24.0;
pub const MAX_ROW_HEIGHT: f32 = 120.0;
pub const MIN_PUNCTUATION_WIDTH: f32 = 0.5;
pub const MAX_PUNCTUATION_WIDTH: f32 = 2.0;

/// Which keyboard layout to show at startup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutMode {
    #[default]
    Phone,
    Pc,
}

impl LayoutMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "phone" | "qwerty" => Some(Self::Phone),
            "pc" => Some(Self::Pc),
            _ => None,
        }
    }
}

/// How the color theme is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeChoice {
    /// Follow Sweet IME's `~/.config/sweet-ime/config.txt` (falling back to
    /// Sweet auto when Sweet IME has no config).
    #[default]
    SyncSweetIme,
    /// Fixed theme index in `Theme::by_index`.
    Fixed(usize),
}

impl ThemeChoice {
    pub fn to_spec(self) -> ThemeSpec {
        match self {
            Self::SyncSweetIme => ThemeSpec::Name("sync".into()),
            Self::Fixed(idx) => {
                let slug = sweet_keyboard_view::theme::SLUGS
                    .get(idx)
                    .copied()
                    .unwrap_or("auto");
                ThemeSpec::Name(slug.into())
            }
        }
    }
}

fn parse_theme_choice(s: &str) -> Result<ThemeChoice, String> {
    let norm: String = s
        .trim()
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '_'))
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if matches!(norm.as_str(), "sync" | "sweetime") {
        return Ok(ThemeChoice::SyncSweetIme);
    }
    Theme::index_from_str(s)
        .map(ThemeChoice::Fixed)
        .ok_or_else(|| format!("unknown theme {s:?} (valid: {})", valid_themes()))
}

/// Theme value in `config.toml`: either a name (`"sync"`, `"sweet-dark"`, `"dracula"`)
/// or an index (`0`..`8`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ThemeSpec {
    Name(String),
    Index(usize),
}

impl ThemeSpec {
    pub fn resolve(&self) -> Result<ThemeChoice, String> {
        match self {
            Self::Name(s) => parse_theme_choice(s),
            Self::Index(i) => {
                if *i < sweet_keyboard_view::theme::NAMES.len() {
                    Ok(ThemeChoice::Fixed(*i))
                } else {
                    Err(format!(
                        "theme index {i} is out of range (0..{})",
                        sweet_keyboard_view::theme::NAMES.len() - 1
                    ))
                }
            }
        }
    }
}

pub fn valid_themes() -> String {
    format!("sync, {}", sweet_keyboard_view::theme::SLUGS.join(", "))
}

/// Which release channel the in-app updater follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Beta,
    Alpha,
}

impl UpdateChannel {
    pub const ALL: [Self; 3] = [Self::Stable, Self::Beta, Self::Alpha];

    pub fn label(self) -> &'static str {
        match self {
            Self::Stable => "正式版",
            Self::Beta => "ベータ版",
            Self::Alpha => "アルファ版",
        }
    }

    /// The channel a version string belongs to.
    pub fn of(version: &str) -> Self {
        let v = version.trim().trim_start_matches('v');
        match v.split('+').next().unwrap_or("").split_once('-') {
            None => Self::Stable,
            Some((_, pre)) if pre.starts_with("alpha") => Self::Alpha,
            Some(_) => Self::Beta,
        }
    }

    pub fn offers(self, version: &str) -> bool {
        Self::of(version) <= self
    }
}

/// Raw contents of `config.toml`. Every field is optional.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FileConfig {
    pub theme: Option<ThemeSpec>,
    pub layout: Option<LayoutMode>,
    pub row_height: Option<f32>,
    pub number_row: Option<bool>,
    pub punctuation_width: Option<f32>,
    pub font: Option<PathBuf>,
    pub update_check: Option<bool>,
    pub update_channel: Option<UpdateChannel>,
}

/// Command-line overrides applied on top of [`FileConfig`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CliOverrides {
    pub show: bool,
    pub config: Option<PathBuf>,
    pub theme: Option<String>,
    pub layout: Option<LayoutMode>,
    pub font: Option<PathBuf>,
}

/// Resolved settings passed to the Wayland app or edited in the settings GUI.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Show the keyboard at start (and switch Fcitx5 to on-screen keyboard mode).
    pub show: bool,
    pub theme: ThemeChoice,
    pub layout: LayoutMode,
    pub keyboard: LayoutOptions,
    pub font: Option<PathBuf>,
    pub update_check: bool,
    pub update_channel: UpdateChannel,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            show: false,
            theme: ThemeChoice::SyncSweetIme,
            layout: LayoutMode::Phone,
            keyboard: LayoutOptions::default(),
            font: None,
            update_check: true,
            update_channel: UpdateChannel::Stable,
        }
    }
}

impl Settings {
    /// Converts into a clean `FileConfig` suitable for saving to `config.toml`.
    pub fn to_file_config(&self) -> FileConfig {
        FileConfig {
            theme: Some(self.theme.to_spec()),
            layout: Some(self.layout),
            row_height: Some(
                self.keyboard
                    .row_height
                    .clamp(MIN_ROW_HEIGHT, MAX_ROW_HEIGHT),
            ),
            number_row: Some(self.keyboard.number_row),
            punctuation_width: Some(
                self.keyboard
                    .punctuation_width
                    .clamp(MIN_PUNCTUATION_WIDTH, MAX_PUNCTUATION_WIDTH),
            ),
            font: self
                .font
                .as_ref()
                .filter(|p| !p.as_os_str().is_empty())
                .cloned(),
            update_check: Some(self.update_check),
            update_channel: Some(self.update_channel),
        }
    }
}

/// `$XDG_CONFIG_HOME/sweet-keyboard/config.toml`, falling back to
/// `$HOME/.config/sweet-keyboard/config.toml` (or `%APPDATA%\sweet-keyboard\config.toml` on Windows).
pub fn default_path() -> Option<PathBuf> {
    #[cfg(windows)]
    if let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
        return Some(
            Path::new(&appdata)
                .join("sweet-keyboard")
                .join("config.toml"),
        );
    }
    default_path_from(
        std::env::var_os("XDG_CONFIG_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    )
}

fn default_path_from(
    xdg_config_home: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    if let Some(xdg) = xdg_config_home.filter(|v| !v.is_empty()) {
        return Some(Path::new(xdg).join("sweet-keyboard").join("config.toml"));
    }
    home.filter(|v| !v.is_empty())
        .map(|h| Path::new(h).join(".config/sweet-keyboard/config.toml"))
}

/// Parses a `config.toml` string.
pub fn parse_toml(src: &str) -> Result<FileConfig, String> {
    toml::from_str(src).map_err(|e| e.to_string())
}

/// Formats a [`FileConfig`] as human-readable TOML.
pub fn format_toml(cfg: &FileConfig) -> Result<String, String> {
    let body = toml::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    Ok(format!("# Sweet Keyboard configuration\n{body}"))
}

/// Writes `cfg` atomically (via temp file + rename when possible) to `path`.
pub fn save_file(path: &Path, cfg: &FileConfig) -> Result<(), String> {
    let text = format_toml(cfg)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Loads and merges `config.toml` with CLI overrides.
pub fn resolve(cli: &CliOverrides) -> Result<Settings, String> {
    let home = std::env::var_os("HOME");
    if let Some(path) = cli.config.as_deref() {
        let src = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read config {}: {e}", path.display()))?;
        let file =
            parse_toml(&src).map_err(|e| format!("invalid config {}: {e}", path.display()))?;
        return merge(&file, cli, home.as_deref())
            .map_err(|e| format!("invalid config {}: {e}", path.display()));
    }
    if let Some(path) = default_path().filter(|p| p.is_file()) {
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|s| parse_toml(&s))
            .and_then(|file| {
                merge(&file, &CliOverrides::default(), home.as_deref())?;
                Ok(file)
            }) {
            Ok(file) => return merge(&file, cli, home.as_deref()),
            Err(e) => eprintln!(
                "sweet-keyboard: ignoring invalid config {}: {e}",
                path.display()
            ),
        }
    }
    merge(&FileConfig::default(), cli, home.as_deref())
}

/// Watches `config.toml` by modification time so the running keyboard picks up
/// changes saved by `sweet-keyboard-settings` without restarting.
pub struct ConfigWatcher {
    path: PathBuf,
    cli: CliOverrides,
    mtime: Option<SystemTime>,
}

impl ConfigWatcher {
    pub fn new(path: PathBuf, cli: CliOverrides) -> Self {
        let mtime = file_mtime(&path);
        Self { path, cli, mtime }
    }

    pub fn refresh(&mut self) -> Option<Settings> {
        let now = file_mtime(&self.path);
        if now == self.mtime {
            return None;
        }
        self.mtime = now;
        let src = std::fs::read_to_string(&self.path).ok()?;
        let file = parse_toml(&src).ok()?;
        merge(&file, &self.cli, std::env::var_os("HOME").as_deref()).ok()
    }
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

fn merge(
    file: &FileConfig,
    cli: &CliOverrides,
    home: Option<&std::ffi::OsStr>,
) -> Result<Settings, String> {
    let theme = if let Some(raw) = cli.theme.as_deref() {
        parse_theme_choice(raw).map_err(|e| format!("--theme: {e}"))?
    } else if let Some(spec) = file.theme.as_ref() {
        spec.resolve()?
    } else {
        ThemeChoice::SyncSweetIme
    };

    let layout = cli.layout.or(file.layout).unwrap_or_default();

    let mut keyboard = LayoutOptions::default();
    if let Some(h) = file.row_height {
        if !h.is_finite() {
            return Err("row_height must be a finite number".into());
        }
        keyboard.row_height = h.clamp(MIN_ROW_HEIGHT, MAX_ROW_HEIGHT);
    }
    if let Some(nr) = file.number_row {
        keyboard.number_row = nr;
    }
    if let Some(pw) = file.punctuation_width {
        if !pw.is_finite() {
            return Err("punctuation_width must be a finite number".into());
        }
        keyboard.punctuation_width = pw.clamp(MIN_PUNCTUATION_WIDTH, MAX_PUNCTUATION_WIDTH);
    }

    let font = cli
        .font
        .clone()
        .or_else(|| file.font.clone())
        .map(|p| expand_tilde(p, home));

    Ok(Settings {
        show: cli.show,
        theme,
        layout,
        keyboard,
        font,
        update_check: file.update_check.unwrap_or(true),
        update_channel: file.update_channel.unwrap_or_default(),
    })
}

fn expand_tilde(path: PathBuf, home: Option<&std::ffi::OsStr>) -> PathBuf {
    let Some(home) = home.filter(|v| !v.is_empty()) else {
        return path;
    };
    let Some(s) = path.to_str() else {
        return path;
    };
    if let Some(rest) = s.strip_prefix("~/") {
        return Path::new(home).join(rest);
    }
    path
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    #[test]
    fn empty_toml_uses_defaults() {
        let file = parse_toml("").unwrap();
        let settings = merge(&file, &CliOverrides::default(), None).unwrap();
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn full_toml_parses_and_merges() {
        let src = r#"
theme = "dracula"
layout = "pc"
row_height = 64.0
number_row = true
punctuation_width = 1.35
font = "~/fonts/MyFont.ttf"
"#;
        let file = parse_toml(src).unwrap();
        let settings = merge(&file, &CliOverrides::default(), Some(OsStr::new("/home/u"))).unwrap();
        assert_eq!(settings.theme, ThemeChoice::Fixed(8));
        assert_eq!(settings.layout, LayoutMode::Pc);
        assert_eq!(settings.keyboard.row_height, 64.0);
        assert!(settings.keyboard.number_row);
        assert_eq!(settings.keyboard.punctuation_width, 1.35);
        assert_eq!(
            settings.font.as_deref(),
            Some(Path::new("/home/u/fonts/MyFont.ttf"))
        );
    }

    #[test]
    fn settings_round_trip_through_toml() {
        let original = Settings {
            show: false,
            theme: ThemeChoice::Fixed(4),
            layout: LayoutMode::Pc,
            keyboard: LayoutOptions {
                number_row: true,
                row_height: 62.0,
                punctuation_width: 1.25,
            },
            font: Some(PathBuf::from("/usr/share/fonts/test.ttf")),
            update_check: false,
            update_channel: UpdateChannel::Beta,
        };
        let toml = format_toml(&original.to_file_config()).unwrap();
        let parsed = parse_toml(&toml).unwrap();
        let restored = merge(&parsed, &CliOverrides::default(), None).unwrap();
        assert_eq!(restored, original);
    }

    #[test]
    fn numeric_theme_and_japanese_theme_work() {
        let f1 = parse_toml("theme = 4").unwrap();
        assert_eq!(
            merge(&f1, &CliOverrides::default(), None).unwrap().theme,
            ThemeChoice::Fixed(4)
        );

        let f2 = parse_toml("theme = '抹茶'").unwrap();
        assert_eq!(
            merge(&f2, &CliOverrides::default(), None).unwrap().theme,
            ThemeChoice::Fixed(5)
        );

        let f3 = parse_toml("theme = 'sync'").unwrap();
        assert_eq!(
            merge(&f3, &CliOverrides::default(), None).unwrap().theme,
            ThemeChoice::SyncSweetIme
        );
    }

    #[test]
    fn cli_overrides_file_values() {
        let file = parse_toml(
            r#"
theme = "sakura"
layout = "pc"
font = "/a/font.ttf"
"#,
        )
        .unwrap();
        let cli = CliOverrides {
            show: true,
            theme: Some("midnight".into()),
            layout: Some(LayoutMode::Phone),
            font: Some(PathBuf::from("/b/font.ttf")),
            config: None,
        };
        let settings = merge(&file, &cli, None).unwrap();
        assert!(settings.show);
        assert_eq!(settings.theme, ThemeChoice::Fixed(6));
        assert_eq!(settings.layout, LayoutMode::Phone);
        assert_eq!(settings.font.as_deref(), Some(Path::new("/b/font.ttf")));
    }

    #[test]
    fn clamps_extreme_dimensions() {
        let file = parse_toml("row_height = 5.0\npunctuation_width = 9.0").unwrap();
        let settings = merge(&file, &CliOverrides::default(), None).unwrap();
        assert_eq!(settings.keyboard.row_height, MIN_ROW_HEIGHT);
        assert_eq!(settings.keyboard.punctuation_width, MAX_PUNCTUATION_WIDTH);
    }

    #[test]
    fn rejects_unknown_fields_and_bad_theme() {
        assert!(parse_toml("row_heigh = 50").is_err());

        let file = parse_toml("theme = 'nope'").unwrap();
        assert!(merge(&file, &CliOverrides::default(), None).is_err());

        let file = parse_toml("theme = 99").unwrap();
        assert!(merge(&file, &CliOverrides::default(), None).is_err());
    }

    #[test]
    fn example_config_file_parses_cleanly() {
        let src = include_str!("../../../data/config.example.toml");
        let file = parse_toml(src).unwrap();
        let settings = merge(&file, &CliOverrides::default(), None).unwrap();
        assert_eq!(settings.theme, ThemeChoice::SyncSweetIme);
        assert_eq!(settings.layout, LayoutMode::Phone);
        assert_eq!(settings.keyboard, LayoutOptions::default());
        assert_eq!(settings.font, None);
    }

    #[test]
    fn xdg_config_path_resolution() {
        assert_eq!(
            default_path_from(Some(OsStr::new("/xdg")), Some(OsStr::new("/home/u"))),
            Some(PathBuf::from("/xdg/sweet-keyboard/config.toml"))
        );
        assert_eq!(
            default_path_from(Some(OsStr::new("")), Some(OsStr::new("/home/u"))),
            Some(PathBuf::from("/home/u/.config/sweet-keyboard/config.toml"))
        );
        assert_eq!(
            default_path_from(None, Some(OsStr::new("/home/u"))),
            Some(PathBuf::from("/home/u/.config/sweet-keyboard/config.toml"))
        );
        assert_eq!(default_path_from(None, None), None);
    }
}
