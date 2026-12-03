//! Keyboard colors and key shapes, from Sweet IME's Android `Theme.java`.

use egui::Color32;

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub background: Color32,
    pub key: Color32,
    pub special_key: Color32,
    pub pressed: Color32,
    /// Drawn 1 dp below each key; `None` for flat keys.
    pub shadow: Option<Color32>,
    pub text: Color32,
    pub sub_text: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    /// The selected candidate's background.
    pub focus: Color32,
    pub preview: Color32,
    /// Key corner radius in dp.
    pub radius: f32,
    /// Corner radius of a pressed key in dp.
    pub pressed_radius: f32,
}

/// Theme names for the settings, in [`Theme::by_index`] order.
pub const NAMES: [&str; 9] = [
    "Sweet(システムに合わせる)",
    "Sweet ライト",
    "Sweet ダーク",
    "Material 3",
    "さくら",
    "抹茶",
    "ミッドナイト",
    "ラベンダー",
    "Dracula",
];

/// ASCII slugs for config files and CLI arguments, in [`Theme::by_index`] order.
pub const SLUGS: [&str; 9] = [
    "auto",
    "sweet-light",
    "sweet-dark",
    "material",
    "sakura",
    "matcha",
    "midnight",
    "lavender",
    "dracula",
];

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

const fn with_alpha(c: u32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const((c >> 16) as u8, (c >> 8) as u8, c as u8, a)
}

impl Theme {
    /// Resolves a theme by index (`"0"`..`"8"`), ASCII slug (e.g. `"sweet-dark"`,
    /// `"dracula"`), or display name from [`NAMES`].
    pub fn index_from_str(s: &str) -> Option<usize> {
        let trimmed = s.trim();
        if let Ok(n) = trimmed.parse::<usize>() {
            return (n < NAMES.len()).then_some(n);
        }
        if let Some(i) = NAMES
            .iter()
            .position(|&name| name.eq_ignore_ascii_case(trimmed))
        {
            return Some(i);
        }
        let norm: String = trimmed
            .chars()
            .filter(|c| !matches!(c, ' ' | '-' | '_'))
            .map(|c| c.to_ascii_lowercase())
            .collect();
        match norm.as_str() {
            "auto" | "sweet" | "system" => Some(0),
            "light" | "sweetlight" => Some(1),
            "dark" | "sweetdark" => Some(2),
            "material" | "material3" => Some(3),
            "sakura" => Some(4),
            "matcha" => Some(5),
            "midnight" => Some(6),
            "lavender" => Some(7),
            "dracula" => Some(8),
            _ => None,
        }
    }

    /// The theme at `index` in [`NAMES`]; `system_dark` picks Sweet's variant.
    pub fn by_index(index: usize, system_dark: bool) -> Self {
        match index {
            1 => Self::sweet(false),
            2 => Self::sweet(true),
            3 => Self::material(system_dark),
            4 => Self::palette(
                false, 0xfff4f7, 0xffffff, 0xf5c6d6, 0xf3a5c0, 0x4a2332, 0xa06a7d, 0xe85a8a,
            ),
            5 => Self::palette(
                false, 0xeef3e6, 0xfbfdf7, 0xd3dfc3, 0xb4c99c, 0x26331c, 0x6b7a5c, 0x4f8032,
            ),
            6 => Self::palette(
                true, 0x141827, 0x262c43, 0x343b55, 0x4a5372, 0xe6eaf5, 0x939cb8, 0x7aa2ff,
            ),
            7 => Self::palette(
                false, 0xf3effa, 0xfdfbff, 0xdcd0f0, 0xc6b4e8, 0x2f2540, 0x7a6e90, 0x8a63d2,
            ),
            8 => Self::palette(
                true, 0x21222c, 0x343746, 0x44475a, 0x6272a4, 0xf8f8f2, 0x8b96c4, 0xff79c6,
            ),
            _ => Self::sweet(system_dark),
        }
    }

    pub fn sweet(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                background: rgb(0x1e1b22),
                key: rgb(0x3a3540),
                special_key: rgb(0x5c404e),
                pressed: rgb(0x5a4a60),
                shadow: Some(rgb(0x100e12)),
                text: rgb(0xf2eef4),
                sub_text: rgb(0xb0a8b8),
                accent: rgb(0xf086a8),
                on_accent: rgb(0x2a101a),
                focus: with_alpha(0xf086a8, 0x66),
                preview: rgb(0x4a4252),
                radius: 8.0,
                pressed_radius: 8.0,
            }
        } else {
            Self {
                dark,
                background: rgb(0xf6eef1),
                key: Color32::WHITE,
                special_key: rgb(0xf2c6d5),
                pressed: rgb(0xf8c8d8),
                shadow: Some(rgb(0xd2c2c9)),
                text: rgb(0x2a2226),
                sub_text: rgb(0x807078),
                accent: rgb(0xe05a86),
                on_accent: Color32::WHITE,
                focus: with_alpha(0xe05a86, 0x55),
                preview: Color32::WHITE,
                radius: 8.0,
                pressed_radius: 8.0,
            }
        }
    }

    /// A fixed color theme; colors are 0xRRGGBB.
    #[allow(clippy::too_many_arguments)]
    pub fn palette(
        dark: bool,
        background: u32,
        key: u32,
        special_key: u32,
        pressed: u32,
        text: u32,
        sub_text: u32,
        accent: u32,
    ) -> Self {
        Self {
            dark,
            background: rgb(background),
            key: rgb(key),
            special_key: rgb(special_key),
            pressed: rgb(pressed),
            shadow: Some(if dark {
                Color32::from_black_alpha(0x80)
            } else {
                Color32::from_black_alpha(0x26)
            }),
            text: rgb(text),
            sub_text: rgb(sub_text),
            accent: rgb(accent),
            on_accent: if dark {
                rgb(background)
            } else {
                Color32::WHITE
            },
            focus: with_alpha(accent, 0x55),
            preview: rgb(key),
            radius: 8.0,
            pressed_radius: 8.0,
        }
    }

    /// Material 3 with the baseline colors (seed #6750A4); keys are flat.
    pub fn material(dark: bool) -> Self {
        let mut t = if dark {
            Self::palette(
                true, 0x141218, 0x36343b, 0x4a4458, 0x625b71, 0xe6e0e9, 0xcac4d0, 0xd0bcff,
            )
        } else {
            Self::palette(
                false, 0xf4eff4, 0xffffff, 0xe8def8, 0xccc2dc, 0x1c1b1f, 0x605d66, 0x6750a4,
            )
        };
        t.on_accent = if dark { rgb(0x381e72) } else { Color32::WHITE };
        t.preview = t.key;
        t.shadow = None;
        t.radius = 10.0;
        t.pressed_radius = 10.0;
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_indices_slugs_and_names() {
        for (i, slug) in SLUGS.iter().enumerate() {
            assert_eq!(Theme::index_from_str(slug), Some(i));
            assert_eq!(Theme::index_from_str(&i.to_string()), Some(i));
            assert_eq!(Theme::index_from_str(NAMES[i]), Some(i));
        }
        assert_eq!(Theme::index_from_str("Sweet_Dark"), Some(2));
        assert_eq!(Theme::index_from_str("Material 3"), Some(3));
        assert_eq!(Theme::index_from_str("DRACULA"), Some(8));
        assert_eq!(Theme::index_from_str("9"), None);
        assert_eq!(Theme::index_from_str("unknown"), None);
    }
}
