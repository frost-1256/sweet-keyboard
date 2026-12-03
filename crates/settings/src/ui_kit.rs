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

/// A settings card: title and description on the left, `control` on the right
/// (ported directly from Sweet IME's `sweet_ui::card`).
pub fn card(ui: &mut Ui, title: &str, desc: &str, control: impl FnOnce(&mut Ui)) {
    let est = if desc.is_empty() { 24.0 } else { 44.0 };
    card_frame(ui).show(ui, |ui| {
        balanced_row(
            ui,
            ("card", title),
            est,
            |ui| {
                ui.spacing_mut().item_spacing.y = XS;
                ui.label(RichText::new(title).size(15.5));
                if !desc.is_empty() {
                    ui.label(RichText::new(desc).small().weak());
                }
            },
            control,
        );
    });
}

/// One row inside a card: title & description on the left, control on the
/// right, vertically centered against the full row height (ported directly
/// from Sweet IME's `balanced_row`).
pub fn setting_row(ui: &mut Ui, title: &str, desc: &str, control: impl FnOnce(&mut Ui)) {
    let est = if desc.is_empty() { 24.0 } else { 44.0 };
    balanced_row(
        ui,
        ("setting_row", title),
        est,
        |ui| {
            ui.spacing_mut().item_spacing.y = XS;
            ui.label(RichText::new(title).size(15.5));
            if !desc.is_empty() {
                ui.label(RichText::new(desc).small().weak());
            }
        },
        control,
    );
}

/// Lays out a row with `left` content and a right-aligned `control`, keeping
/// top/bottom padding symmetrical and vertically centering the shorter side
/// against the full row height without ever overlapping.
fn balanced_row(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    estimated_height: f32,
    left: impl FnOnce(&mut Ui),
    control: impl FnOnce(&mut Ui),
) {
    let row_id = ui.make_persistent_id((id_salt, ui.next_auto_id()));
    let interact_h = ui.spacing().interact_size.y;
    let (cached_row_h, cached_left_h, cached_ctrl_h) = ui
        .data(|d| d.get_temp::<(f32, f32, f32)>(row_id))
        .unwrap_or((estimated_height, estimated_height, interact_h));
    let mut left_content_h = 0.0f32;
    let mut ctrl_content_h = 0.0f32;
    let row_w = ui.available_width();
    let row_size = Vec2::new(row_w, cached_row_h);
    let ctrl_pad = ((cached_row_h - cached_ctrl_h).max(0.0) * 0.5).floor();
    let left_pad = ((cached_row_h - cached_left_h).max(0.0) * 0.5).floor();
    ui.allocate_ui_with_layout(
        row_size,
        egui::Layout::right_to_left(egui::Align::Min),
        |ui| {
            let max_ctrl_rect = ui.available_rect_before_wrap();
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(max_ctrl_rect)
                    .layout(egui::Layout::top_down(egui::Align::RIGHT)),
                |ui| {
                    let prev_y = ui.spacing().item_spacing.y;
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if ctrl_pad > 0.0 {
                        ui.add_space(ctrl_pad);
                    }
                    let mut inner_max = ui.available_rect_before_wrap();
                    inner_max.max.y = inner_max.min.y;
                    let inner = ui.scope_builder(
                        egui::UiBuilder::new()
                            .max_rect(inner_max)
                            .layout(egui::Layout::right_to_left(egui::Align::Center)),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = prev_y;
                            control(ui);
                        },
                    );
                    ctrl_content_h = inner.response.rect.height();
                },
            );
            ui.add_space(M);
            let text_width = ui.available_width().max(0.0);
            ui.allocate_ui_with_layout(
                Vec2::new(text_width, 0.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_max_width(text_width);
                    let prev_y = ui.spacing().item_spacing.y;
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if left_pad > 0.0 {
                        ui.add_space(left_pad);
                    }
                    let inner = ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.y = prev_y;
                        ui.set_max_width(text_width);
                        left(ui);
                    });
                    left_content_h = inner.response.rect.height();
                },
            );
        },
    );
    let actual_row_h = left_content_h.max(ctrl_content_h).max(interact_h);
    if (actual_row_h - cached_row_h).abs() > 0.5
        || (left_content_h - cached_left_h).abs() > 0.5
        || (ctrl_content_h - cached_ctrl_h).abs() > 0.5
    {
        ui.data_mut(|d| d.insert_temp(row_id, (actual_row_h, left_content_h, ctrl_content_h)));
        ui.ctx().request_discard("setting row height changed");
        ui.ctx().request_repaint();
    }
}

