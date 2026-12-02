//! Shows the keyboard in a normal window and prints what it would send.
//!
//! ```text
//! sweet-keyboard-preview [--theme N] [--english] [--composing] [--converting]
//!                        [--candidates] [--page letters|symbols|more|numpad]
//!                        [--press KEY] [--width DP] [--screenshot OUT.png]
//! ```

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use eframe::egui;
use sweet_keyboard_layout::{Code, Keyboard, Options, Output, keysym};
use sweet_keyboard_view::{Candidates, Event, Osk, Theme, fonts, theme};

const STATUS_HEIGHT: f32 = 28.0;

#[derive(Default)]
struct Args {
    theme: usize,
    english: bool,
    composing: bool,
    converting: bool,
    candidates: bool,
    page: Option<String>,
    press: Option<String>,
    width: Option<f32>,
    screenshot: Option<PathBuf>,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--theme" => {
                a.theme = value("--theme")?
                    .parse()
                    .map_err(|e| format!("--theme: {e}"))?
            }
            "--english" => a.english = true,
            "--composing" => a.composing = true,
            "--converting" => {
                a.composing = true;
                a.converting = true;
            }
            "--candidates" => a.candidates = true,
            "--page" => a.page = Some(value("--page")?),
            "--press" => a.press = Some(value("--press")?),
            "--width" => {
                a.width = Some(
                    value("--width")?
                        .parse()
                        .map_err(|e| format!("--width: {e}"))?,
                )
            }
            "--screenshot" => a.screenshot = Some(value("--screenshot")?.into()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(a)
}

struct App {
    osk: Osk,
    start: Instant,
    log: String,
    theme_index: usize,
    screenshot: Option<PathBuf>,
    screenshot_requested: bool,
    screenshot_done: Arc<std::sync::atomic::AtomicBool>,
    frames: u32,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, args: Args) -> Self {
        match fonts::find(None) {
            Some(path) if fonts::install(&cc.egui_ctx, &path) => {
                eprintln!("font: {}", path.display())
            }
            _ => eprintln!("no Japanese font found; kana will not show"),
        }
        let mut kb = Keyboard::new(Options::default());
        kb.set_english(args.english);
        kb.set_state(args.composing, args.converting);
        kb.set_undo_available(true);
        let mut osk = Osk::new(kb, Theme::by_index(args.theme, false));
        if args.candidates {
            osk.set_candidates(sample_candidates());
        }
        let mut app = Self {
            osk,
            start: Instant::now(),
            log: String::new(),
            theme_index: args.theme,
            screenshot: args.screenshot,
            screenshot_requested: false,
            screenshot_done: Arc::default(),
            frames: 0,
        };
        if let Some(page) = args.page.as_deref() {
            app.go_to_page(page);
        }
        if let Some(label) = args.press.as_deref() {
            app.press(label, args.width.unwrap_or(412.0));
        }
        app
    }

    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    /// Taps the page keys that lead to `page`.
    fn go_to_page(&mut self, page: &str) {
        let path: &[Code] = match page {
            "symbols" => &[Code::Symbols],
            "more" => &[Code::Symbols, Code::MoreSymbols],
            "numpad" => &[Code::Symbols, Code::Numpad],
            _ => &[],
        };
        for &code in path {
            self.osk
                .keyboard
                .layout(412.0, self.osk.keyboard.preferred_height());
            if let Some((x, y)) = find(&self.osk.keyboard, |k| k.code == code) {
                self.osk.keyboard.pointer_down(0, x, y, 0);
                self.osk.keyboard.pointer_up(0, 10);
            }
        }
    }

    /// Holds down the key labeled `label`, to show its pressed look.
    fn press(&mut self, label: &str, width: f32) {
        self.osk
            .keyboard
            .layout(width, self.osk.keyboard.preferred_height());
        if let Some((x, y)) = find(&self.osk.keyboard, |k| k.label == label) {
            self.osk.keyboard.pointer_down(0, x, y, 0);
        }
    }

    fn apply(&mut self, events: Vec<Event>) {
        for e in events {
            let text = match e {
                Event::Output(Output::Key { keysym, state }) => describe(keysym, state),
                Event::Output(Output::HalfSpace) => "HalfSpace".into(),
                Event::Output(Output::ToggleMode) => "ToggleMode".into(),
                Event::SelectCandidate(i) => format!("SelectCandidate({i})"),
                Event::Undo => "Undo".into(),
                Event::Hide => "Hide".into(),
            };
            println!("{text}");
            self.log.push_str(&text);
            self.log.push(' ');
            let keep = self.log.len().saturating_sub(120);
            if keep > 0 {
                let cut = self
                    .log
                    .char_indices()
                    .map(|(i, _)| i)
                    .find(|&i| i >= keep)
                    .unwrap_or(0);
                self.log.drain(..cut);
            }
        }
    }
}

