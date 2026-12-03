//! Fallback shortcut sender using XDG Desktop Portal `RemoteDesktop`
//! (`org.freedesktop.portal.RemoteDesktop`).
//!
//! Used on Wayland compositors such as KDE Plasma (KWin) that do not expose
//! `zwp_virtual_keyboard_manager_v1` to regular clients. The portal asks the
//! user for keyboard permission once and returns a `restore_token` that is
//! saved under `$XDG_STATE_HOME/sweet-keyboard/portal-token` so subsequent
//! launches restore silently without a dialog.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::time::Instant;

use sweet_keyboard_layout::keysym;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const REMOTE_DESKTOP_IFACE: &str = "org.freedesktop.portal.RemoteDesktop";
const REQUEST_IFACE: &str = "org.freedesktop.portal.Request";

const DEVICE_KEYBOARD: u32 = 1;
const PERSIST_UNTIL_REVOKED: u32 = 2;

const KEY_LEFTCTRL: i32 = 29;
const KEY_LEFTSHIFT: i32 = 42;
const KEY_LEFTALT: i32 = 56;
const KEY_LEFTMETA: i32 = 125;

struct KeyMsg {
    code: i32,
    mods: Vec<i32>,
}

/// Asynchronous handle to a `RemoteDesktop` keyboard session on a worker thread.
pub struct PortalKeyboard {
    tx: Sender<KeyMsg>,
    failed: Arc<AtomicBool>,
}

impl PortalKeyboard {
    /// Starts the background worker; the portal session is opened lazily on
    /// the first shortcut sent. `direct_until` is bumped right before each key
    /// is emitted so Fcitx5's `Hide` after the first-time dialog is also ignored.
    pub fn start(start: Instant, direct_until: Arc<AtomicU64>) -> Self {
        let (tx, rx) = mpsc::channel::<KeyMsg>();
        let failed = Arc::new(AtomicBool::new(false));
        let failed_bg = Arc::clone(&failed);
        std::thread::Builder::new()
            .name("sweet-keyboard-portal".into())
            .spawn(move || worker(rx, failed_bg, start, direct_until))
            .expect("spawn portal worker");
        Self { tx, failed }
    }

    /// Queues a shortcut key to be sent through the portal. Returns `false` if
    /// the key has no evdev code or the portal session was rejected/unavailable.
    pub fn send(&self, sym: u32, state: u32) -> bool {
        if self.failed.load(Ordering::Relaxed) {
            return false;
        }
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
        self.tx
            .send(KeyMsg {
                code: code as i32,
                mods,
            })
            .is_ok()
    }
}

fn worker(
    rx: mpsc::Receiver<KeyMsg>,
    failed: Arc<AtomicBool>,
    start: Instant,
    direct_until: Arc<AtomicU64>,
) {
    let Ok(first) = rx.recv() else {
        return;
    };
    let session = match PortalSession::open() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("sweet-keyboard: portal RemoteDesktop unavailable: {e}");
            failed.store(true, Ordering::Relaxed);
            return;
        }
    };
    let bump = || {
        let until = start.elapsed().as_millis() as u64 + 500;
        direct_until.fetch_max(until, Ordering::Relaxed);
    };
    bump();
    if let Err(e) = session.send_key(&first) {
        eprintln!("sweet-keyboard: portal key error: {e}");
    }
    while let Ok(msg) = rx.recv() {
        bump();
        if let Err(e) = session.send_key(&msg) {
            eprintln!("sweet-keyboard: portal key error: {e}");
        }
    }
}

struct PortalSession {
    conn: Connection,
    session_path: OwnedObjectPath,
}

