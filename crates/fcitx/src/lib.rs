//! Talks to Fcitx5's virtual keyboard UI add-on (`virtualkeyboard`) and to
//! Sweet IME's `io.github.sweetime.Keyboard1` over the session bus.
//!
//! - The keyboard owns `org.fcitx.Fcitx5.VirtualKeyboard` and serves
//!   `org.fcitx.Fcitx5.VirtualKeyboard1` at `/org/fcitx/virtualkeyboard/impanel`;
//!   Fcitx5 calls it to show, hide and update candidates.
//! - Keys go to `org.fcitx.Fcitx5.VirtualKeyboardBackend1.ProcessKeyEvent`.
//!
//! Calls run in order on a thread of their own, so pressing a key never
//! waits for the bus. Notifications come back on a channel; `wake` is
//! called after each one so the UI can repaint.

pub mod commands;
pub mod guess;

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use commands::{Calls, Runner};
pub use commands::{Command, Learned};
use zbus::blocking::{Connection, connection};
use zbus::fdo::RequestNameFlags;
use zbus::{interface, proxy};

/// What Fcitx5 or Sweet IME told the keyboard.
#[derive(Clone, Debug, PartialEq)]
pub enum Notification {
    Show,
    Hide,
    Preedit(String),
    PreeditCaret(i32),
    Candidates {
        items: Vec<String>,
        has_prev: bool,
        has_next: bool,
        page: i32,
        cursor: i32,
    },
    ImActivated(String),
    ImDeactivated(String),
    ImListChanged,
    Learned(Learned),
    /// A call failed; for logs.
    Error(String),
}

#[proxy(
    interface = "org.fcitx.Fcitx5.VirtualKeyboardBackend1",
    default_service = "org.fcitx.Fcitx5.VirtualKeyboardBackend",
    default_path = "/virtualkeyboard",
    gen_async = false
)]
trait Backend {
    fn process_key_event(
        &self,
        keyval: u32,
        keycode: u32,
        state: u32,
        is_release: bool,
        time: u32,
    ) -> zbus::Result<()>;
    fn select_candidate(&self, index: i32) -> zbus::Result<()>;
    fn prev_page(&self) -> zbus::Result<()>;
    fn next_page(&self) -> zbus::Result<()>;
    fn process_visibility_event(&self, visible: bool) -> zbus::Result<()>;
}

#[proxy(
    interface = "org.fcitx.Fcitx.VirtualKeyboard1",
    default_service = "org.fcitx.Fcitx5",
    default_path = "/virtualkeyboard",
    gen_async = false
)]
trait Fcitx {
    fn show_virtual_keyboard(&self) -> zbus::Result<()>;
    fn hide_virtual_keyboard(&self) -> zbus::Result<()>;
    fn toggle_virtual_keyboard(&self) -> zbus::Result<()>;
}

#[proxy(
    interface = "org.fcitx.Fcitx.Controller1",
    default_service = "org.fcitx.Fcitx5",
    default_path = "/controller",
    gen_async = false
)]
trait Controller {
    fn current_input_method(&self) -> zbus::Result<String>;
}

#[proxy(
    interface = "io.github.sweetime.Keyboard1",
    default_service = "org.fcitx.Fcitx5",
    default_path = "/sweetime/keyboard",
    gen_async = false
)]
trait Sweet {
    fn kana_variant(&self) -> zbus::Result<bool>;
    fn half_space(&self) -> zbus::Result<bool>;
    fn undo(&self) -> zbus::Result<bool>;
    /// Three out arguments: composing, converting, canUndo.
    fn get_state(&self) -> zbus::Result<(bool, bool, bool)>;
    fn get_mode(&self) -> zbus::Result<bool>;
    fn set_mode(&self, japanese: bool) -> zbus::Result<bool>;
    #[zbus(signal)]
    fn state_changed(&self, composing: bool, converting: bool, can_undo: bool) -> zbus::Result<()>;
    #[zbus(signal)]
    fn mode_changed(&self, japanese: bool) -> zbus::Result<()>;
}

type Wake = Arc<dyn Fn() + Send + Sync>;

/// The object Fcitx5 calls.
struct Impanel {
    tx: Sender<Notification>,
    commands: Sender<Command>,
    wake: Wake,
}

