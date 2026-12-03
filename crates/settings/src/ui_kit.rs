//! Sweet IME–inspired UI components and theme styling for the settings window:
//! shared spacing rhythm, Windows 11–style cards, switches, badges, and
//! sidebar navigation with vector icons.

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2, pos2, vec2,
};
use sweet_keyboard_view::Theme;

pub const XS: f32 = 4.0;
pub const S: f32 = 8.0;
pub const M: f32 = 12.0;
pub const L: f32 = 16.0;

pub const RADIUS_SMALL: u8 = 4;
pub const RADIUS_CONTROL: u8 = 6;
pub const RADIUS_CARD: u8 = 8;
pub const RADIUS_PILL: u8 = 10;

pub fn margin(x: f32, y: f32) -> Margin {
    Margin::symmetric(x as i8, y as i8)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NavIcon {
    Layout,
    Theme,
    System,
    About,
}

pub struct Appearance {
    pub panel_fill: Color32,
    pub sidebar_fill: Color32,
    pub hairline: Color32,
    pub accent: Color32,
    pub selected: Color32,
    pub hover_fill: Color32,
}

/// Applies one-time typography and spacing setup (matching Sweet IME).
pub fn setup(ctx: &egui::Context, font: Option<&std::path::Path>) {
    if let Some(path) = sweet_keyboard_view::fonts::find(font) {
        let _ = sweet_keyboard_view::fonts::install(ctx, &path);
    }
    ctx.all_styles_mut(|s| {
        apply_shapes(&mut s.visuals);
        s.spacing.scroll = egui::style::ScrollStyle::solid();
        s.spacing.item_spacing = Vec2::splat(S);
        s.spacing.button_padding = Vec2::new(14.0, 6.0);
        s.spacing.interact_size.y = 32.0;
        s.text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(15.0));
        s.text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(14.5));
        s.text_styles
            .insert(egui::TextStyle::Heading, FontId::proportional(24.0));
        s.text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(12.5));
    });
}

fn apply_shapes(visuals: &mut egui::Visuals) {
    for w in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(RADIUS_CONTROL);
    }
    visuals.window_corner_radius = CornerRadius::same(RADIUS_CARD);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_CARD);
    visuals.handle_shape = egui::style::HandleShape::Circle;
}

/// Styles `ctx` to match the currently active keyboard [`Theme`].
pub fn apply_theme(ctx: &egui::Context, theme: &Theme) -> Appearance {
    let background = theme.background;
    let text = theme.text;
    let accent = theme.accent;
    let surface = if theme.dark {
        background.lerp_to_gamma(Color32::WHITE, 0.055)
    } else {
        background.lerp_to_gamma(Color32::WHITE, 0.82)
    };
    let sidebar_fill = background.lerp_to_gamma(text, if theme.dark { 0.045 } else { 0.03 });
    let hairline = background.lerp_to_gamma(text, if theme.dark { 0.16 } else { 0.14 });
    let selected = surface.lerp_to_gamma(accent, if theme.dark { 0.24 } else { 0.16 });
    let hover_fill = if theme.dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 14)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 10)
    };

    ctx.all_styles_mut(|style| {
        let visuals = &mut style.visuals;
        *visuals = if theme.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        apply_shapes(visuals);
        visuals.panel_fill = background;
        visuals.window_fill = surface;
        visuals.window_stroke = Stroke::new(1.0, hairline);
        visuals.faint_bg_color = surface;
        visuals.extreme_bg_color = background;
        visuals.weak_text_color = Some(theme.sub_text.lerp_to_gamma(text, 0.15));
        visuals.slider_trailing_fill = true;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, hairline);

        let track = surface.lerp_to_gamma(text, if theme.dark { 0.18 } else { 0.14 });
        let button_bg = surface.lerp_to_gamma(text, if theme.dark { 0.08 } else { 0.05 });
        let button_border = hairline.lerp_to_gamma(text, if theme.dark { 0.18 } else { 0.16 });
        visuals.widgets.inactive.bg_fill = track;
        visuals.widgets.inactive.weak_bg_fill = button_bg;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, button_border);
        visuals.widgets.hovered.bg_fill = selected;
        visuals.widgets.hovered.weak_bg_fill = selected;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, accent);
        let active_bg = surface.lerp_to_gamma(accent, if theme.dark { 0.30 } else { 0.22 });
        visuals.widgets.active.bg_fill = active_bg;
        visuals.widgets.active.weak_bg_fill = active_bg;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, accent);
        visuals.widgets.open.bg_fill = selected;
        visuals.widgets.open.weak_bg_fill = selected;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0, accent);

        for w in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            w.fg_stroke.color = text;
        }
        visuals.selection.bg_fill = accent;
        visuals.selection.stroke.color = contrasting_ink(accent);
    });

    Appearance {
        panel_fill: background,
        sidebar_fill,
        hairline,
        accent,
        selected,
        hover_fill,
    }
}

