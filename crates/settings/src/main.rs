//! Sweet Keyboard settings GUI (`sweet-keyboard-settings`).
//!
//! Styled after Sweet IME's settings app, with a live interactive keyboard
//! preview, visual theme gallery, Sweet IME sync, and instant auto-save to
//! `~/.config/sweet-keyboard/config.toml`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod theme_page;
mod ui_kit;
mod update;
mod update_ui;

use std::path::PathBuf;
use std::time::Instant;

use eframe::egui::{self, Color32, CornerRadius, Pos2, RichText, Sense, Stroke, StrokeKind, vec2};
use sweet_keyboard_config::sweet_sync;
use sweet_keyboard_config::{CliOverrides, LayoutMode, Settings, ThemeChoice};
use sweet_keyboard_layout::Keyboard;
use sweet_keyboard_view::soft::{SoftRenderer, Target};
use sweet_keyboard_view::{Candidates, Osk, Theme, fonts};
use ui_kit::{L, M, NavIcon, S, XS};

const SIDEBAR_WIDTH: f32 = 186.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Layout,
    Theme,
    System,
    About,
}

impl Page {
    const ALL: [Page; 4] = [Page::Layout, Page::Theme, Page::System, Page::About];

    fn from_arg(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "layout" => Some(Self::Layout),
            "theme" => Some(Self::Theme),
            "system" | "font" => Some(Self::System),
            "about" => Some(Self::About),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Page::Layout => "レイアウト",
            Page::Theme => "テーマ",
            Page::System => "フォント・動作",
            Page::About => "情報",
        }
    }

    fn icon(self) -> NavIcon {
        match self {
            Page::Layout => NavIcon::Layout,
            Page::Theme => NavIcon::Theme,
            Page::System => NavIcon::System,
            Page::About => NavIcon::About,
        }
    }
}

struct Args {
    page: Page,
    config: Option<PathBuf>,
    screenshot: Option<PathBuf>,
}

fn parse_args() -> Args {
    let mut args = Args {
        page: Page::Layout,
        config: None,
        screenshot: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--page" => {
                if let Some(p) = it.next().and_then(|s| Page::from_arg(&s)) {
                    args.page = p;
                }
            }
            "--config" => args.config = it.next().map(PathBuf::from),
            "--screenshot" => args.screenshot = it.next().map(PathBuf::from),
            "-h" | "--help" => {
                println!(
                    "usage: sweet-keyboard-settings [--page layout|theme|system|about] [--config PATH]"
                );
                std::process::exit(0);
            }
            _ => {}
        }
    }
    args
}

fn main() -> eframe::Result<()> {
    let args = parse_args();
    if let Some(out_path) = args.screenshot.clone() {
        render_screenshot(args, &out_path);
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Sweet Keyboard の設定")
            .with_app_id("sweet-keyboard-settings")
            .with_inner_size([860.0, 640.0])
            .with_min_inner_size([640.0, 460.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Sweet Keyboard の設定",
        options,
        Box::new(move |cc| Ok(Box::new(SettingsApp::new(&cc.egui_ctx, args)))),
    )
}

fn render_screenshot(args: Args, out_path: &std::path::Path) {
    let ctx = egui::Context::default();
    let mut app = SettingsApp::new(&ctx, args);
    let (lw, lh, ppp) = (860.0_f32, 640.0_f32, 1.5_f32);
    let (w, h) = ((lw * ppp).round() as usize, (lh * ppp).round() as usize);
    let mut pixels = vec![0u32; w * h];
    let mut renderer = SoftRenderer::default();
    for _ in 0..3 {
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(lw, lh))),
            ..Default::default()
        };
        raw.viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(ppp);
        let mut full = ctx.run_ui(raw, |ui| app.draw_ui(ui));
        renderer.update_textures(&full.textures_delta);
        let primitives = ctx.tessellate(full.shapes, full.pixels_per_point);
        let bg = app.active_theme(&ctx).background;
        let mut target = Target {
            pixels: &mut pixels,
            width: w,
            height: h,
        };
        renderer.render(&mut target, &primitives, full.pixels_per_point, bg);
        renderer.free_textures(&full.textures_delta);
        full.textures_delta.clear();
    }
    if let Err(e) = save_argb_png(out_path, &pixels, w as u32, h as u32) {
        eprintln!("screenshot failed: {e}");
        std::process::exit(1);
    }
}

