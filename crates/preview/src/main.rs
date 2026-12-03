//! Shows the keyboard in a normal window and prints what it would send.
//!
//! ```text
//! sweet-keyboard-preview [--theme N] [--english] [--composing] [--converting]
//!                        [--candidates] [--page letters|symbols|more|numpad]
//!                        [--pc] [--tap LABEL]...
//!                        [--press KEY] [--width DP] [--screenshot OUT.png]
//!                        [--soft OUT.png [--scale PPP]]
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
    /// Start with the PC layout.
    pc: bool,
    /// Labels of keys to tap first (e.g. Ctrl Ctrl to lock Ctrl).
    taps: Vec<String>,
    page: Option<String>,
    press: Option<String>,
    width: Option<f32>,
    screenshot: Option<PathBuf>,
    /// Render with the software renderer to this PNG instead of opening a window.
    soft: Option<PathBuf>,
    scale: f32,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        scale: 1.0,
        ..Args::default()
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--theme" => {
                let raw = value("--theme")?;
                a.theme = Theme::index_from_str(&raw)
                    .ok_or_else(|| format!("--theme: unknown theme {raw:?}"))?;
            }
            "--english" => a.english = true,
            "--composing" => a.composing = true,
            "--converting" => {
                a.composing = true;
                a.converting = true;
            }
            "--candidates" => a.candidates = true,
            "--pc" => a.pc = true,
            "--tap" => a.taps.push(value("--tap")?),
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
            "--soft" => a.soft = Some(value("--soft")?.into()),
            "--scale" => {
                a.scale = value("--scale")?
                    .parse()
                    .map_err(|e| format!("--scale: {e}"))?
            }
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
        Self {
            osk: build_osk(&args),
            start: Instant::now(),
            log: String::new(),
            theme_index: args.theme,
            screenshot: args.screenshot,
            screenshot_requested: false,
            screenshot_done: Arc::default(),
            frames: 0,
        }
    }

    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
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
                Event::PrevPage => "PrevPage".into(),
                Event::NextPage => "NextPage".into(),
                Event::LayoutSwitched(pc) => format!("LayoutSwitched({pc})"),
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

/// The keyboard in the state the arguments ask for.
fn build_osk(args: &Args) -> Osk {
    let width = args.width.unwrap_or(412.0);
    let mut kb = Keyboard::new(Options::default());
    kb.set_english(args.english);
    kb.set_state(args.composing, args.converting);
    kb.set_undo_available(true);
    kb.set_pc(args.pc);
    // Taps 100 ms apart, so two taps of Ctrl lock it.
    for (i, label) in args.taps.iter().enumerate() {
        kb.layout(width, kb.preferred_height());
        if let Some((x, y)) = find(&kb, |k| k.label == label) {
            let t = 1_000 + i as u64 * 100;
            kb.pointer_down(0, x, y, t);
            kb.pointer_up(0, t + 10);
        }
    }
    let path: &[Code] = match args.page.as_deref() {
        Some("symbols") => &[Code::Symbols],
        Some("more") => &[Code::Symbols, Code::MoreSymbols],
        Some("numpad") => &[Code::Symbols, Code::Numpad],
        _ => &[],
    };
    for &code in path {
        kb.layout(width, kb.preferred_height());
        if let Some((x, y)) = find(&kb, |k| k.code == code) {
            kb.pointer_down(0, x, y, 0);
            kb.pointer_up(0, 10);
        }
    }
    if let Some(label) = args.press.as_deref() {
        kb.layout(width, kb.preferred_height());
        if let Some((x, y)) = find(&kb, |k| k.label == label) {
            kb.pointer_down(0, x, y, 0);
        }
    }
    let mut osk = Osk::new(kb, Theme::by_index(args.theme, false));
    if args.candidates {
        osk.set_candidates(sample_candidates());
    }
    osk
}

/// Draws the keyboard with the software renderer into a PNG, without a window.
fn render_soft(args: &Args, path: &std::path::Path) {
    let ctx = egui::Context::default();
    if let Some(font) = fonts::find(None) {
        fonts::install(&ctx, &font);
    }
    let mut osk = build_osk(args);
    let scale = args.scale;
    let width = args.width.unwrap_or(412.0);
    let (w, h) = (
        (width * scale).round() as usize,
        (osk.preferred_height() * scale).round() as usize,
    );
    let mut pixels = vec![0u32; w * h];
    let mut renderer = sweet_keyboard_view::soft::SoftRenderer::default();
    // The first frame loads the fonts; the second has the glyphs.
    for _ in 0..5 {
        let start = Instant::now();
        let mut target = sweet_keyboard_view::soft::Target {
            pixels: &mut pixels,
            width: w,
            height: h,
        };
        sweet_keyboard_view::soft::render_osk(&ctx, &mut renderer, &mut osk, &mut target, scale);
        eprintln!("frame: {:?}", start.elapsed());
    }
    let bytes: Vec<u8> = pixels
        .iter()
        .flat_map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8, (p >> 24) as u8])
        .collect();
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

fn find(kb: &Keyboard, pred: impl Fn(&sweet_keyboard_layout::Key) -> bool) -> Option<(f32, f32)> {
    kb.rows()
        .iter()
        .flatten()
        .find(|k| pred(k))
        .map(|k| (k.rect.center_x(), k.rect.center_y()))
}

fn sample_candidates() -> Candidates {
    // As Mozc sends them: comments in brackets, nine to a page.
    let items = [
        "変換",
        "返還",
        "編纂",
        "へんかん [ひらがな]",
        "ヘンカン [[全] カタカナ]",
        "偏官",
        "変換候補",
        "返還金",
        "変幻",
    ];
    Candidates {
        items: items.iter().map(|s| s.to_string()).collect(),
        cursor: Some(0),
        has_prev: false,
        has_next: true,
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
    if let Some(path) = args.soft.clone() {
        render_soft(&args, &path);
        return Ok(());
    }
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
