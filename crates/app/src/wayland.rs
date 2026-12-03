//! The keyboard on Wayland: a `wlr-layer-shell` surface at the bottom of
//! the screen that never takes keyboard focus, drawn on the CPU into
//! `wl_shm` buffers. It redraws only when something changed.

use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use crate::portal::PortalKeyboard;
use crate::uinput::UinputKeyboard;
use crate::vkbd::{self, VirtualKeyboard};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::calloop::EventLoop;
use smithay_client_toolkit::reexports::calloop::ping::make_ping;
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::reexports::client::delegate_noop;
use smithay_client_toolkit::reexports::client::globals::registry_queue_init;
use smithay_client_toolkit::reexports::client::protocol::{
    wl_output, wl_pointer, wl_seat, wl_shm, wl_surface, wl_touch,
};
use smithay_client_toolkit::reexports::client::{Connection, Dispatch, QueueHandle};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::touch::TouchHandler;
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{
    delegate_compositor, delegate_layer, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, delegate_shm, delegate_touch, registry_handlers,
};
use sweet_keyboard_config::sweet_sync::{self, SweetThemeWatcher};
use sweet_keyboard_config::{CliOverrides, ConfigWatcher, LayoutMode, Settings, ThemeChoice};
use sweet_keyboard_fcitx::guess::Guess;
use sweet_keyboard_fcitx::{Client, Command, Learned, Notification};
use sweet_keyboard_layout::{Keyboard, Output};
use sweet_keyboard_view::soft::{SoftRenderer, Target, render_osk};
use sweet_keyboard_view::{Candidates, Event, Osk, Theme, fonts};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{
    self, WpFractionalScaleV1,
};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;

/// The mouse is one pointer; touches use their ids plus this.
const TOUCH_BASE: u64 = 1;

/// Logs to stderr when `SWEET_KEYBOARD_DEBUG` is set.
macro_rules! debug {
    ($($arg:tt)*) => {
        if std::env::var_os("SWEET_KEYBOARD_DEBUG").is_some() {
            eprintln!("sweet-keyboard: {}", format_args!($($arg)*));
        }
    };
}

struct App {
    registry: RegistryState,
    seats: SeatState,
    outputs: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    shm: Shm,
    fractional_scale_manager: Option<WpFractionalScaleManagerV1>,
    viewporter: Option<WpViewporter>,
    /// For shortcuts (keys with Ctrl, Alt, Super), which Fcitx5 would strip.
    vk_manager: Option<ZwpVirtualKeyboardManagerV1>,
    vk: Option<VirtualKeyboard>,
    /// Kernel virtual keyboard (`/dev/uinput`) used when `vk_manager` is not
    /// exposed (e.g. KDE Plasma) and `/dev/uinput` is writable: zero dialogs.
    uinput: Option<UinputKeyboard>,
    /// Fallback shortcut sender via XDG Desktop Portal when neither
    /// `zwp_virtual_keyboard_manager_v1` nor `/dev/uinput` is available.
    portal: Option<PortalKeyboard>,
    /// Until this time (ms) a Hide from Fcitx5 follows our own shortcut
    /// key, which it took for a physical key press: stay shown.
    direct_until: Arc<AtomicU64>,
    qh: QueueHandle<App>,
    pool: Option<SlotPool>,
    layer: Option<LayerSurface>,
    fractional_scale: Option<WpFractionalScaleV1>,
    viewport: Option<WpViewport>,
    configured: bool,
    /// Surface size in logical pixels (dp).
    width: u32,
    height: u32,
    /// Integer `wl_surface` scale fallback.
    scale: i32,
    /// Preferred fractional scale in 1/120th units (e.g. 180 = 1.5x).
    scale_120: Option<u32>,
    pointer: Option<wl_pointer::WlPointer>,
    pointer_down: bool,
    touch: Option<wl_touch::WlTouch>,

    osk: Osk,
    ctx: egui::Context,
    renderer: SoftRenderer,
    pixels: Vec<u32>,
    client: Client,
    notifications: Receiver<Notification>,
    start: Instant,
    dirty: bool,