pub fn contrasting_ink(bg: Color32) -> Color32 {
    if relative_luminance(bg) > 0.36 {
        Color32::from_rgb(0x1c, 0x18, 0x1e)
    } else {
        Color32::WHITE
    }
}

fn relative_luminance(c: Color32) -> f32 {
    let lin = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

pub fn accent_button_fill(accent: Color32) -> Color32 {
    const MAX_LUM: f32 = 0.183;
    if relative_luminance(accent) <= MAX_LUM {
        return accent;
    }
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    for _ in 0..10 {
        let mid = (lo + hi) * 0.5;
        let c = accent.lerp_to_gamma(Color32::BLACK, mid);
        if relative_luminance(c) <= MAX_LUM {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    accent.lerp_to_gamma(Color32::BLACK, hi)
}

pub fn card_frame(ui: &Ui) -> Frame {
    let v = ui.visuals();
    Frame::new()
        .fill(v.faint_bg_color)
        .stroke(Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(margin(L, L))
}

pub fn bold_family() -> egui::FontFamily {
    egui::FontFamily::Name("bold".into())
}

pub fn bold_text(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(size, bold_family()))
}

pub fn page_title(ui: &mut Ui, text: &str) {
    ui.label(bold_text(text, 25.0));
    ui.add_space(XS);
}

pub fn setting_divider(ui: &mut Ui) {
    ui.add_space(S);
    let color = ui.visuals().widgets.noninteractive.bg_stroke.color;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter().hline(
        rect.left()..=rect.right(),
        rect.center().y,
        Stroke::new(1.0, color),
    );
    ui.add_space(S);
}

/// One row inside a card: title & description on the left, control on the
/// right, vertically centered against the full row height (matching Sweet IME's
/// `setting_row` / `balanced_row`).
pub fn setting_row(ui: &mut Ui, title: &str, desc: &str, control: impl FnOnce(&mut Ui)) {
    let total_w = ui.available_width();
    let row_id = ui.make_persistent_id(("setting_row", title));
    let prev_h: f32 = ui
        .ctx()
        .data(|d| d.get_temp(row_id))
        .unwrap_or(if desc.is_empty() { 34.0 } else { 48.0 });

    let resp = ui.horizontal(|ui| {
        ui.set_min_height(prev_h);
        let left = ui.allocate_ui_with_layout(
            vec2((total_w * 0.54).max(160.0), prev_h),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).size(15.5));
                    if !desc.is_empty() {
                        ui.label(RichText::new(desc).small().weak());
                    }
                })
                .response
                .rect
                .height()
            },
        );
        let right = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.set_min_height(prev_h);
            control(ui);
        });
        left.inner.max(right.response.rect.height()).max(32.0)
    });
    let measured = resp.inner;
    if (measured - prev_h).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(row_id, measured));
        ui.ctx().request_repaint();
    }
}

/// A Windows 11 style on/off switch (adapted from Sweet IME).
pub fn toggle(ui: &mut Ui, on: &mut bool) -> egui::Response {
    let size = Vec2::new(42.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(response.id, *on, 0.14);
    let accent = ui.visuals().selection.bg_fill;
    let off_stroke = ui.visuals().weak_text_color();
    let radius = rect.height() / 2.0;
    let painter = ui.painter();
    if *on {
        painter.rect_filled(rect, radius, accent);
    } else {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.2, off_stroke),
            StrokeKind::Inside,
        );
    }
    let knob_r = if *on { 6.5 } else { 5.5 } + if response.hovered() { 0.8 } else { 0.0 };
    let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
    let knob = if *on {
        contrasting_ink(accent)
    } else {
        off_stroke
    };
    painter.circle_filled(pos2(x, rect.center().y), knob_r, knob);
    response
}

/// A pill badge (e.g. "使用中", "同期中").
pub fn badge(ui: &mut Ui, text: &str, fill: Color32, ink: Color32) {
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(RADIUS_PILL))
        .inner_margin(Margin::symmetric(10, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.0).color(ink).strong());
        });
}

/// A compact accent-colored button.
pub fn accent_button(ui: &Ui, text: &str) -> egui::Button<'static> {
    let fill = accent_button_fill(ui.visuals().selection.bg_fill);
    egui::Button::new(
        RichText::new(text.to_owned())
            .size(13.5)
            .color(Color32::WHITE),
    )
    .fill(fill)
    .wrap_mode(egui::TextWrapMode::Extend)
}

/// A preset/segment pill button.
pub fn chip_button(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let visuals = ui.visuals();
    let (fill, text_color, stroke) = if selected {
        let fill = accent_button_fill(visuals.selection.bg_fill);
        (fill, Color32::WHITE, Stroke::NONE)
    } else {
        (
            visuals.widgets.inactive.weak_bg_fill,
            visuals.text_color(),
            visuals.widgets.inactive.bg_stroke,
        )
    };
    ui.add(
        egui::Button::new(RichText::new(label).size(13.5).color(text_color))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(RADIUS_CONTROL)),
    )
}