fn animation_time(ui: &Ui, id: egui::Id) -> f32 {
    let frame = ui.ctx().cumulative_frame_nr();
    let key = id.with("sweet_ui_drawn");
    let last: Option<u64> = ui.ctx().data_mut(|d| {
        let last = d.get_temp(key);
        d.insert_temp(key, frame);
        last
    });
    if last.is_some_and(|last| last + 1 >= frame) {
        ui.style().animation_time
    } else {
        0.0
    }
}

fn chosen_fill(visuals: &egui::Visuals, surface: Color32) -> Color32 {
    let tint = if visuals.dark_mode { 0.38 } else { 0.28 };
    surface.lerp_to_gamma(visuals.selection.bg_fill, tint)
}

fn hover_fill(visuals: &egui::Visuals, surface: Color32) -> Color32 {
    surface.lerp_to_gamma(visuals.text_color(), 0.08)
}

/// A Windows 11 / Sweet IME style segmented control with a sliding tinted
/// thumb and bottom accent bar.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    options: &[(T, &str)],
) -> egui::Response {
    const PAD_X: f32 = L;
    const HEIGHT: f32 = 34.0;
    const INSET: f32 = (RADIUS_CONTROL - RADIUS_SMALL) as f32;
    const GAP: f32 = 2.0;
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galleys: Vec<_> = options
        .iter()
        .map(|(_, label)| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), Color32::PLACEHOLDER)
        })
        .collect();
    let widths: Vec<f32> = galleys.iter().map(|g| g.size().x + 2.0 * PAD_X).collect();
    let gaps = GAP * options.len().saturating_sub(1) as f32;
    let total = Vec2::new(widths.iter().sum::<f32>() + gaps + 2.0 * INSET, HEIGHT);
    let (rect, mut response) = ui.allocate_exact_size(total, Sense::hover());
    let visuals = ui.visuals().clone();
    let track = visuals.widgets.inactive.weak_bg_fill;
    let radius = RADIUS_CONTROL as f32;
    let inner_radius = RADIUS_SMALL as f32;
    let painter = ui.painter().clone();
    painter.rect(
        rect,
        radius,
        track,
        visuals.widgets.inactive.bg_stroke,
        StrokeKind::Inside,
    );

    let mut segments = Vec::with_capacity(options.len());
    let mut x = rect.left() + INSET;
    for width in &widths {
        segments.push(Rect::from_min_size(
            pos2(x, rect.top() + INSET),
            Vec2::new(*width, HEIGHT - 2.0 * INSET),
        ));
        x += width + GAP;
    }
    let mut hovered = None;
    for (i, ((option, _), segment)) in options.iter().zip(&segments).enumerate() {
        let r = ui.interact(*segment, response.id.with(i), Sense::click());
        if r.clicked() && *value != *option {
            *value = *option;
            response.mark_changed();
        }
        if r.hovered() {
            hovered = Some(i);
        }
    }
    let chosen = options.iter().position(|(option, _)| *option == *value);

    if let Some(i) = hovered.filter(|i| Some(*i) != chosen) {
        painter.rect_filled(segments[i], inner_radius, hover_fill(&visuals, track));
    }
    if let Some(i) = chosen {
        let time = animation_time(ui, response.id);
        let ctx = ui.ctx();
        let left = ctx.animate_value_with_time(response.id.with("left"), segments[i].left(), time);
        let right =
            ctx.animate_value_with_time(response.id.with("right"), segments[i].right(), time);
        let thumb = Rect::from_x_y_ranges(left..=right, segments[i].y_range());
        painter.rect_filled(thumb, inner_radius, chosen_fill(&visuals, track));
        let bar = Rect::from_center_size(
            pos2(thumb.center().x, thumb.bottom() - 3.0),
            Vec2::new(14.0, 3.0),
        );
        painter.rect_filled(bar, 1.5, visuals.selection.bg_fill);
    }
    for (i, (galley, segment)) in galleys.into_iter().zip(&segments).enumerate() {
        let ink = if Some(i) == chosen {
            visuals.strong_text_color()
        } else {
            visuals.text_color()
        };
        let pos = segment.center() - galley.size() / 2.0 - Vec2::new(0.0, 1.5);
        painter.galley(pos, galley, ink);
    }
    response
}

/// A primary (accent-filled) button matching Sweet IME's `primary_button`.
pub fn primary_button(ui: &Ui, text: &str) -> egui::Button<'static> {
    accent_button(ui, text).min_size(Vec2::new(120.0, 34.0))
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
