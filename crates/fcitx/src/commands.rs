//! Turns the keyboard's requests into D-Bus calls, with fallbacks for
//! engines other than Sweet IME. Kept apart from zbus so it is tested
//! without a bus.

use sweet_keyboard_layout::keysym;

/// What the keyboard asks Fcitx5 or Sweet IME to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Press and release a key.
    Key {
        keysym: u32,
        state: u32,
    },
    /// Index into the last `UpdateCandidateArea` list.
    SelectCandidate(i32),
    PrevPage,
    NextPage,
    HalfSpace,
    Undo,
    KanaVariant,
    /// Switch between Japanese and English.
    ToggleMode,
    /// Hide the keyboard and tell Fcitx5 it is hidden.
    Hide,
    /// Ask Fcitx5 to switch to on-screen keyboard mode and show the keyboard.
    Show,
    /// The input method that is now active, from `NotifyIMActivated`.
    ImActivated(String),
    /// Ask Fcitx5 which input method is active (at start, before any
    /// `NotifyIMActivated`).
    Refresh,
}

/// The D-Bus calls the commands need.
pub trait Calls {
    /// `VirtualKeyboardBackend1.ProcessKeyEvent`.
    fn process_key_event(&mut self, keysym: u32, state: u32, release: bool) -> Result<(), String>;
    fn select_candidate(&mut self, index: i32) -> Result<(), String>;
    fn prev_page(&mut self) -> Result<(), String>;
    fn next_page(&mut self) -> Result<(), String>;
    /// `org.fcitx.Fcitx.VirtualKeyboard1.HideVirtualKeyboard`.
    fn hide_virtual_keyboard(&mut self) -> Result<(), String>;
    /// `org.fcitx.Fcitx.VirtualKeyboard1.ShowVirtualKeyboard`.
    fn show_virtual_keyboard(&mut self) -> Result<(), String>;
    /// Sweet IME's `io.github.sweetime.Keyboard1` methods.
    fn sweet_half_space(&mut self) -> Result<bool, String>;
    fn sweet_undo(&mut self) -> Result<bool, String>;
    fn sweet_kana_variant(&mut self) -> Result<bool, String>;
    fn sweet_get_state(&mut self) -> Result<(bool, bool, bool), String>;
    fn sweet_get_mode(&mut self) -> Result<bool, String>;
    fn sweet_set_mode(&mut self, japanese: bool) -> Result<bool, String>;
    /// `org.fcitx.Fcitx.Controller1.CurrentInputMethod`.
    fn current_input_method(&mut self) -> Result<String, String>;
}

/// What the commands learned that the keyboard should show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Learned {
    /// Sweet IME's keyboard interface is there (true) or not.
    SweetAvailable(bool),
    SweetState {
        composing: bool,
        converting: bool,
        can_undo: bool,
    },
    /// Sweet IME is in Japanese mode (true) or English.
    SweetMode(bool),
    /// The active input method, asked by [`Command::Refresh`].
    InputMethod(String),
}

/// Runs commands in order against `calls`.
pub struct Runner<C> {
    calls: C,
    im: String,
    sweet: bool,
    /// Sweet IME answers `GetMode` / `SetMode` (added after the first version).
    sweet_mode: bool,
}

pub const SWEET_IM: &str = "sweetime";

impl<C: Calls> Runner<C> {
    pub fn new(calls: C) -> Self {
        Self {
            calls,
            im: String::new(),
            sweet: false,
            sweet_mode: false,
        }
    }

    pub fn calls(&self) -> &C {
        &self.calls
    }