struct SettingsApp {
    page: Page,
    config_path: Option<PathBuf>,
    settings: Settings,
    font_input: String,
    detected_font: Option<PathBuf>,
    sweet_ime_theme_id: Option<String>,
    save_status: SaveStatus,
    updater: update::Updater,
    osk: Osk,
    start: Instant,
}

enum SaveStatus {
    Clean,
    Saved,
    Error(String),
}

impl SettingsApp {
    fn new(ctx: &egui::Context, args: Args) -> Self {
        let cli = CliOverrides {
            config: args.config.clone(),
            ..Default::default()
        };
        let settings = sweet_keyboard_config::resolve(&cli).unwrap_or_default();
        let config_path = args.config.or_else(sweet_keyboard_config::default_path);
        ui_kit::setup(ctx, settings.font.as_deref());

        let detected_font = fonts::find(settings.font.as_deref());
        let font_input = settings
            .font
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let sweet_ime_theme_id = sweet_sync::config_dir()
            .and_then(|d| std::fs::read_to_string(d.join("config.txt")).ok())
            .and_then(|s| sweet_sync::parse_config_theme(&s));

        let system_dark = ctx.theme() == egui::Theme::Dark;
        let theme = resolve_theme(&settings.theme, system_dark);
        let mut kb = Keyboard::new(settings.keyboard);
        kb.set_pc(settings.layout == LayoutMode::Pc);
        let mut osk = Osk::new(kb, theme);
        osk.set_candidates(sample_candidates());

        let mut updater = update::Updater::new(settings.update_channel);
        if settings.update_check && args.screenshot.is_none() {
            updater.check(ctx);
        }

        Self {
            page: args.page,
            config_path,
            settings,
            font_input,
            detected_font,
            sweet_ime_theme_id,
            save_status: SaveStatus::Clean,
            updater,
            osk,
            start: Instant::now(),
        }
    }

    fn system_dark(&self, ctx: &egui::Context) -> bool {
        ctx.system_theme().unwrap_or_else(|| ctx.theme()) == egui::Theme::Dark
    }

    fn active_theme(&self, ctx: &egui::Context) -> Theme {
        resolve_theme(&self.settings.theme, self.system_dark(ctx))
    }

    fn save(&mut self, ctx: &egui::Context) {
        self.osk.keyboard.set_options(self.settings.keyboard);
        self.osk
            .keyboard
            .set_pc(self.settings.layout == LayoutMode::Pc);
        self.osk.theme = self.active_theme(ctx);

        let Some(path) = self.config_path.as_deref() else {
            self.save_status = SaveStatus::Error("設定ファイルの保存先を特定できません".into());
            return;
        };
        match sweet_keyboard_config::save_file(path, &self.settings.to_file_config()) {
            Ok(()) => self.save_status = SaveStatus::Saved,
            Err(e) => self.save_status = SaveStatus::Error(e),
        }
    }

