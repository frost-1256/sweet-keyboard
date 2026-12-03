//! Taps points on the screen with one virtual pointer
//! (`zwlr_virtual_pointer_v1`), kept for the whole run so clients see a
//! steady pointer. For end-to-end checks in a headless compositor.
//!
//! ```text
//! vtap WIDTH HEIGHT STEP...
//!   X,Y          tap at (X, Y)
//!   X,Y,MS       press at (X, Y) and hold MS milliseconds
//!   X,Y>X2,Y2    press at (X, Y), drag to (X2, Y2), release
//!   sleep:MS     wait
//!   run:COMMAND  run a shell command (for screenshots between taps)
//! ```

#[cfg(target_os = "linux")]
fn main() {
    if let Err(e) = imp::run() {
        eprintln!("vtap: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("vtap runs on Linux only");
}

#[cfg(target_os = "linux")]
mod imp {
    use std::error::Error;
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    use wayland_client::globals::{GlobalListContents, registry_queue_init};
    use wayland_client::protocol::wl_pointer::ButtonState;
    use wayland_client::protocol::{wl_registry, wl_seat};
    use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, delegate_noop};
    use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
    use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

    const BTN_LEFT: u32 = 0x110;

    struct State;

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
        fn event(
            _: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }
    delegate_noop!(State: ignore wl_seat::WlSeat);
    delegate_noop!(State: ZwlrVirtualPointerManagerV1);
    delegate_noop!(State: ignore ZwlrVirtualPointerV1);

    struct Pointer {
        p: ZwlrVirtualPointerV1,
        queue: EventQueue<State>,
        start: Instant,
        size: (u32, u32),
    }

    impl Pointer {
        fn time(&self) -> u32 {
            self.start.elapsed().as_millis() as u32
        }

        fn flush(&mut self) -> Result<(), Box<dyn Error>> {
            self.p.frame();
            self.queue.roundtrip(&mut State)?;
            Ok(())
        }

        fn move_to(&mut self, x: f64, y: f64) -> Result<(), Box<dyn Error>> {
            let x = (x.max(0.0) as u32).min(self.size.0 - 1);
            let y = (y.max(0.0) as u32).min(self.size.1 - 1);
            self.p
                .motion_absolute(self.time(), x, y, self.size.0, self.size.1);
            self.flush()
        }

        fn button(&mut self, pressed: bool) -> Result<(), Box<dyn Error>> {
            let state = if pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            };
            self.p.button(self.time(), BTN_LEFT, state);
            self.flush()
        }
    }

    fn point(s: &str) -> Result<(f64, f64), Box<dyn Error>> {
        let (x, y) = s.split_once(',').ok_or_else(|| format!("bad point {s}"))?;
        Ok((x.trim().parse()?, y.trim().parse()?))
    }

    pub fn run() -> Result<(), Box<dyn Error>> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args.len() < 2 {
            return Err("usage: vtap WIDTH HEIGHT STEP...".into());
        }
        let size = (args[0].parse()?, args[1].parse()?);
        let conn = Connection::connect_to_env()?;
        let (globals, queue) = registry_queue_init::<State>(&conn)?;
        let qh = queue.handle();
        let seat: wl_seat::WlSeat = globals.bind(&qh, 1..=7, ())?;
        let manager: ZwlrVirtualPointerManagerV1 = globals.bind(&qh, 1..=2, ())?;
        let p = manager.create_virtual_pointer(Some(&seat), &qh, ());
        let mut pointer = Pointer {
            p,
            queue,
            start: Instant::now(),
            size,
        };
        pointer.flush()?;
        sleep(Duration::from_millis(300));

        for step in &args[2..] {
            if let Some(ms) = step.strip_prefix("sleep:") {
                sleep(Duration::from_millis(ms.parse()?));
            } else if let Some(cmd) = step.strip_prefix("run:") {
                std::process::Command::new("sh")
                    .arg("-c")
                    .arg(cmd)
                    .status()?;
            } else if let Some((from, to)) = step.split_once('>') {
                let (x, y) = point(from)?;
                let (x2, y2) = point(to)?;
                pointer.move_to(x, y)?;
                pointer.button(true)?;
                for i in 1..=10 {
                    let t = i as f64 / 10.0;
                    pointer.move_to(x + (x2 - x) * t, y + (y2 - y) * t)?;
                    sleep(Duration::from_millis(20));
                }
                pointer.button(false)?;
                sleep(Duration::from_millis(300));
            } else {
                let parts: Vec<&str> = step.split(',').collect();
                let (x, y) = point(&format!("{},{}", parts[0], parts.get(1).unwrap_or(&"0")))?;
                let hold = parts.get(2).map(|ms| ms.parse()).transpose()?.unwrap_or(60);
                pointer.move_to(x, y)?;
                sleep(Duration::from_millis(30));
                pointer.button(true)?;
                sleep(Duration::from_millis(hold));
                pointer.button(false)?;
                sleep(Duration::from_millis(300));
            }
        }
        pointer.p.destroy();
        pointer.queue.roundtrip(&mut State)?;
        Ok(())
    }
}