impl PortalSession {
    fn open() -> Result<Self, String> {
        let conn = Connection::session().map_err(|e| format!("session bus: {e}"))?;
        let unique = conn
            .unique_name()
            .ok_or("no unique D-Bus name")?
            .as_str()
            .trim_start_matches(':')
            .replace('.', "_");
        let pid = std::process::id();
        let proxy = Proxy::new(&conn, PORTAL_DEST, PORTAL_PATH, REMOTE_DESKTOP_IFACE)
            .map_err(|e| format!("proxy: {e}"))?;

        // 1. CreateSession
        let req1 = format!("sk_{pid}_1");
        let sess_tok = format!("sk_sess_{pid}");
        let mut opts1: HashMap<&str, Value<'_>> = HashMap::new();
        opts1.insert("handle_token", Value::from(req1.as_str()));
        opts1.insert("session_handle_token", Value::from(sess_tok.as_str()));
        let res1 = portal_call(&conn, &unique, &req1, || {
            proxy.call::<_, _, OwnedObjectPath>("CreateSession", &(opts1,))
        })?;
        let session_str: String = res1
            .get("session_handle")
            .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
            .ok_or("CreateSession response missing session_handle")?;
        let session_path = OwnedObjectPath::try_from(session_str)
            .map_err(|e| format!("invalid session_handle: {e}"))?;

        // 2. SelectDevices (keyboard only, persist_mode = 2)
        let req2 = format!("sk_{pid}_2");
        let saved_token = load_token();
        let mut opts2: HashMap<&str, Value<'_>> = HashMap::new();
        opts2.insert("handle_token", Value::from(req2.as_str()));
        opts2.insert("types", Value::from(DEVICE_KEYBOARD));
        opts2.insert("persist_mode", Value::from(PERSIST_UNTIL_REVOKED));
        if let Some(tok) = saved_token.as_deref() {
            opts2.insert("restore_token", Value::from(tok));
        }
        portal_call(&conn, &unique, &req2, || {
            proxy.call::<_, _, OwnedObjectPath>("SelectDevices", &(&session_path, opts2))
        })?;

        // 3. Start
        let req3 = format!("sk_{pid}_3");
        let mut opts3: HashMap<&str, Value<'_>> = HashMap::new();
        opts3.insert("handle_token", Value::from(req3.as_str()));
        let res3 = portal_call(&conn, &unique, &req3, || {
            proxy.call::<_, _, OwnedObjectPath>("Start", &(&session_path, "", opts3))
        })?;

        if let Some(tok) = res3
            .get("restore_token")
            .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
            .filter(|s| !s.is_empty())
        {
            save_token(&tok);
        }

        let devices: u32 = res3
            .get("devices")
            .and_then(|v| u32::try_from(v.try_clone().ok()?).ok())
            .unwrap_or(0);
        if devices & DEVICE_KEYBOARD == 0 {
            return Err("keyboard device was not granted by the portal".into());
        }

        Ok(Self { conn, session_path })
    }

    fn send_key(&self, msg: &KeyMsg) -> Result<(), String> {
        let proxy = Proxy::new(&self.conn, PORTAL_DEST, PORTAL_PATH, REMOTE_DESKTOP_IFACE)
            .map_err(|e| format!("proxy: {e}"))?;
        let empty: HashMap<&str, Value<'_>> = HashMap::new();
        let notify = |code: i32, state: u32| -> Result<(), String> {
            proxy
                .call::<_, _, ()>(
                    "NotifyKeyboardKeycode",
                    &(&self.session_path, &empty, code, state),
                )
                .map_err(|e| format!("NotifyKeyboardKeycode({code}, {state}): {e}"))
        };

        for &m in &msg.mods {
            notify(m, 1)?;
        }
        notify(msg.code, 1)?;
        notify(msg.code, 0)?;
        for &m in msg.mods.iter().rev() {
            notify(m, 0)?;
        }
        Ok(())
    }
}

/// Subscribes to `org.freedesktop.portal.Request::Response` on the predicted
/// request path before invoking `call`, then waits for the response.
fn portal_call(
    conn: &Connection,
    unique: &str,
    handle_token: &str,
    call: impl FnOnce() -> zbus::Result<OwnedObjectPath>,
) -> Result<HashMap<String, OwnedValue>, String> {
    let req_path = format!("/org/freedesktop/portal/desktop/request/{unique}/{handle_token}");
    let req_obj =
        ObjectPath::try_from(req_path.as_str()).map_err(|e| format!("request path: {e}"))?;
    let req_proxy = Proxy::new(conn, PORTAL_DEST, req_obj, REQUEST_IFACE)
        .map_err(|e| format!("request proxy: {e}"))?;
    let mut signals = req_proxy
        .receive_signal("Response")
        .map_err(|e| format!("subscribe Response: {e}"))?;

    call().map_err(|e| format!("portal call failed: {e}"))?;

    let msg = signals
        .next()
        .ok_or("portal request closed without Response")?;
    let (code, results): (u32, HashMap<String, OwnedValue>) = msg
        .body()
        .deserialize()
        .map_err(|e| format!("decode Response: {e}"))?;
    if code != 0 {
        return Err(format!("portal request rejected (code {code})"));
    }
    Ok(results)
}

fn token_path() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
        return Some(Path::new(&xdg).join("sweet-keyboard/portal-token"));
    }
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|h| Path::new(&h).join(".local/state/sweet-keyboard/portal-token"))
}

fn load_token() -> Option<String> {
    let path = token_path()?;
    let s = std::fs::read_to_string(path).ok()?;
    let trimmed = s.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn save_token(token: &str) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    let Some(path) = token_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let res = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)
        .and_then(|mut f| writeln!(f, "{token}"));
    if let Err(e) = res {
        eprintln!(
            "sweet-keyboard: cannot save portal token {}: {e}",
            path.display()
        );
    }
}