    fn show_layout_page(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;

        ui_kit::page_title(ui, "レイアウト");
        ui.label(
            RichText::new(
                "キーボードの配列やサイズを調整します。下のプレビューは実際にタップして試せます。",
            )
            .small()
            .weak(),
        );
        ui.add_space(M);

        // Live interactive keyboard preview card
        ui_kit::card_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("ライブプレビュー").size(14.5).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut show_cands = !self.osk.candidates().items.is_empty();
                    if ui_kit::chip_button(ui, "候補バー", show_cands).clicked() {
                        show_cands = !show_cands;
                        self.osk.set_candidates(if show_cands {
                            sample_candidates()
                        } else {
                            Candidates::default()
                        });
                    }
                    let is_pc = self.osk.keyboard.pc();
                    if ui_kit::chip_button(ui, "PC 配列", is_pc).clicked() {
                        self.osk.keyboard.set_pc(true);
                    }
                    if ui_kit::chip_button(ui, "スマホ配列", !is_pc).clicked() {
                        self.osk.keyboard.set_pc(false);
                    }
                });
            });
            ui.add_space(S);
            self.paint_preview(ui);
        });

        ui.add_space(M);

        // Layout settings card
        ui_kit::card_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());

            ui_kit::setting_row(
                ui,
                "起動時の配列",
                "キーボードを開いたときの初期配列を選びます（ツールバーからいつでも切替可能）",
                |ui| {
                    if ui_kit::chip_button(ui, "PC 配列", self.settings.layout == LayoutMode::Pc)
                        .clicked()
                    {
                        self.settings.layout = LayoutMode::Pc;
                        changed = true;
                    }
                    if ui_kit::chip_button(
                        ui,
                        "スマホ配列",
                        self.settings.layout == LayoutMode::Phone,
                    )
                    .clicked()
                    {
                        self.settings.layout = LayoutMode::Phone;
                        changed = true;
                    }
                },
            );

            ui_kit::setting_divider(ui);

            ui_kit::setting_row(
                ui,
                "数字の段を常時表示（スマホ配列）",
                "オフのときは q〜p キーの長押しで数字を入力できます",
                |ui| {
                    if ui_kit::toggle(ui, &mut self.settings.keyboard.number_row).changed() {
                        changed = true;
                    }
                },
            );

            ui_kit::setting_divider(ui);

            ui_kit::setting_row(
                ui,
                "キー行の高さ",
                &format!(
                    "現在 {:.0} dp（PC 配列では約 0.85 倍の高さになります）",
                    self.settings.keyboard.row_height
                ),
                |ui| {
                    for (label, val) in [("大きめ", 64.0), ("標準", 58.0), ("小さめ", 53.0)]
                    {
                        let sel = (self.settings.keyboard.row_height - val).abs() < 0.5;
                        if ui_kit::chip_button(ui, label, sel).clicked() {
                            self.settings.keyboard.row_height = val;
                            changed = true;
                        }
                    }
                },
            );
            ui.add_space(XS);
            if ui
                .add(
                    egui::Slider::new(&mut self.settings.keyboard.row_height, 44.0..=76.0)
                        .step_by(1.0)
                        .suffix(" dp"),
                )
                .changed()
            {
                changed = true;
            }

            ui_kit::setting_divider(ui);

            ui_kit::setting_row(
                ui,
                "句読点キーの幅（スマホ配列）",
                &format!(
                    "「、」「。」キーの幅倍率（現在 {:.2}x）",
                    self.settings.keyboard.punctuation_width
                ),
                |ui| {
                    for (label, val) in [("広め", 1.35), ("標準", 1.0), ("狭め", 0.85)] {
                        let sel = (self.settings.keyboard.punctuation_width - val).abs() < 0.02;
                        if ui_kit::chip_button(ui, label, sel).clicked() {
                            self.settings.keyboard.punctuation_width = val;
                            changed = true;
                        }
                    }
                },
            );
            ui.add_space(XS);
            if ui
                .add(
                    egui::Slider::new(&mut self.settings.keyboard.punctuation_width, 0.7..=1.5)
                        .step_by(0.05)
                        .suffix("x"),
                )
                .changed()
            {
                changed = true;
            }
        });

        changed
    }

    fn paint_preview(&mut self, ui: &mut egui::Ui) {
        let avail_w = ui.available_width().max(320.0);
        // Scale down slightly inside the settings card so the full keyboard fits comfortably.
        let natural_h = self.osk.preferred_height();
        let max_h = 220.0;
        let scale = (max_h / natural_h).min(1.0);
        let draw_h = (natural_h * scale).round();
        let draw_w = avail_w;

        let (rect, response) =
            ui.allocate_exact_size(vec2(draw_w, draw_h), Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, CornerRadius::same(6), self.osk.theme.background);

        // Route mouse interaction into the live Osk preview.
        let now = self.start.elapsed().as_millis() as u64;
        if let Some(pos) = response.interact_pointer_pos() {
            let local = Pos2::new(pos.x - rect.left(), (pos.y - rect.top()) / scale);
            if response.is_pointer_button_down_on() {
                if ui.input(|i| i.pointer.primary_pressed()) {
                    let _ = self.osk.pointer_down(0, local, now);
                } else {
                    let _ = self.osk.pointer_move(0, local);
                }
            }
        }
        if ui.input(|i| i.pointer.primary_released()) {
            let _ = self.osk.pointer_up(0, now);
        }

        // Paint Osk at natural coordinates if scale == 1, or scaled height by using row_height temporarily.
        let saved_opts = self.osk.keyboard.options();
        if (scale - 1.0).abs() > 0.01 {
            let mut scaled = saved_opts;
            scaled.row_height *= scale;
            self.osk.keyboard.set_options(scaled);
        }
        self.osk.paint(&p, rect.min, draw_w);
        if (scale - 1.0).abs() > 0.01 {
            self.osk.keyboard.set_options(saved_opts);
        }

        p.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
            StrokeKind::Inside,
        );
    }

    fn show_system_page(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;

        ui_kit::page_title(ui, "フォント・動作");
        ui.label(
            RichText::new("日本語フォントの指定と、Wayland ショートカット送信や自動起動の状態を確認できます。")
                .small()
                .weak(),
        );
        ui.add_space(M);

        // Font card
        ui_kit::card_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("日本語フォント").size(15.5).strong());
            let detected = self
                .detected_font
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| {
                    "見つかりません（Noto Sans CJK などをインストールしてください）".into()
                });
            ui.label(
                RichText::new(format!("現在のフォント: {detected}"))
                    .small()
                    .weak(),
            );
            ui.add_space(S);

            ui.horizontal(|ui| {
                let edit = egui::TextEdit::singleline(&mut self.font_input)
                    .hint_text("空欄で自動検出（例: /usr/share/fonts/.../NotoSansCJK-Regular.ttc）")
                    .desired_width((ui.available_width() - 150.0).max(160.0));
                let resp = ui.add(edit);
                if ui.add(ui_kit::accent_button(ui, "適用")).clicked()
                    || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    let trimmed = self.font_input.trim();
                    self.settings.font = (!trimmed.is_empty()).then(|| PathBuf::from(trimmed));
                    self.detected_font = fonts::find(self.settings.font.as_deref());
                    if let Some(path) = self.detected_font.as_deref() {
                        let _ = fonts::install(ui.ctx(), path);
                    }
                    changed = true;
                }
                if ui.button("自動").clicked() && !self.font_input.is_empty() {
                    self.font_input.clear();
                    self.settings.font = None;
                    self.detected_font = fonts::find(None);
                    if let Some(path) = self.detected_font.as_deref() {
                        let _ = fonts::install(ui.ctx(), path);
                    }
                    changed = true;
                }
            });
        });

        ui.add_space(M);

        // Shortcut backend status card
        ui_kit::card_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("PC 配列ショートカット送信（/dev/uinput）").size(15.5).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let uinput_ok = check_uinput_writable();
                    if uinput_ok {
                        ui_kit::badge(
                            ui,
                            "利用可能",
                            Color32::from_rgb(0x2e, 0x7d, 0x32),
                            Color32::WHITE,
                        );
                    } else {
                        ui_kit::badge(
                            ui,
                            "未設定",
                            ui.visuals().widgets.inactive.weak_bg_fill,
                            ui.visuals().text_color(),
                        );
                    }
                });
            });
            ui.label(
                RichText::new("KDE Plasma などで許可ダイアログやトレイアイコンを出さずに Ctrl/Alt/Shift ショートカットを送るには、同梱の udev ルールを導入してください。")
                    .small()
                    .weak(),
            );
            ui.add_space(S);
            let cmd = "sudo install -Dm644 data/99-sweet-keyboard-uinput.rules /etc/udev/rules.d/99-sweet-keyboard-uinput.rules && sudo udevadm control --reload-rules && sudo udevadm trigger /dev/uinput";
            egui::Frame::new()
                .fill(ui.visuals().extreme_bg_color)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(ui_kit::margin(10.0, 8.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(cmd).monospace().size(12.0));
                });
            ui.add_space(XS);
            if ui.button("コマンドをコピー").clicked() {
                ui.ctx().copy_text(cmd.to_owned());
            }
        });

        ui.add_space(M);

        // Toggle & autostart hint card
        ui_kit::card_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("表示切替と自動起動").size(15.5).strong());
            ui.label(
                RichText::new("コンポジタのショートカットやパネルボタンに `sweet-keyboard toggle` を割り当てると、いつでもキーボードを出せます。")
                    .small()
                    .weak(),
            );
            ui.add_space(XS);
            ui.label(
                RichText::new("自動起動: data/sweet-keyboard.desktop（~/.config/autostart/）または data/sweet-keyboard.service（systemd --user）")
                    .small()
                    .weak(),
            );
        });

        changed
    }

    fn show_about_page(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui_kit::page_title(ui, "情報");
        ui.add_space(S);

        ui_kit::card_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Sweet Keyboard").size(20.0).strong());
            ui.label(
                RichText::new(format!("バージョン {}", env!("CARGO_PKG_VERSION")))
                    .small()
                    .weak(),
            );
            ui.add_space(S);
            ui.label("Linux（Wayland）+ Fcitx5 向けの軽量オンスクリーンキーボードです。Sweet IME および Mozc に対応しています。");
            ui.label(RichText::new("ライセンス: MIT License").small().weak());

            ui_kit::setting_divider(ui);

            let path_str = self
                .config_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "（未特定）".into());
            ui_kit::setting_row(ui, "設定ファイル", &path_str, |ui| {
                if ui.button("既定値に戻す").clicked() {
                    self.settings = Settings::default();
                    self.font_input.clear();
                    self.detected_font = fonts::find(None);
                    changed = true;
                }
            });
        });

        ui.add_space(M);
        if update_ui::section(
            ui,
            &mut self.updater,
            &mut self.settings.update_check,
            &mut self.settings.update_channel,
        ) {
            changed = true;
        }

        changed
    }
}

