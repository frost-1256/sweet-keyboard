//! X keysyms and modifier masks sent to Fcitx5.

pub const SPACE: u32 = 0x0020;
pub const BACKSPACE: u32 = 0xff08;
pub const TAB: u32 = 0xff09;
pub const RETURN: u32 = 0xff0d;
pub const ESCAPE: u32 = 0xff1b;
pub const HOME: u32 = 0xff50;
pub const LEFT: u32 = 0xff51;
pub const UP: u32 = 0xff52;
pub const RIGHT: u32 = 0xff53;
pub const DOWN: u32 = 0xff54;
pub const PAGE_UP: u32 = 0xff55;
pub const PAGE_DOWN: u32 = 0xff56;
pub const END: u32 = 0xff57;
pub const INSERT: u32 = 0xff63;
pub const DELETE: u32 = 0xffff;
/// F1; F2 to F12 follow it.
pub const F1: u32 = 0xffbe;
/// Toggles the input method on Japanese keyboards (Sweet IME and Mozc).
pub const ZENKAKU_HANKAKU: u32 = 0xff2a;

/// `ShiftMask` in the X / Fcitx5 key state.
pub const SHIFT_MASK: u32 = 1 << 0;
/// `ControlMask`.
pub const CONTROL_MASK: u32 = 1 << 2;
/// `Mod1Mask` (Alt).
pub const MOD1_MASK: u32 = 1 << 3;
/// `Mod4Mask` (Super).
pub const MOD4_MASK: u32 = 1 << 6;

/// The Linux evdev key code (`KEY_*`) that types `keysym` on the US layout,
/// and whether Shift is needed for it. For sending keys through a Wayland
/// virtual keyboard with a US keymap.
pub fn evdev(keysym: u32) -> Option<(u32, bool)> {
    // Letters by position in the alphabet.
    const LETTERS: [u32; 26] = [
        30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17,
        45, 21, 44,
    ];
    // Printable keys other than letters: (plain, shifted, code).
    const KEYS: [(char, char, u32); 21] = [
        ('1', '!', 2),
        ('2', '@', 3),
        ('3', '#', 4),
        ('4', '$', 5),
        ('5', '%', 6),
        ('6', '^', 7),
        ('7', '&', 8),
        ('8', '*', 9),
        ('9', '(', 10),
        ('0', ')', 11),
        ('-', '_', 12),
        ('=', '+', 13),
        ('[', '{', 26),
        (']', '}', 27),
        (';', ':', 39),
        ('\'', '"', 40),
        ('`', '~', 41),
        ('\\', '|', 43),
        (',', '<', 51),
        ('.', '>', 52),
        ('/', '?', 53),
    ];
    let code = match keysym {
        0x61..=0x7a => return Some((LETTERS[(keysym - 0x61) as usize], false)),
        0x41..=0x5a => return Some((LETTERS[(keysym - 0x41) as usize], true)),
        SPACE => 57,
        ESCAPE => 1,
        BACKSPACE => 14,
        TAB => 15,
        RETURN => 28,
        HOME => 102,
        UP => 103,
        PAGE_UP => 104,
        LEFT => 105,
        RIGHT => 106,
        END => 107,
        DOWN => 108,
        PAGE_DOWN => 109,
        INSERT => 110,
        DELETE => 111,
        k if (F1..F1 + 10).contains(&k) => 59 + (k - F1),
        k if k == F1 + 10 => 87,
        k if k == F1 + 11 => 88,
        k => {
            let c = char::from_u32(k)?;
            return KEYS.iter().find_map(|&(plain, shifted, code)| {
                if c == plain {
                    Some((code, false))
                } else if c == shifted {
                    Some((code, true))
                } else {
                    None
                }
            });
        }
    };
    Some((code, false))
}

/// The keysym that types `c`: Latin-1 characters are their own keysym,
/// everything else uses the Unicode keysym range.
pub fn from_char(c: char) -> u32 {
    let cp = c as u32;
    if (0x20..=0x7e).contains(&cp) || (0xa0..=0xff).contains(&cp) {
        cp
    } else {
        0x0100_0000 | cp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin1_characters_are_their_own_keysym() {
        assert_eq!(from_char('a'), 0x61);
        assert_eq!(from_char('A'), 0x41);
        assert_eq!(from_char('@'), 0x40);
        assert_eq!(from_char('£'), 0xa3);
    }

    #[test]
    fn evdev_codes_follow_the_us_layout() {
        assert_eq!(evdev('a' as u32), Some((30, false)));
        assert_eq!(evdev('A' as u32), Some((30, true)));
        assert_eq!(evdev('z' as u32), Some((44, false)));
        assert_eq!(evdev('1' as u32), Some((2, false)));
        assert_eq!(evdev('!' as u32), Some((2, true)));
        assert_eq!(evdev('~' as u32), Some((41, true)));
        assert_eq!(evdev(TAB), Some((15, false)));
        assert_eq!(evdev(LEFT), Some((105, false)));
        assert_eq!(evdev(F1), Some((59, false)));
        assert_eq!(evdev(F1 + 11), Some((88, false)));
        assert_eq!(evdev(0x0100_3042), None);
    }

    #[test]
    fn other_characters_use_unicode_keysyms() {
        assert_eq!(from_char('€'), 0x0100_20ac);
        assert_eq!(from_char('√'), 0x0100_221a);
        assert_eq!(from_char('あ'), 0x0100_3042);
    }
}