    /// Runs `cmd`; errors are reported and the next command still runs.
    pub fn run(&mut self, cmd: Command) -> (Vec<Learned>, Vec<String>) {
        let mut learned = Vec::new();
        let mut errors = Vec::new();
        let mut check = |r: Result<(), String>| {
            if let Err(e) = r {
                errors.push(e);
            }
        };
        match cmd {
            Command::Key { keysym, state } => check(self.key(keysym, state)),
            Command::SelectCandidate(i) => check(self.calls.select_candidate(i)),
            Command::PrevPage => check(self.calls.prev_page()),
            Command::NextPage => check(self.calls.next_page()),
            Command::Hide => check(self.calls.hide_virtual_keyboard()),
            Command::Show => check(self.calls.show_virtual_keyboard()),
            Command::HalfSpace => {
                if !(self.sweet && self.calls.sweet_half_space().unwrap_or(false)) {
                    check(self.key(keysym::SPACE, keysym::SHIFT_MASK));
                }
            }
            Command::Undo => {
                if self.sweet {
                    check(self.calls.sweet_undo().map(|_| ()));
                }
            }
            Command::KanaVariant => {
                if self.sweet {
                    check(self.calls.sweet_kana_variant().map(|_| ()));
                }
            }
            Command::ToggleMode => {
                let mut done = false;
                if self.sweet
                    && self.sweet_mode
                    && let Ok(japanese) = self.calls.sweet_get_mode()
                    && self.calls.sweet_set_mode(!japanese).unwrap_or(false)
                {
                    learned.push(Learned::SweetMode(!japanese));
                    done = true;
                }
                if !done {
                    check(self.key(keysym::ZENKAKU_HANKAKU, 0));
                }
            }
            Command::ImActivated(name) => self.activated(name, &mut learned),
            Command::Refresh => match self.calls.current_input_method() {
                Ok(name) if !name.is_empty() => {
                    learned.push(Learned::InputMethod(name.clone()));
                    self.activated(name, &mut learned);
                }
                Ok(_) => {}
                Err(e) => errors.push(e),
            },
        }
        (learned, errors)
    }

    /// `name` became the active input method: look Sweet IME up if it is.
    fn activated(&mut self, name: String, learned: &mut Vec<Learned>) {
        self.im = name;
        let was = self.sweet;
        self.sweet = false;
        self.sweet_mode = false;
        if self.im == SWEET_IM {
            // The add-on loads on demand, so look only now.
            if let Ok((composing, converting, can_undo)) = self.calls.sweet_get_state() {
                self.sweet = true;
                learned.push(Learned::SweetState {
                    composing,
                    converting,
                    can_undo,
                });
                if let Ok(japanese) = self.calls.sweet_get_mode() {
                    self.sweet_mode = true;
                    learned.push(Learned::SweetMode(japanese));
                }
            }
        }
        if self.sweet != was || self.sweet {
            let at = learned
                .iter()
                .position(|l| !matches!(l, Learned::InputMethod(_)))
                .unwrap_or(learned.len());
            learned.insert(at, Learned::SweetAvailable(self.sweet));
        }
    }