impl SettingsApp {
    fn draw_ui(&mut self, ui: &mut egui::Ui) {
        self.updater.poll();
        let ctx = ui.ctx().clone();
        let active = self.active_theme(&ctx);
        let appearance = ui_kit::apply_theme(&ctx, &active);

        // Left sidebar (matching Sweet IME's exact margins, version pill, and indicator)
        egui::Panel::left("sidebar")
            .exact_size(SIDEBAR_WIDTH)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(appearance.sidebar_fill)
                    .inner_margin(ui_kit::margin(M, L)),
            )
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 6,
                        right: 2,
                        top: 4,
                        bottom: 2,
                    })
                    .show(ui, |ui| {
                        ui.spacing_mut().interact_size.y = 0.0;
                        ui.label(RichText::new("Sweet Keyboard").size(18.5).strong());
                        ui.add_space(6.0);
                        ui_kit::version_pill(ui, concat!("v", env!("CARGO_PKG_VERSION")));
                    });
                ui.add_space(M);
                ui.spacing_mut().item_spacing.y = 3.0;

                let mut active_indicator = None;
                for page in Page::ALL {
                    if page == Page::About {
                        ui.add_space(S);
                        ui_kit::setting_divider(ui);
                        ui.add_space(S);
                    }
                    let selected = self.page == page;
                    let item = appearance.nav_item(ui, page.icon(), page.label(), selected);
                    if selected {
                        active_indicator = Some((item.rect.left(), item.rect.center().y));
                    }
                    if item.clicked() {
                        self.page = page;
                    }
                }
                if let Some((left_x, center_y)) = active_indicator {
                    appearance.paint_nav_indicator(ui, left_x, center_y);
                }

                // Bottom actions + save status
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    match &self.save_status {
                        SaveStatus::Clean => {
                            ui.label(RichText::new("変更は自動保存されます").small().weak());
                        }
                        SaveStatus::Saved => {
                            ui.label(
                                RichText::new("✓ 保存しました")
                                    .small()
                                    .color(appearance.accent),
                            );
                        }
                        SaveStatus::Error(err) => {
                            ui.label(
                                RichText::new(format!("保存エラー: {err}"))
                                    .small()
                                    .color(Color32::from_rgb(0xe0, 0x52, 0x52)),
                            );
                        }
                    }
                    #[cfg(target_os = "linux")]
                    {
                        ui.add_space(S);
                        if ui
                            .add_sized(
                                [ui.available_width(), 32.0],
                                ui_kit::accent_button(ui, "キーボード切替"),
                            )
                            .clicked()
                        {
                            let _ = std::process::Command::new("sweet-keyboard")
                                .arg("toggle")
                                .spawn();
                        }
                    }
                });
            });

        // Subtle vertical divider between sidebar and content
        let content_rect = ui.available_rect_before_wrap();
        ui.painter().vline(
            content_rect.left(),
            content_rect.y_range(),
            Stroke::new(1.0, appearance.hairline),
        );

        // Main content area
        let sys_dark = self.system_dark(&ctx);
        let mut changed = false;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(appearance.panel_fill)
                    .inner_margin(egui::Margin::symmetric(24, 20)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let max_w = ui.available_width().min(720.0);
                        ui.set_max_width(max_w);
                        update_ui::banner(ui, &mut self.updater);
                        changed = match self.page {
                            Page::Layout => self.show_layout_page(ui),
                            Page::Theme => theme_page::show(
                                ui,
                                &mut self.settings.theme,
                                sys_dark,
                                self.sweet_ime_theme_id.as_deref(),
                            ),
                            Page::System => self.show_system_page(ui),
                            Page::About => self.show_about_page(ui),
                        };
                    });
            });

        if changed {
            self.save(&ctx);
        }
    }
}

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw_ui(ui);
    }
}

