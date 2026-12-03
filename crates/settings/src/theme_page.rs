//! Sweet IME–style theme gallery: Sweet IME sync card + visual tile grid
//! showing a miniature keyboard preview for each built-in theme.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    Vec2, pos2, vec2,
};
use sweet_keyboard_config::ThemeChoice;
use sweet_keyboard_view::{Theme, theme};

use crate::ui_kit::{self, M, RADIUS_CARD, RADIUS_SMALL, XS};

const TILE: Vec2 = Vec2::new(168.0, 126.0);

fn tile_width(available: f32) -> f32 {
    let cols = ((available + M) / (TILE.x + M)).floor().max(1.0);
    ((available - M * (cols - 1.0)) / cols - 0.5)
        .floor()
        .max(TILE.x)
}

/// Draws the Theme settings page. Returns `true` when `choice` changed.
pub fn show(
    ui: &mut Ui,
    choice: &mut ThemeChoice,
    system_dark: bool,
    sweet_ime_theme_id: Option<&str>,
) -> bool {
    let mut changed = false;

    ui_kit::page_title(ui, "テーマ");
    ui.label(
        RichText::new("オンスクリーンキーボードの配色を選びます。変更はすぐに保存され、次にキーボードを表示したとき反映されます。")
            .small()
            .weak(),
    );
    ui.add_space(M);

    // Sweet IME sync card
    ui_kit::card_frame(ui).show(ui, |ui| {
        let total_w = ui.available_width();
        ui.set_width(total_w);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                vec2((total_w - 64.0).max(200.0), 0.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Sweet IME と自動同期").size(15.5).strong());
                        if *choice == ThemeChoice::SyncSweetIme {
                            let fill = ui_kit::accent_button_fill(ui.visuals().selection.bg_fill);
                            ui_kit::badge(ui, "同期中", fill, Color32::WHITE);
                        }
                    });
                    let desc = match sweet_ime_theme_id {
                        Some(id) => format!(
                            "~/.config/sweet-ime/config.txt のテーマ（現在: {id}）に自動で合わせます。ユーザーテーマ（custom）にも対応します。"
                        ),
                        None => "Sweet IME の設定ファイル（~/.config/sweet-ime/config.txt）が見つかりません。見つかるまではシステムのライト/ダークに合わせます。".into(),
                    };
                    ui.label(RichText::new(desc).small().weak());
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut synced = *choice == ThemeChoice::SyncSweetIme;
                if ui_kit::toggle(ui, &mut synced).changed() {
                    *choice = if synced {
                        ThemeChoice::SyncSweetIme
                    } else {
                        ThemeChoice::Fixed(0)
                    };
                    changed = true;
                }
            });
        });
    });

    ui.add_space(M);

    // Built-in theme gallery card
    ui_kit::card_frame(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("組み込みテーマ").size(15.5).strong());
        ui.label(
            RichText::new(
                "固定テーマを選ぶと Sweet IME 同期はオフになり、選んだ配色を常に使います。",
            )
            .small()
            .weak(),
        );
        ui.add_space(M);

        let w = tile_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(M, M);
            for (idx, &name) in theme::NAMES.iter().enumerate() {
                let t = Theme::by_index(idx, system_dark);
                let selected = *choice == ThemeChoice::Fixed(idx);
                let short_name = if idx == 0 { "Sweet (自動)" } else { name };
                if theme_tile(ui, w, short_name, &t, selected).clicked() && !selected {
                    *choice = ThemeChoice::Fixed(idx);
                    changed = true;
                }
            }
        });
    });

    changed
}

fn theme_tile(ui: &mut Ui, width: f32, label: &str, t: &Theme, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, TILE.y), Sense::click());
    let p = ui.painter();

    let border_color = if selected {
        t.accent
    } else if response.hovered() {
        ui.visuals().selection.bg_fill
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke.color
    };
    let border_w = if selected { 2.0 } else { 1.0 };

    // Outer card shell
    p.rect_filled(
        rect,
        CornerRadius::same(RADIUS_CARD),
        ui.visuals().faint_bg_color,
    );

    // Top mini-keyboard preview area
    let preview = Rect::from_min_max(
        pos2(rect.left() + 6.0, rect.top() + 6.0),
        pos2(rect.right() - 6.0, rect.bottom() - 32.0),
    );
    p.rect_filled(preview, CornerRadius::same(RADIUS_SMALL + 2), t.background);

    // Mini candidate bar
    let bar = Rect::from_min_size(
        pos2(preview.left() + 5.0, preview.top() + 5.0),
        vec2(preview.width() - 10.0, 12.0),
    );
    p.rect_filled(
        Rect::from_min_size(bar.min, vec2(bar.width() * 0.34, bar.height())),
        CornerRadius::same(3),
        t.focus,
    );
    p.text(
        pos2(bar.left() + 5.0, bar.center().y),
        Align2::LEFT_CENTER,
        "漢字",
        FontId::proportional(8.5),
        t.text,
    );
    p.text(
        pos2(bar.left() + bar.width() * 0.40, bar.center().y),
        Align2::LEFT_CENTER,
        "感じ",
        FontId::proportional(8.5),
        t.sub_text,
    );

    // Mini 3 key rows
    let rows_top = bar.bottom() + 5.0;
    let gap = 3.0;
    let row_h = ((preview.bottom() - 5.0 - rows_top) - gap * 2.0) / 3.0;
    let cols = 7;
    let key_w = (preview.width() - 10.0 - gap * (cols as f32 - 1.0)) / cols as f32;
    for r in 0..3 {
        let y = rows_top + r as f32 * (row_h + gap);
        for c in 0..cols {
            let x = preview.left() + 5.0 + c as f32 * (key_w + gap);
            let kr = Rect::from_min_size(pos2(x, y), vec2(key_w, row_h));
            let is_enter = r == 2 && c == cols - 1;
            let is_special = (r == 2 && c == 0) || (r == 1 && c == cols - 1);
            let fill = if is_enter {
                t.accent
            } else if is_special {
                t.special_key
            } else {
                t.key
            };
            if let Some(sh) = t.shadow {
                p.rect_filled(kr.translate(vec2(0.0, 1.0)), CornerRadius::same(3), sh);
            }
            p.rect_filled(kr, CornerRadius::same(3), fill);
        }
    }

    // Label at bottom
    p.text(
        pos2(rect.left() + 10.0, rect.bottom() - 16.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.0),
        ui.visuals().text_color(),
    );

    // Selected indicator dot
    if selected {
        p.circle_filled(
            pos2(rect.right() - 14.0, rect.bottom() - 16.0),
            4.5,
            t.accent,
        );
    }

    p.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_CARD),
        Stroke::new(border_w, border_color),
        StrokeKind::Inside,
    );
    let _ = XS;
    response
}