    /// Sweet IME's keyboard interface answers.
    sweet: bool,
    guess: Guess,
    /// Watches `~/.config/sweet-ime/config.txt` when `theme = "sync"`.
    sweet_theme: Option<SweetThemeWatcher>,
    /// Watches `~/.config/sweet-keyboard/config.toml` for live updates from
    /// `sweet-keyboard-settings`.
    config_watcher: Option<ConfigWatcher>,
    system_dark: bool,
}

pub fn run(options: Settings, cli: CliOverrides) -> Result<(), Box<dyn Error>> {
    let conn = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init(&conn)?;
    let qh = queue.handle();
    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    WaylandSource::new(conn.clone(), queue)
        .insert(event_loop.handle())
        .map_err(|e| e.error)?;

    let (ping, ping_source) = make_ping()?;
    event_loop
        .handle()
        .insert_source(ping_source, |_, _, _| {})
        .map_err(|e| e.error)?;
    let (client, notifications) = sweet_keyboard_fcitx::start(move || ping.ping())?;

    let ctx = egui::Context::default();
    match fonts::find(options.font.as_deref()) {
        Some(path) if fonts::install(&ctx, &path) => {
            eprintln!("sweet-keyboard: font {}", path.display())
        }
        _ => eprintln!(
            "sweet-keyboard: no Japanese font found (install Noto Sans CJK or set font in config.toml)"
        ),
    }
    let mut keyboard = Keyboard::new(options.keyboard);
    if options.layout == LayoutMode::Pc {
        keyboard.set_pc(true);
    }
    let system_dark = sweet_sync::system_prefers_dark();
    let (theme, sweet_theme) = match options.theme {
        ThemeChoice::SyncSweetIme => {
            let mut watcher = sweet_sync::config_dir().map(SweetThemeWatcher::new);
            let synced = watcher.as_mut().and_then(|w| w.refresh(system_dark));
            if synced.is_some() {
                debug!("synced theme from Sweet IME config");
            }
            (
                synced.unwrap_or_else(|| Theme::by_index(0, system_dark)),
                watcher,
            )
        }
        ThemeChoice::Fixed(idx) => (Theme::by_index(idx, system_dark), None),
    };
    let osk = Osk::new(keyboard, theme);

    let vk_manager = globals.bind(&qh, 1..=1, ()).ok();
    let uinput = if vk_manager.is_none() {
        match UinputKeyboard::open() {
            Ok(kb) => {
                debug!("using /dev/uinput for shortcuts");
                Some(kb)
            }
            Err(e) => {
                debug!("/dev/uinput unavailable ({e}); will fall back to RemoteDesktop portal");
                None
            }
        }
    } else {
        None
    };

    let config_watcher = cli
        .config
        .clone()
        .or_else(sweet_keyboard_config::default_path)
        .map(|p| ConfigWatcher::new(p, cli));

    let mut app = App {
        registry: RegistryState::new(&globals),
        seats: SeatState::new(&globals, &qh),
        outputs: OutputState::new(&globals, &qh),
        compositor: CompositorState::bind(&globals, &qh)?,
        layer_shell: LayerShell::bind(&globals, &qh).map_err(|e| {
            format!("the compositor has no wlr-layer-shell ({e}); sweet-keyboard needs a Wayland compositor with it (KDE Plasma, sway, Hyprland, ...)")
        })?,
        shm: Shm::bind(&globals, &qh)?,
        fractional_scale_manager: globals.bind(&qh, 1..=1, ()).ok(),
        viewporter: globals.bind(&qh, 1..=1, ()).ok(),
        vk_manager,
        vk: None,
        uinput,
        portal: None,
        direct_until: Arc::new(AtomicU64::new(0)),
        qh: qh.clone(),
        pool: None,
        layer: None,
        fractional_scale: None,
        viewport: None,
        configured: false,
        width: 0,
        height: 0,
        scale: 1,
        scale_120: None,
        pointer: None,
        pointer_down: false,
        touch: None,
        osk,
        ctx,
        renderer: SoftRenderer::default(),
        pixels: Vec::new(),
        client,
        notifications,
        start: Instant::now(),
        dirty: true,
        sweet: false,
        guess: Guess::default(),
        sweet_theme,
        config_watcher,
        system_dark,
    };
    if options.show {
        app.show();
        app.client.send(Command::Show);
    }

    loop {
        let timeout = app
            .osk
            .next_deadline()
            .map(|d| Duration::from_millis(d.saturating_sub(app.now())));
        event_loop.dispatch(timeout, &mut app)?;
        app.drain_notifications();
        let now = app.now();
        let events = app.osk.tick(now);
        app.handle(events);
        if app.dirty {
            app.draw();
        }
    }
}

