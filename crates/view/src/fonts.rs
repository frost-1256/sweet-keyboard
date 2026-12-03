//! A Japanese font for egui, whose built-in fonts have no kana or kanji.

use std::path::{Path, PathBuf};

use egui::{FontData, FontDefinitions, FontFamily};

/// Well-known places of a Japanese font, tried in order.
const CANDIDATES: &[&str] = &[
    // Linux distributions.
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/OTF/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc",
    "/run/current-system/sw/share/X11/fonts/NotoSansCJK-Regular.ttc",
    // Windows, for the preview.
    "C:\\Windows\\Fonts\\YuGothM.ttc",
    "C:\\Windows\\Fonts\\meiryo.ttc",
    "C:\\Windows\\Fonts\\msgothic.ttc",
];

/// File names to look for under the font directories when no candidate exists.
const NAMES: &[&str] = &[
    "NotoSansCJK-Regular.ttc",
    "NotoSansCJKjp-Regular.otf",
    "NotoSansJP-Regular.otf",
];

/// Finds a Japanese font: `explicit` if given, else a well-known path, else a search.
pub fn find(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return p.is_file().then(|| p.to_owned());
    }
    if let Some(p) = CANDIDATES.iter().map(Path::new).find(|p| p.is_file()) {
        return Some(p.to_owned());
    }
    let mut dirs = vec![
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(Path::new(&home).join(".local/share/fonts"));
    }
    dirs.iter().find_map(|d| search(d, 4))
}

fn search(dir: &Path, depth: u32) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut subdirs = Vec::new();
    for e in entries.flatten() {
        let path = e.path();
        if path.is_dir() {
            subdirs.push(path);
        } else if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| NAMES.contains(&n))
        {
            return Some(path);
        }
    }
    if depth == 0 {
        return None;
    }
    subdirs.iter().find_map(|d| search(d, depth - 1))
}

/// Installs the font at `path` ahead of egui's own, so kana, kanji and
/// Latin letters share one design. For variable fonts such as Fedora's
/// `NotoSansCJK-VF.ttc` (whose default `wght` is Thin 100), pins the weight
/// to Regular (400) so text renders cleanly. Returns false if it cannot be read.
pub fn install(ctx: &egui::Context, path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let mut fonts = FontDefinitions::default();
    let regular = prepare_face(FontData::from_owned(bytes.clone()), path, 400.0);
    let bold = prepare_face(FontData::from_owned(bytes), path, 700.0);
    fonts.font_data.insert("ja".into(), regular.into());
    fonts.font_data.insert("ja_bold".into(), bold.into());
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, "ja".into());
    }
    let mut bold_chain = vec!["ja_bold".into()];
    bold_chain.extend(
        fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default(),
    );
    fonts
        .families
        .insert(FontFamily::Name("bold".into()), bold_chain);
    ctx.set_fonts(fonts);
    true
}

/// Applies Sweet IME's variable-font weight pin (`wght`) and vertical glyph
/// nudge so Noto Sans CJK / Yu Gothic / Meiryo center cleanly in egui.
fn prepare_face(mut data: FontData, path: &Path, weight: f32) -> FontData {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    data.tweak.y_offset_factor = if name.contains("yugoth") {
        -0.05
    } else if name.contains("meiryo") {
        0.25
    } else if name.contains("noto") {
        -0.12
    } else {
        0.0
    };
    if let Some(axis) = data
        .variation_axes()
        .into_iter()
        .find(|axis| axis.tag == "wght")
    {
        let wght = weight.clamp(axis.range.min, axis.range.max);
        if (wght - axis.default).abs() > 0.5 {
            data.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", wght)]);
        }
    }
    data
}