fn resolve_theme(choice: &ThemeChoice, system_dark: bool) -> Theme {
    match choice {
        ThemeChoice::SyncSweetIme => sweet_sync::config_dir()
            .and_then(|d| sweet_sync::load_from_dir(&d, system_dark))
            .unwrap_or_else(|| Theme::by_index(0, system_dark)),
        ThemeChoice::Fixed(idx) => Theme::by_index(*idx, system_dark),
    }
}

fn sample_candidates() -> Candidates {
    Candidates {
        items: vec![
            "漢字".into(),
            "感じ".into(),
            "幹事".into(),
            "カンジ [[全] カタカナ]".into(),
            "かんじ".into(),
        ],
        cursor: Some(0),
        has_prev: false,
        has_next: true,
    }
}

fn check_uinput_writable() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/uinput")
            .is_ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Minimal uncompressed PNG encoder for `--screenshot` (no extra crate needed).
fn save_argb_png(path: &std::path::Path, pixels: &[u32], w: u32, h: u32) -> std::io::Result<()> {
    let mut raw = Vec::with_capacity((w as usize * 4 + 1) * h as usize);
    for y in 0..h as usize {
        raw.push(0);
        for x in 0..w as usize {
            let p = pixels[y * w as usize + x];
            raw.extend_from_slice(&[
                ((p >> 16) & 0xff) as u8,
                ((p >> 8) & 0xff) as u8,
                (p & 0xff) as u8,
                ((p >> 24) & 0xff) as u8,
            ]);
        }
    }
    let zlib = zlib_stored(&raw);
    let mut out = Vec::new();
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    push_chunk(&mut out, *b"IHDR", &ihdr);
    push_chunk(&mut out, *b"IDAT", &zlib);
    push_chunk(&mut out, *b"IEND", &[]);
    std::fs::write(path, out)
}

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut it = data.chunks(65_535).peekable();
    while let Some(chunk) = it.next() {
        let last = it.peek().is_none() as u8;
        out.push(last);
        let len = chunk.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    let (mut s1, mut s2) = (1u32, 0u32);
    for &b in data {
        s1 = (s1 + b as u32) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    out.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    out
}

fn push_chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(data);
    let mut crc = !0u32;
    for &b in kind.iter().chain(data) {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (0u32.wrapping_sub(crc & 1)));
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
}