impl App {
    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    fn sync_config(&mut self) {
        if let Some(updated) = self
            .config_watcher
            .as_mut()
            .and_then(ConfigWatcher::refresh)
        {
            debug!("reloaded config.toml");
            self.osk.keyboard.set_options(updated.keyboard);
            self.osk.keyboard.set_pc(updated.layout == LayoutMode::Pc);
            match updated.theme {
                ThemeChoice::SyncSweetIme => {
                    let mut watcher = sweet_sync::config_dir().map(SweetThemeWatcher::new);
                    let synced = watcher.as_mut().and_then(|w| w.refresh(self.system_dark));
                    self.osk.theme = synced.unwrap_or_else(|| Theme::by_index(0, self.system_dark));
                    self.sweet_theme = watcher;
                }
                ThemeChoice::Fixed(idx) => {
                    self.osk.theme = Theme::by_index(idx, self.system_dark);
                    self.sweet_theme = None;
                }
            }
            if let Some(path) = fonts::find(updated.font.as_deref()) {
                let _ = fonts::install(&self.ctx, &path);
            }
            self.renderer.invalidate();
            self.dirty = true;
            return;
        }
        self.sync_theme();
    }

    fn sync_theme(&mut self) {
        let Some(watcher) = self.sweet_theme.as_mut() else {
            return;
        };
        if let Some(theme) = watcher.refresh(self.system_dark)
            && theme != self.osk.theme
        {
            debug!("reloaded theme from Sweet IME config");
            self.osk.theme = theme;
            self.renderer.invalidate();
            self.dirty = true;
        }
    }