impl Impanel {
    fn send(&self, n: Notification) {
        let _ = self.tx.send(n);
        (self.wake)();
    }
}

#[interface(name = "org.fcitx.Fcitx5.VirtualKeyboard1")]
impl Impanel {
    fn show_virtual_keyboard(&self) {
        self.send(Notification::Show);
    }

    fn hide_virtual_keyboard(&self) {
        self.send(Notification::Hide);
    }

    fn update_preedit_area(&self, text: String) {
        self.send(Notification::Preedit(text));
    }

    fn update_preedit_caret(&self, caret: i32) {
        self.send(Notification::PreeditCaret(caret));
    }

    fn update_candidate_area(
        &self,
        items: Vec<String>,
        has_prev: bool,
        has_next: bool,
        page: i32,
        cursor: i32,
    ) {
        self.send(Notification::Candidates {
            items,
            has_prev,
            has_next,
            page,
            cursor,
        });
    }

    #[zbus(name = "NotifyIMActivated")]
    fn notify_im_activated(&self, name: String) {
        let _ = self.commands.send(Command::ImActivated(name.clone()));
        self.send(Notification::ImActivated(name));
    }

    #[zbus(name = "NotifyIMDeactivated")]
    fn notify_im_deactivated(&self, name: String) {
        self.send(Notification::ImDeactivated(name));
    }

    #[zbus(name = "NotifyIMListChanged")]
    fn notify_im_list_changed(&self) {
        self.send(Notification::ImListChanged);
    }
}

/// The calls on a live bus.
struct Live {
    backend: BackendProxy<'static>,
    fcitx: FcitxProxy<'static>,
    controller: ControllerProxy<'static>,
    sweet: SweetProxy<'static>,
    start: Instant,
}

fn err(e: zbus::Error) -> String {
    e.to_string()
}

impl Calls for Live {
    fn process_key_event(&mut self, keysym: u32, state: u32, release: bool) -> Result<(), String> {
        let time = self.start.elapsed().as_millis() as u32;
        self.backend
            .process_key_event(keysym, 0, state, release, time)
            .map_err(err)
    }
    fn select_candidate(&mut self, index: i32) -> Result<(), String> {
        self.backend.select_candidate(index).map_err(err)
    }
    fn prev_page(&mut self) -> Result<(), String> {
        self.backend.prev_page().map_err(err)
    }
    fn next_page(&mut self) -> Result<(), String> {
        self.backend.next_page().map_err(err)
    }
    fn hide_virtual_keyboard(&mut self) -> Result<(), String> {
        self.fcitx.hide_virtual_keyboard().map_err(err)
    }
    fn show_virtual_keyboard(&mut self) -> Result<(), String> {
        self.fcitx.show_virtual_keyboard().map_err(err)
    }
    fn sweet_half_space(&mut self) -> Result<bool, String> {
        self.sweet.half_space().map_err(err)
    }
    fn sweet_undo(&mut self) -> Result<bool, String> {
        self.sweet.undo().map_err(err)
    }
    fn sweet_kana_variant(&mut self) -> Result<bool, String> {
        self.sweet.kana_variant().map_err(err)
    }
    fn sweet_get_state(&mut self) -> Result<(bool, bool, bool), String> {
        self.sweet.get_state().map_err(err)
    }
    fn sweet_get_mode(&mut self) -> Result<bool, String> {
        self.sweet.get_mode().map_err(err)
    }
    fn sweet_set_mode(&mut self, japanese: bool) -> Result<bool, String> {
        self.sweet.set_mode(japanese).map_err(err)
    }
    fn current_input_method(&mut self) -> Result<String, String> {
        self.controller.current_input_method().map_err(err)
    }
}

/// Sends commands to Fcitx5 and Sweet IME.
#[derive(Clone)]
pub struct Client {
    commands: Sender<Command>,
}

impl Client {
    /// Queues `cmd`; it runs after the commands before it.
    pub fn send(&self, cmd: Command) {
        let _ = self.commands.send(cmd);
    }
}