/// Subtle version / metadata pill (matching Sweet IME's sidebar version pill).
pub fn version_pill(ui: &mut Ui, text: &str) {
    let fill = ui.visuals().widgets.inactive.weak_bg_fill;
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke.color;
    let color = ui.visuals().weak_text_color();
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(CornerRadius::same(RADIUS_PILL))
        .inner_margin(Margin::symmetric(9, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.0).color(color));
        });
}

impl Appearance {
    /// Sidebar navigation item matching Sweet IME's `Appearance::navigation_item`.
    pub fn nav_item(
        &self,
        ui: &mut Ui,
        icon: NavIcon,
        label: &str,
        selected: bool,
    ) -> egui::Response {
        let desired = Vec2::new(ui.available_width(), 34.0);
        let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
        let fill = if selected {
            self.selected
        } else if response.hovered() {
            self.hover_fill
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), fill);
        }

        let visuals = ui.visuals();
        let icon_color = if selected {
            self.accent
        } else {
            visuals.weak_text_color()
        };
        paint_nav_icon(
            ui.painter(),
            icon,
            pos2(rect.left() + 21.0, rect.center().y),
            icon_color,
        );

        let text_color = if selected {
            visuals.strong_text_color()
        } else {
            visuals.text_color()
        };
        let galley =
            ui.painter()
                .layout_no_wrap(label.to_owned(), FontId::proportional(15.0), text_color);
        let text_pos = pos2(rect.left() + 35.0, rect.center().y - galley.size().y * 0.5);
        ui.painter().galley(text_pos, galley, text_color);
        response
    }

    /// Paints the active sidebar accent bar, sliding smoothly along Y (matching Sweet IME).
    pub fn paint_nav_indicator(&self, ui: &Ui, left_x: f32, target_center_y: f32) {
        let init_key = egui::Id::unique("sweet_kb_nav_indicator_init");
        let initialized = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(init_key).unwrap_or(false));
        let anim_time = if initialized {
            ui.style().animation_time
        } else {
            ui.ctx().data_mut(|d| d.insert_temp(init_key, true));
            0.0
        };
        let anim_y = ui.ctx().animate_value_with_time(
            egui::Id::unique("sweet_kb_nav_indicator_y"),
            target_center_y,
            anim_time,
        );
        let marker = Rect::from_center_size(pos2(left_x + 4.5, anim_y), vec2(3.0, 16.0));
        ui.painter()
            .rect_filled(marker, CornerRadius::same(2), self.accent);
    }
}

fn paint_nav_icon(p: &egui::Painter, icon: NavIcon, c: Pos2, color: Color32) {
    let pt = |dx: f32, dy: f32| pos2(c.x + dx, c.y + dy);
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pt(x0, y0), pt(x1, y1));
    let stroke = Stroke::new(1.35, color);

    match icon {
        NavIcon::Layout => {
            p.rect_stroke(
                rect(-6.0, -4.0, 6.0, 4.0),
                CornerRadius::same(2),
                stroke,
                StrokeKind::Middle,
            );
            for dx in [-3.2, 0.0, 3.2] {
                p.circle_filled(pt(dx, -1.4), 0.7, color);
            }
            p.line_segment([pt(-3.2, 1.8), pt(3.2, 1.8)], stroke);
        }
        NavIcon::Theme => {
            p.circle_stroke(c, 5.5, stroke);
            p.circle_filled(pt(-2.0, -1.8), 0.9, color);
            p.circle_filled(pt(2.0, -1.8), 0.9, color);
            p.circle_filled(pt(-2.1, 1.8), 0.9, color);
            p.circle_stroke(pt(2.0, 2.0), 1.1, stroke);
        }
        NavIcon::System => {
            // Two horizontal sliders (standard preferences / tune icon).
            p.line_segment([pt(-5.5, -2.5), pt(-3.5, -2.5)], stroke);
            p.circle_stroke(pt(-1.5, -2.5), 2.0, stroke);
            p.line_segment([pt(0.5, -2.5), pt(5.5, -2.5)], stroke);

            p.line_segment([pt(-5.5, 2.5), pt(-0.5, 2.5)], stroke);
            p.circle_stroke(pt(1.5, 2.5), 2.0, stroke);
            p.line_segment([pt(3.5, 2.5), pt(5.5, 2.5)], stroke);
        }
        NavIcon::About => {
            p.circle_stroke(c, 5.5, stroke);
            p.circle_filled(pt(0.0, -2.5), 0.8, color);
            p.line_segment([pt(0.0, -0.6), pt(0.0, 3.0)], stroke);
        }
    }
}