fn find(kb: &Keyboard, pred: impl Fn(&sweet_keyboard_layout::Key) -> bool) -> Option<(f32, f32)> {
    kb.rows()
        .iter()
        .flatten()
        .find(|k| pred(k))
        .map(|k| (k.rect.center_x(), k.rect.center_y()))
}

fn sample_candidates() -> Candidates {
    let items = [
        "変換",
        "返還",
        "編纂",
        "へんかん",
        "ヘンカン",
        "偏官",
        "変換候補",
        "返還金",
    ];
    Candidates {
        items: items.iter().map(|s| s.to_string()).collect(),
        cursor: Some(0),
    }
}

fn describe(keysym: u32, state: u32) -> String {
    let name = match keysym {
        keysym::SPACE => "space".to_owned(),
        keysym::BACKSPACE => "BackSpace".to_owned(),
        keysym::RETURN => "Return".to_owned(),
        keysym::LEFT => "Left".to_owned(),
        keysym::RIGHT => "Right".to_owned(),
        k if k >= 0x0100_0000 => format!("U+{:04X}", k - 0x0100_0000),
        k => char::from_u32(k).map_or(format!("0x{k:x}"), |c| c.to_string()),
    };
    if state & keysym::SHIFT_MASK != 0 {
        format!("Shift+{name}")
    } else {
        name
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = self.now();
        let full = ui.max_rect();
        let width = full.width();
        let origin = egui::pos2(full.left(), full.top() + STATUS_HEIGHT);

        let events = self.osk.handle_input(&ctx, origin, width, now);
        self.apply(events);

        let painter = ui.painter().clone();
        let status = egui::Rect::from_min_size(full.min, egui::vec2(width, STATUS_HEIGHT));
        painter.rect_filled(status, 0.0, self.osk.theme.background);
        painter.text(
            status.left_center() + egui::vec2(8.0, 0.0),
            egui::Align2::LEFT_CENTER,
            format!(
                "[{}] {}",
                theme::NAMES[self.theme_index % theme::NAMES.len()],
                self.log
            ),
            egui::FontId::proportional(12.0),
            self.osk.theme.sub_text,
        );
        self.osk.paint(&painter, origin, width);

        // Keyboard shortcuts for the preview only.
        ctx.input(|i| {
            if i.key_pressed(egui::Key::F1) {
                self.theme_index = (self.theme_index + 1) % theme::NAMES.len();
                self.osk.theme = Theme::by_index(self.theme_index, false);
            }
            if i.key_pressed(egui::Key::F2) {
                let c = if self.osk.candidates().items.is_empty() {
                    sample_candidates()
                } else {
                    Candidates::default()
                };
                self.osk.set_candidates(c);
            }
            if i.key_pressed(egui::Key::F3) {
                let composing = !self.osk.keyboard.composing();
                self.osk.keyboard.set_state(composing, false);
            }
        });

        let wanted = egui::vec2(width, STATUS_HEIGHT + self.osk.preferred_height());
        if (ctx.content_rect().height() - wanted.y).abs() > 0.5 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(wanted));
        }
        if let Some(deadline) = self.osk.next_deadline() {
            ctx.request_repaint_after(std::time::Duration::from_millis(
                deadline.saturating_sub(now),
            ));
        }
        if self.osk.is_pressed() {
            ctx.request_repaint();
        }

        if let Some(path) = self.screenshot.clone() {
            self.frames += 1;
            if self.frames == 3 && !self.screenshot_requested {
                self.screenshot_requested = true;
                let done = Arc::clone(&self.screenshot_done);
                let waker = ctx.clone();
                ctx.request_screenshot(move |image| {
                    save_png(&path, &image);
                    done.store(true, std::sync::atomic::Ordering::SeqCst);
                    waker.request_repaint();
                });
            }
            if self
                .screenshot_done
                .load(std::sync::atomic::Ordering::SeqCst)
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.request_repaint();
            }
        }
    }
}

fn save_png(path: &std::path::Path, image: &egui::ColorImage) {
    let [w, h] = image.size;
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
    match image::save_buffer(
        path,
        &bytes,
        w as u32,
        h as u32,
        image::ExtendedColorType::Rgba8,
    ) {
        Ok(()) => eprintln!("saved {}", path.display()),
        Err(e) => eprintln!("cannot save {}: {e}", path.display()),
    }
}

fn main() -> eframe::Result {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let width = args.width.unwrap_or(412.0);
    let height =
        STATUS_HEIGHT + Osk::new(Keyboard::default(), Theme::sweet(false)).preferred_height();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Sweet Keyboard preview")
            .with_inner_size([width, height])
            .with_resizable(true),
        ..Default::default()
    };
    eframe::run_native(
        "sweet-keyboard-preview",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc, args)))),
    )
}