/// Returns `true` if a `sweet-keyboard` instance already owns
/// `org.fcitx.Fcitx5.VirtualKeyboard` on the session bus.
pub fn is_running() -> bool {
    let Ok(conn) = Connection::session() else {
        return false;
    };
    let Ok(dbus) = zbus::blocking::fdo::DBusProxy::new(&conn) else {
        return false;
    };
    let Ok(name) = zbus::names::BusName::try_from("org.fcitx.Fcitx5.VirtualKeyboard") else {
        return false;
    };
    dbus.name_has_owner(name).unwrap_or(false)
}

/// Asks a running Fcitx5 to show the on-screen keyboard
/// (`org.fcitx.Fcitx.VirtualKeyboard1.ShowVirtualKeyboard`).
pub fn show() -> zbus::Result<()> {
    let conn = Connection::session()?;
    FcitxProxy::new(&conn)?.show_virtual_keyboard()
}

/// Asks a running Fcitx5 to show or hide the on-screen keyboard
/// (`org.fcitx.Fcitx.VirtualKeyboard1.ToggleVirtualKeyboard`).
pub fn toggle() -> zbus::Result<()> {
    let conn = Connection::session()?;
    FcitxProxy::new(&conn)?.toggle_virtual_keyboard()
}

/// Connects to the session bus, takes the keyboard's bus name and starts
/// the threads. Fcitx5 sees the keyboard as available from then on.
pub fn start(
    wake: impl Fn() + Send + Sync + 'static,
) -> zbus::Result<(Client, Receiver<Notification>)> {
    let wake: Wake = Arc::new(wake);
    let (tx, rx) = mpsc::channel();
    let (cmd_tx, cmd_rx) = mpsc::channel::<Command>();

    let impanel = Impanel {
        tx: tx.clone(),
        commands: cmd_tx.clone(),
        wake: wake.clone(),
    };
    let conn: Connection = connection::Builder::session()?
        .serve_at("/org/fcitx/virtualkeyboard/impanel", impanel)?
        .build()?;
    // Replace an older keyboard, as Fcitx5 watches this name.
    conn.request_name_with_flags(
        "org.fcitx.Fcitx5.VirtualKeyboard",
        RequestNameFlags::ReplaceExisting | RequestNameFlags::AllowReplacement,
    )?;

    let live = Live {
        backend: BackendProxy::new(&conn)?,
        fcitx: FcitxProxy::new(&conn)?,
        controller: ControllerProxy::new(&conn)?,
        sweet: SweetProxy::builder(&conn)
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()?,
        start: Instant::now(),
    };

    // Sweet IME's signals; matching works before its object exists.
    let signals = live.sweet.clone();
    {
        let (tx, wake) = (tx.clone(), wake.clone());
        let signals = signals.clone();
        std::thread::Builder::new()
            .name("sweet-state".into())
            .spawn(move || {
                let Ok(it) = signals.receive_state_changed() else {
                    return;
                };
                for s in it {
                    if let Ok(a) = s.args() {
                        let learned = Learned::SweetState {
                            composing: a.composing,
                            converting: a.converting,
                            can_undo: a.can_undo,
                        };
                        let _ = tx.send(Notification::Learned(learned));
                        wake();
                    }
                }
            })?;
    }
    {
        let (tx, wake) = (tx.clone(), wake.clone());
        std::thread::Builder::new()
            .name("sweet-mode".into())
            .spawn(move || {
                let Ok(it) = signals.receive_mode_changed() else {
                    return;
                };
                for s in it {
                    if let Ok(a) = s.args() {
                        let _ = tx.send(Notification::Learned(Learned::SweetMode(a.japanese)));
                        wake();
                    }
                }
            })?;
    }

    std::thread::Builder::new()
        .name("fcitx-calls".into())
        .spawn(move || {
            // Keep the connection, and with it the bus name, alive.
            let _conn = conn;
            let mut runner = Runner::new(live);
            while let Ok(cmd) = cmd_rx.recv() {
                let (learned, errors) = runner.run(cmd);
                let any = !learned.is_empty() || !errors.is_empty();
                for l in learned {
                    let _ = tx.send(Notification::Learned(l));
                }
                for e in errors {
                    let _ = tx.send(Notification::Error(e));
                }
                if any {
                    wake();
                }
            }
        })?;

    // Learn the state Fcitx5 is in before any notification arrives.
    let _ = cmd_tx.send(Command::Refresh);
    Ok((Client { commands: cmd_tx }, rx))
}
