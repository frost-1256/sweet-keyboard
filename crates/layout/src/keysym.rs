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
    fn other_characters_use_unicode_keysyms() {
        assert_eq!(from_char('€'), 0x0100_20ac);
        assert_eq!(from_char('√'), 0x0100_221a);
        assert_eq!(from_char('あ'), 0x0100_3042);
    }
}
