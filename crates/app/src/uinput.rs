//! Sends shortcut keys through a Linux kernel virtual keyboard (`/dev/uinput`).
//!
//! Works on any Wayland compositor (including KDE Plasma / KWin, which does
//! not implement `zwp_virtual_keyboard_v1`) with no permission dialog and no
//! system tray indicator, as long as the user has write access to `/dev/uinput`
//! (see `data/99-sweet-keyboard-uinput.rules`).

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

use sweet_keyboard_layout::keysym;

const EV_SYN: u16 = 0x00;
const EV_KEY: u16 = 0x01;
const SYN_REPORT: u16 = 0x00;

const BUS_VIRTUAL: u16 = 0x06;

const KEY_LEFTCTRL: u16 = 29;
const KEY_LEFTSHIFT: u16 = 42;
const KEY_LEFTALT: u16 = 56;
const KEY_LEFTMETA: u16 = 125;

// Linux uinput ioctl request codes (identical across architectures).
const UI_DEV_CREATE: libc::c_ulong = 0x5501;
const UI_DEV_DESTROY: libc::c_ulong = 0x5502;
const UI_DEV_SETUP: libc::c_ulong = 0x405c_5503;
const UI_SET_EVBIT: libc::c_ulong = 0x4004_5564;
const UI_SET_KEYBIT: libc::c_ulong = 0x4004_5565;

#[repr(C)]
struct InputId {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
}

#[repr(C)]
struct UinputSetup {
    id: InputId,
    name: [u8; 80],
    ff_effects_max: u32,
}

#[repr(C)]
struct InputEvent {
    time: libc::timeval,
    type_: u16,
    code: u16,
    value: i32,
}

pub struct UinputKeyboard {
    file: File,
}

impl UinputKeyboard {
    /// Opens `/dev/uinput` and registers a virtual keyboard device.
    /// Returns an `io::Error` (commonly `PermissionDenied` or `NotFound`) when
    /// `/dev/uinput` is not accessible.
    pub fn open() -> io::Result<Self> {
        let file = OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open("/dev/uinput")?;
        let fd = file.as_raw_fd();

        ioctl_int(fd, UI_SET_EVBIT, EV_KEY as libc::c_int)?;
        // Register standard keyboard keys (ESC..=KEY_MICMUTE) so libinput
        // recognizes the device as a keyboard.
        for code in 1..=248 {
            ioctl_int(fd, UI_SET_KEYBIT, code)?;
        }

        let mut setup = UinputSetup {
            id: InputId {
                bustype: BUS_VIRTUAL,
                vendor: 0x1234,
                product: 0x5678,
                version: 1,
            },
            name: [0; 80],
            ff_effects_max: 0,
        };
        let label = b"Sweet Keyboard Virtual Keyboard";
        setup.name[..label.len()].copy_from_slice(label);

        let ret = unsafe { libc::ioctl(fd, UI_DEV_SETUP as _, &setup as *const UinputSetup) };
        if ret < 0 {
            return Err(io::Error::last_os_error());
        }
        let ret = unsafe { libc::ioctl(fd, UI_DEV_CREATE as _) };
        if ret < 0 {
            return Err(io::Error::last_os_error());
        }

        Ok(Self { file })
    }

    /// Presses and releases `sym` with the modifiers in `state`.
    pub fn send(&mut self, sym: u32, state: u32) -> bool {
        let Some((code, shift)) = keysym::evdev(sym) else {
            return false;
        };
        let mut mods = Vec::with_capacity(4);
        if state & keysym::CONTROL_MASK != 0 {
            mods.push(KEY_LEFTCTRL);
        }
        if state & keysym::MOD1_MASK != 0 {
            mods.push(KEY_LEFTALT);
        }
        if state & keysym::MOD4_MASK != 0 {
            mods.push(KEY_LEFTMETA);
        }
        if shift || state & keysym::SHIFT_MASK != 0 {
            mods.push(KEY_LEFTSHIFT);
        }

        for &m in &mods {
            if self.emit_key(m, 1).is_err() {
                return false;
            }
        }
        let ok = self.emit_key(code as u16, 1).is_ok() && self.emit_key(code as u16, 0).is_ok();
        for &m in mods.iter().rev() {
            let _ = self.emit_key(m, 0);
        }
        ok
    }

    fn emit_key(&mut self, code: u16, value: i32) -> io::Result<()> {
        self.write_event(EV_KEY, code, value)?;
        self.write_event(EV_SYN, SYN_REPORT, 0)
    }

    fn write_event(&mut self, type_: u16, code: u16, value: i32) -> io::Result<()> {
        let ev = InputEvent {
            time: libc::timeval {
                tv_sec: 0,
                tv_usec: 0,
            },
            type_,
            code,
            value,
        };
        let bytes = unsafe {
            std::slice::from_raw_parts(
                (&ev as *const InputEvent).cast::<u8>(),
                std::mem::size_of::<InputEvent>(),
            )
        };
        self.file.write_all(bytes)
    }
}

impl Drop for UinputKeyboard {
    fn drop(&mut self) {
        unsafe {
            libc::ioctl(self.file.as_raw_fd(), UI_DEV_DESTROY as _);
        }
    }
}

fn ioctl_int(fd: libc::c_int, req: libc::c_ulong, val: libc::c_int) -> io::Result<()> {
    let ret = unsafe { libc::ioctl(fd, req as _, val) };
    if ret < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