    fn show(&mut self) {
        self.sync_config();
        if self.layer.is_some() {
            return;
        }
        let surface = self.compositor.create_surface(&self.qh);
        self.scale_120 = None;
        if let (Some(fs_mgr), Some(vp_mgr)) = (
            self.fractional_scale_manager.as_ref(),
            self.viewporter.as_ref(),
        ) {
            self.fractional_scale = Some(fs_mgr.get_fractional_scale(&surface, &self.qh, ()));
            self.viewport = Some(vp_mgr.get_viewport(&surface, &self.qh, ()));
        }
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            surface,
            Layer::Top,
            Some("sweet-keyboard"),
            None,
        );
        layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        let height = self.osk.preferred_height().ceil() as u32;
        layer.set_size(0, height);
        layer.set_exclusive_zone(height as i32);
        layer.commit();
        self.layer = Some(layer);
        self.configured = false;
    }

    fn hide(&mut self) {
        if let Some(fs) = self.fractional_scale.take() {
            fs.destroy();
        }
        if let Some(vp) = self.viewport.take() {
            vp.destroy();
        }
        self.scale_120 = None;
        self.layer = None;
        self.configured = false;
        self.renderer.invalidate();
        self.osk.keyboard.pointer_cancel();
    }

    fn drain_notifications(&mut self) {
        while let Ok(n) = self.notifications.try_recv() {
            debug!("notification {n:?}");
            match n {
                Notification::Show => self.show(),
                Notification::Hide if self.now() < self.direct_until.load(Ordering::Relaxed) => {
                    debug!("keeping the keyboard after a shortcut");
                    self.client.send(Command::Show);
                }
                Notification::Hide => self.hide(),
                Notification::Candidates {
                    items,
                    cursor,
                    has_prev,
                    has_next,
                    ..
                } => {
                    self.guess.candidates(!items.is_empty());
                    let cursor = usize::try_from(cursor).ok().filter(|&c| c < items.len());
                    self.osk.set_candidates(Candidates {
                        items,
                        cursor,
                        has_prev,
                        has_next,
                    });
                    self.apply_guess();
                }
                Notification::Preedit(text) => {
                    self.guess.preedit(!text.is_empty());
                    self.apply_guess();
                }
                Notification::ImActivated(name)
                | Notification::Learned(Learned::InputMethod(name)) => {
                    self.guess.reset();
                    self.apply_guess();
                    // The keyboard layouts are English; Sweet IME reports its own mode.
                    if name.starts_with("keyboard-") {
                        self.osk.keyboard.set_english(true);
                    } else if name != sweet_keyboard_fcitx::commands::SWEET_IM {
                        self.osk.keyboard.set_english(false);
                    } else {
                        self.sync_theme();
                    }
                }
                Notification::Learned(Learned::SweetAvailable(on)) => {
                    self.sweet = on;
                    if !on {
                        self.osk.keyboard.set_undo_available(false);
                    }
                }
                Notification::Learned(Learned::SweetState {
                    composing,
                    converting,
                    can_undo,
                }) => {
                    self.osk.keyboard.set_state(composing, converting);
                    self.osk.keyboard.set_undo_available(can_undo);
                }
                Notification::Learned(Learned::SweetMode(japanese)) => {
                    self.osk.keyboard.set_english(!japanese)
                }
                Notification::Error(e) => eprintln!("sweet-keyboard: {e}"),
                Notification::PreeditCaret(_)
                | Notification::ImDeactivated(_)
                | Notification::ImListChanged => {}
            }
            self.dirty = true;
        }
    }

    /// Engines other than Sweet IME do not report whether they are
    /// composing: show the guess.
    fn apply_guess(&mut self) {
        if !self.sweet {
            let (composing, converting) = self.guess.state();
            self.osk.keyboard.set_state(composing, converting);
        }
    }

    /// Sends a shortcut through:
    /// 1. `zwp_virtual_keyboard_v1` (wlroots compositors such as sway/Hyprland),
    /// 2. `/dev/uinput` (dialog-free on KDE Plasma when permitted by udev),
    /// 3. XDG Desktop Portal `RemoteDesktop` (zero-config fallback).
    fn send_direct(&mut self, keysym: u32, state: u32) -> bool {
        if self.vk.is_none()
            && let (Some(manager), Some(seat)) =
                (self.vk_manager.as_ref(), self.seats.seats().next())
        {
            match VirtualKeyboard::new(manager, &seat, &self.qh) {
                Ok(vk) => self.vk = Some(vk),
                Err(e) => eprintln!("sweet-keyboard: cannot set up the virtual keyboard: {e}"),
            }
        }
        let sent = if let Some(vk) = self.vk.as_ref() {
            vk.send(keysym, state)
        } else if let Some(uinput) = self.uinput.as_mut() {
            uinput.send(keysym, state)
        } else {
            let start = self.start;
            let direct_until = Arc::clone(&self.direct_until);
            let portal = self
                .portal
                .get_or_insert_with(|| PortalKeyboard::start(start, direct_until));
            portal.send(keysym, state)
        };
        if sent {
            self.direct_until
                .fetch_max(self.now() + 500, Ordering::Relaxed);
        }
        debug!("direct key {keysym:#x} state {state:#x}: {sent}");
        sent
    }

    fn handle(&mut self, events: Vec<Event>) {
        for e in events {
            debug!("event {e:?}");
            self.dirty = true;
            let cmd = match e {
                Event::Output(Output::Key { keysym, state }) => {
                    // Shortcuts (Ctrl+C, Alt+Tab, Shift+arrows) go to the
                    // app directly; they do not type into the reading.
                    if vkbd::is_shortcut(keysym, state) {
                        if self.send_direct(keysym, state) {
                            continue;
                        }
                    } else {
                        self.guess.key(keysym);
                    }
                    Command::Key { keysym, state }
                }
                Event::Output(Output::HalfSpace) => Command::HalfSpace,
                Event::Output(Output::ToggleMode) => {
                    self.guess.reset();
                    Command::ToggleMode
                }
                Event::SelectCandidate(i) => {
                    self.guess.selected();
                    Command::SelectCandidate(i as i32)
                }
                Event::Undo => Command::Undo,
                Event::PrevPage => Command::PrevPage,
                Event::NextPage => Command::NextPage,
                // The surface follows the new height on the next draw.
                Event::LayoutSwitched(_) => continue,
                Event::Hide => {
                    self.hide();
                    Command::Hide
                }
            };
            self.apply_guess();
            self.client.send(cmd);
        }
    }

    fn pointer_event(&mut self, id: u64, kind: PointerKind, x: f64, y: f64) {
        let p = egui::pos2(x as f32, y as f32);
        let now = self.now();
        debug!("pointer {id} {kind:?} at {x:.0},{y:.0}");
        let events = match kind {
            PointerKind::Down => self.osk.pointer_down(id, p, now),
            PointerKind::Move => self.osk.pointer_move(id, p),
            PointerKind::Up => self.osk.pointer_up(id, now),
        };
        self.dirty = true;
        self.handle(events);
    }

    /// Draws if the surface is configured, resizing it when the page changed height.
    fn draw(&mut self) {
        let Some(layer) = self.layer.as_ref() else {
            self.dirty = false;
            return;
        };
        if !self.configured || self.width == 0 {
            return;
        }
        let wanted = self.osk.preferred_height().ceil() as u32;
        if wanted != self.height {
            layer.set_size(0, wanted);
            layer.set_exclusive_zone(wanted as i32);
            layer.commit();
            return; // Draw on the configure that follows.
        }
        self.dirty = false;
        let (w, h, ppp, use_viewport) = match (self.viewport.as_ref(), self.scale_120) {
            (Some(_), Some(s120)) if s120 > 0 => {
                let w = ((self.width as u64 * s120 as u64 + 60) / 120).max(1) as usize;
                let h = ((self.height as u64 * s120 as u64 + 60) / 120).max(1) as usize;
                (w, h, s120 as f32 / 120.0, true)
            }
            _ => {
                let scale = self.scale.max(1);
                (
                    (self.width as i32 * scale) as usize,
                    (self.height as i32 * scale) as usize,
                    scale as f32,
                    false,
                )
            }
        };
        self.pixels.resize(w * h, 0);
        let mut target = Target {
            pixels: &mut self.pixels,
            width: w,
            height: h,
        };
        let Some(damage) = render_osk(
            &self.ctx,
            &mut self.renderer,
            &mut self.osk,
            &mut target,
            ppp,
        ) else {
            return;
        };

        let pool = match self.pool.as_mut() {
            Some(p) => p,
            None => match SlotPool::new(w * h * 4, &self.shm) {
                Ok(p) => self.pool.insert(p),
                Err(e) => {
                    eprintln!("sweet-keyboard: cannot create a buffer pool: {e}");
                    return;
                }
            },
        };
        let (buffer, canvas) = match pool.create_buffer(
            w as i32,
            h as i32,
            (w * 4) as i32,
            wl_shm::Format::Argb8888,
        ) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("sweet-keyboard: cannot create a buffer: {e}");
                return;
            }
        };
        for (dst, px) in canvas.as_chunks_mut::<4>().0.iter_mut().zip(&self.pixels) {
            dst.copy_from_slice(&px.to_le_bytes());
        }
        let surface = layer.wl_surface();
        if use_viewport {
            surface.set_buffer_scale(1);
            if let Some(vp) = self.viewport.as_ref() {
                vp.set_destination(self.width as i32, self.height as i32);
            }
        } else {
            surface.set_buffer_scale(self.scale.max(1));
        }
        surface.damage_buffer(damage.x, damage.y, damage.width, damage.height);
        if let Err(e) = buffer.attach_to(surface) {
            eprintln!("sweet-keyboard: cannot attach the buffer: {e}");
            return;
        }
        layer.commit();
    }
}