    fn key(&mut self, keysym: u32, state: u32) -> Result<(), String> {
        self.calls.process_key_event(keysym, state, false)?;
        self.calls.process_key_event(keysym, state, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records the calls; Sweet IME answers per the flags.
    #[derive(Default)]
    struct Fake {
        log: Vec<String>,
        sweet: bool,
        sweet_mode: bool,
        japanese: bool,
    }

    impl Fake {
        fn sweet_call(&mut self, name: &str) -> Result<bool, String> {
            self.log.push(name.into());
            if self.sweet {
                Ok(true)
            } else {
                Err("org.freedesktop.DBus.Error.UnknownObject".into())
            }
        }
    }

    impl Calls for Fake {
        fn process_key_event(
            &mut self,
            keysym: u32,
            state: u32,
            release: bool,
        ) -> Result<(), String> {
            self.log.push(format!(
                "key {keysym:#x} {state} {}",
                if release { "up" } else { "down" }
            ));
            Ok(())
        }
        fn select_candidate(&mut self, index: i32) -> Result<(), String> {
            self.log.push(format!("select {index}"));
            Ok(())
        }
        fn prev_page(&mut self) -> Result<(), String> {
            self.log.push("prev".into());
            Ok(())
        }
        fn next_page(&mut self) -> Result<(), String> {
            self.log.push("next".into());
            Ok(())
        }
        fn hide_virtual_keyboard(&mut self) -> Result<(), String> {
            self.log.push("hide".into());
            Ok(())
        }
        fn show_virtual_keyboard(&mut self) -> Result<(), String> {
            self.log.push("show".into());
            Ok(())
        }
        fn sweet_half_space(&mut self) -> Result<bool, String> {
            self.sweet_call("HalfSpace")
        }
        fn sweet_undo(&mut self) -> Result<bool, String> {
            self.sweet_call("Undo")
        }
        fn sweet_kana_variant(&mut self) -> Result<bool, String> {
            self.sweet_call("KanaVariant")
        }
        fn sweet_get_state(&mut self) -> Result<(bool, bool, bool), String> {
            self.sweet_call("GetState").map(|_| (true, false, true))
        }
        fn sweet_get_mode(&mut self) -> Result<bool, String> {
            self.log.push("GetMode".into());
            if self.sweet && self.sweet_mode {
                Ok(self.japanese)
            } else {
                Err("UnknownMethod".into())
            }
        }
        fn sweet_set_mode(&mut self, japanese: bool) -> Result<bool, String> {
            self.log.push(format!("SetMode {japanese}"));
            self.japanese = japanese;
            Ok(true)
        }
        fn current_input_method(&mut self) -> Result<String, String> {
            self.log.push("CurrentInputMethod".into());
            Ok(if self.sweet {
                "sweetime"
            } else {
                "keyboard-us"
            }
            .into())
        }
    }

    fn runner(sweet: bool, sweet_mode: bool) -> Runner<Fake> {
        Runner::new(Fake {
            sweet,
            sweet_mode,
            japanese: true,
            ..Fake::default()
        })
    }

    fn log(r: &Runner<Fake>) -> Vec<&str> {
        r.calls().log.iter().map(String::as_str).collect()
    }

    #[test]
    fn a_key_is_pressed_and_released() {
        let mut r = runner(false, false);
        r.run(Command::Key {
            keysym: 'A' as u32,
            state: 1,
        });
        assert_eq!(log(&r), ["key 0x41 1 down", "key 0x41 1 up"]);
    }

    #[test]
    fn sweet_ime_is_looked_up_when_it_becomes_active() {
        let mut r = runner(true, false);
        let (learned, _) = r.run(Command::ImActivated("sweetime".into()));
        assert_eq!(
            learned,
            [
                Learned::SweetAvailable(true),
                Learned::SweetState {
                    composing: true,
                    converting: false,
                    can_undo: true
                }
            ]
        );
        let (learned, _) = r.run(Command::ImActivated("mozc".into()));
        assert_eq!(learned, [Learned::SweetAvailable(false)]);
    }

    #[test]
    fn half_space_uses_sweet_ime_when_there() {
        let mut r = runner(true, false);
        r.run(Command::ImActivated("sweetime".into()));
        r.calls.log.clear();
        r.run(Command::HalfSpace);
        assert_eq!(log(&r), ["HalfSpace"]);
    }

    #[test]
    fn half_space_falls_back_to_shift_space() {
        let mut r = runner(false, false);
        r.run(Command::ImActivated("mozc".into()));
        r.run(Command::HalfSpace);
        assert_eq!(log(&r), ["key 0x20 1 down", "key 0x20 1 up"]);
    }

    #[test]
    fn undo_does_nothing_without_sweet_ime() {
        let mut r = runner(false, false);
        r.run(Command::Undo);
        r.run(Command::KanaVariant);
        assert!(log(&r).is_empty());
    }

    #[test]
    fn mode_uses_set_mode_when_sweet_ime_has_it() {
        let mut r = runner(true, true);
        let (learned, _) = r.run(Command::ImActivated("sweetime".into()));
        assert!(learned.contains(&Learned::SweetMode(true)));
        r.calls.log.clear();
        let (learned, _) = r.run(Command::ToggleMode);
        assert_eq!(learned, [Learned::SweetMode(false)]);
        assert_eq!(log(&r), ["GetMode", "SetMode false"]);
    }

    #[test]
    fn mode_falls_back_to_zenkaku_hankaku() {
        let mut r = runner(true, false);
        r.run(Command::ImActivated("sweetime".into()));
        r.calls.log.clear();
        r.run(Command::ToggleMode);
        assert_eq!(log(&r), ["key 0xff2a 0 down", "key 0xff2a 0 up"]);
    }

    #[test]
    fn refresh_reports_the_active_input_method() {
        let mut r = runner(false, false);
        let (learned, _) = r.run(Command::Refresh);
        assert_eq!(learned, [Learned::InputMethod("keyboard-us".into())]);

        let mut r = runner(true, true);
        let (learned, _) = r.run(Command::Refresh);
        assert_eq!(
            learned,
            [
                Learned::InputMethod("sweetime".into()),
                Learned::SweetAvailable(true),
                Learned::SweetState {
                    composing: true,
                    converting: false,
                    can_undo: true
                },
                Learned::SweetMode(true),
            ]
        );
    }
}
