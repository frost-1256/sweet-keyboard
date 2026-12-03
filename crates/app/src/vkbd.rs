//! Sends shortcut keys (Ctrl+C, Alt+Tab, Shift+arrows) to the focused app
//! through a Wayland virtual keyboard (`zwp_virtual_keyboard_v1`).
//!
//! Fcitx5 forwards keys the engine does not take without their modifiers,
//! so Ctrl+A sent with `ProcessKeyEvent` reaches Wayland text-input apps as
//! a plain "a". Keys with modifiers go here instead, with a US keymap that
//! the compositor compiles from its own XKB data.

use std::fs::File;
use std::io::Write;
use std::os::fd::AsFd;

use smithay_client_toolkit::reexports::client::protocol::wl_seat::WlSeat;
use smithay_client_toolkit::reexports::client::{Dispatch, QueueHandle};
use sweet_keyboard_layout::keysym;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;

/// Compiled by the compositor; modifier masks follow the X ones (Shift 1,
/// Control 4, Mod1 8, Mod4 64).
const KEYMAP: &str = "xkb_keymap {
    xkb_keycodes { include \"evdev+aliases(qwerty)\" };
    xkb_types { include \"complete\" };
    xkb_compat { include \"complete\" };
    xkb_symbols { include \"pc+us+inet(evdev)\" };
};
";

/// `WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1`.
const FORMAT_XKB_V1: u32 = 1;

pub struct VirtualKeyboard {
    keyboard: ZwpVirtualKeyboardV1,
    start: std::time::Instant,
}

/// Should this key go to the app directly rather than through Fcitx5?
/// Keys with Ctrl, Alt or Super, and Shift with keys that type no text
/// (Shift+Tab, Shift+arrows): Fcitx5 would drop the modifiers.
pub fn is_shortcut(keysym: u32, state: u32) -> bool {
    let shortcut = keysym::CONTROL_MASK | keysym::MOD1_MASK | keysym::MOD4_MASK;
    state & shortcut != 0
        || (state & keysym::SHIFT_MASK != 0 && (0xff00..0x0100_0000).contains(&keysym))
}

impl VirtualKeyboard {
    pub fn new<D>(
        manager: &ZwpVirtualKeyboardManagerV1,
        seat: &WlSeat,
        qh: &QueueHandle<D>,
    ) -> std::io::Result<Self>
    where
        D: Dispatch<ZwpVirtualKeyboardV1, ()> + 'static,
    {
        let keyboard = manager.create_virtual_keyboard(seat, qh, ());
        let file = keymap_file()?;
        keyboard.keymap(FORMAT_XKB_V1, file.as_fd(), (KEYMAP.len() + 1) as u32);
        Ok(Self {
            keyboard,
            start: std::time::Instant::now(),
        })
    }

    /// Presses and releases `keysym` with the modifiers in `state`. False
    /// if the US layout has no key for it.
    pub fn send(&self, keysym: u32, state: u32) -> bool {
        let Some((code, shift)) = keysym::evdev(keysym) else {
            return false;
        };
        let mut mods = state
            & (keysym::SHIFT_MASK | keysym::CONTROL_MASK | keysym::MOD1_MASK | keysym::MOD4_MASK);
        if shift {
            mods |= keysym::SHIFT_MASK;
        }
        let time = self.start.elapsed().as_millis() as u32;
        self.keyboard.modifiers(mods, 0, 0, 0);
        self.keyboard.key(time, code, 1);
        self.keyboard.key(time, code, 0);
        self.keyboard.modifiers(0, 0, 0, 0);
        true
    }
}

impl Drop for VirtualKeyboard {
    fn drop(&mut self) {
        self.keyboard.destroy();
    }
}

/// The keymap in an unlinked file, NUL-terminated as the protocol wants.
fn keymap_file() -> std::io::Result<File> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into());
    let path =
        std::path::Path::new(&dir).join(format!("sweet-keyboard-keymap-{}", std::process::id()));
    let mut file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)?;
    std::fs::remove_file(&path)?;
    file.write_all(KEYMAP.as_bytes())?;
    file.write_all(&[0])?;
    Ok(file)
}