#[derive(Debug)]
enum PointerKind {
    Down,
    Move,
    Up,
}

impl CompositorHandler for App {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        scale: i32,
    ) {
        if scale != self.scale {
            self.scale = scale;
            self.dirty = true;
        }
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.hide();
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        let (w, h) = configure.new_size;
        if w > 0 {
            self.width = w;
        }
        self.height = if h > 0 {
            h
        } else {
            self.osk.preferred_height().ceil() as u32
        };
        self.configured = true;
        self.dirty = true;
        self.draw();
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        cap: Capability,
    ) {
        if cap == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seats.get_pointer(qh, &seat).ok();
        }
        if cap == Capability::Touch && self.touch.is_none() {
            self.touch = self.seats.get_touch(qh, &seat).ok();
        }
    }
    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        cap: Capability,
    ) {
        if cap == Capability::Pointer
            && let Some(p) = self.pointer.take()
        {
            p.release();
        }
        if cap == Capability::Touch
            && let Some(t) = self.touch.take()
        {
            t.release();
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for App {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for e in events {
            let (x, y) = e.position;
            match e.kind {
                PointerEventKind::Press { button: 0x110, .. } => {
                    self.pointer_down = true;
                    self.pointer_event(0, PointerKind::Down, x, y);
                }
                PointerEventKind::Release { button: 0x110, .. } => {
                    self.pointer_down = false;
                    self.pointer_event(0, PointerKind::Up, x, y);
                }
                PointerEventKind::Motion { .. } if self.pointer_down => {
                    self.pointer_event(0, PointerKind::Move, x, y)
                }
                PointerEventKind::Leave { .. } if self.pointer_down => {
                    self.pointer_down = false;
                    self.osk.pointer_cancel(0);
                    self.dirty = true;
                }
                _ => {}
            }
        }
    }
}

impl TouchHandler for App {
    fn down(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        _: u32,
        _: u32,
        _: wl_surface::WlSurface,
        id: i32,
        position: (f64, f64),
    ) {
        self.pointer_event(
            TOUCH_BASE + id as u64,
            PointerKind::Down,
            position.0,
            position.1,
        );
    }
    fn up(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        _: u32,
        _: u32,
        id: i32,
    ) {
        self.pointer_event(TOUCH_BASE + id as u64, PointerKind::Up, 0.0, 0.0);
    }
    fn motion(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        _: u32,
        id: i32,
        position: (f64, f64),
    ) {
        self.pointer_event(
            TOUCH_BASE + id as u64,
            PointerKind::Move,
            position.0,
            position.1,
        );
    }
    fn shape(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        _: i32,
        _: f64,
        _: f64,
    ) {
    }
    fn orientation(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        _: i32,
        _: f64,
    ) {
    }
    fn cancel(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch) {
        self.osk.keyboard.pointer_cancel();
        self.dirty = true;
    }
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

impl Dispatch<WpFractionalScaleV1, ()> for App {
    fn event(
        state: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event
            && state.scale_120 != Some(scale)
        {
            debug!("fractional scale {scale}/120");
            state.scale_120 = Some(scale);
            state.dirty = true;
        }
    }
}

delegate_compositor!(App);
delegate_output!(App);
delegate_shm!(App);
delegate_seat!(App);
delegate_pointer!(App);
delegate_touch!(App);
delegate_layer!(App);
delegate_registry!(App);
delegate_noop!(App: WpFractionalScaleManagerV1);
delegate_noop!(App: WpViewporter);
delegate_noop!(App: WpViewport);
delegate_noop!(App: ZwpVirtualKeyboardManagerV1);
delegate_noop!(App: ZwpVirtualKeyboardV1);
