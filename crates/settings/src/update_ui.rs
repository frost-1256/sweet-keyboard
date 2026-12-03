//! Update banner (shown above every page when a newer version is available)
//! and the アップデート section on the 情報 page, ported directly from Sweet IME.

use eframe::egui::{self, RichText};
use sweet_keyboard_config::UpdateChannel;

use crate::ui_kit::{self, S, XS};
use crate::update::{self, Release, State, Updater};

const INSTALLED_MSG: &str = "更新しました。設定アプリは開き直すと新しいバージョンになります。";

fn actions(ui: &mut egui::Ui, u: &mut Updater, r: &Release) {
    let manual = update::linux_install_prefix().err();
    ui.horizontal(|ui| {
        if manual.is_none()
            && r.installer.is_some()
            && ui.add(ui_kit::primary_button(ui, "更新する")).clicked()
        {
            u.install(ui.ctx());
        }
        if !r.page.is_empty() {
            ui.hyperlink_to("リリースノート", &r.page);
        }
    });
    if let Some(reason) = manual {
        ui.add_space(XS);
        ui.label(RichText::new(reason).small().weak());
    } else if r.installer.is_none() {
        ui.add_space(XS);
        ui.label(
            RichText::new("このリリースには、この環境用のインストーラーがありません。")
                .small()
                .weak(),
        );
    }
}

fn downloading(ui: &mut egui::Ui, u: &Updater, r: &Release) {
    ui.label(format!(
        "バージョン {} をダウンロードしています…",
        r.version
    ));
    ui.add_space(XS);
    match u.progress() {
        Some(p) => {
            let p = p.clamp(0.0, 1.0);
            ui.horizontal(|ui| {
                let pct = format!("{:.0}%", (p * 100.0).round());
                let bar_w = (ui.available_width() - 48.0).max(80.0);
                ui.add(egui::ProgressBar::new(p).desired_width(bar_w));
                ui.label(pct);
            });
        }
        None => {
            ui.spinner();
        }
    }
}

/// Banner shown above every settings page while an update is available,
/// downloading, or freshly installed.
pub fn banner(ui: &mut egui::Ui, u: &mut Updater) {
    if matches!(u.state, State::Installed) {
        ui_kit::card_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(INSTALLED_MSG);
        });
        ui.add_space(XS);
        return;
    }
    let rel = match &u.state {
        State::Available(r) | State::Downloading(r) => r.clone(),
        _ => return,
    };
    ui_kit::card_frame(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if matches!(u.state, State::Downloading(_)) {
            downloading(ui, u, &rel);
        } else {
            ui.label(
                RichText::new(format!("新しいバージョン {} があります", rel.version))
                    .size(15.5)
                    .strong(),
            );
            ui.label(
                RichText::new(format!("いまのバージョン: {}", update::current()))
                    .small()
                    .weak(),
            );
            actions(ui, u, &rel);
        }
    });
    ui.add_space(XS);
}

/// The アップデート section of the 情報 page, matching Sweet IME's exact cards
/// and segmented channel selector. Returns `true` if `auto_check` or `channel` changed.
pub fn section(
    ui: &mut egui::Ui,
    u: &mut Updater,
    auto_check: &mut bool,
    channel: &mut UpdateChannel,
) -> bool {
    const DESC: &str = "設定アプリを開いたときに GitHub Releases で新しいバージョンを確認します。";
    let mut changed = false;

    ui_kit::card(ui, "アップデートを自動で確認", DESC, |ui| {
        if ui_kit::toggle(ui, auto_check).changed() {
            changed = true;
        }
    });
    ui.add_space(S);

    ui_kit::card(
        ui,
        "受け取るバージョン",
        "ベータ版を選ぶと、正式版より前に公開するベータ版も知らせます。アルファ版を選ぶと、さらに早い試験版も知らせます。早い版ほど不具合が残っていることがあります。",
        |ui| {
            let options = UpdateChannel::ALL.map(|c| (c, c.label()));
            ui.add_enabled_ui(!matches!(u.state, State::Downloading(_)), |ui| {
                if ui_kit::segmented(ui, channel, &options).changed() {
                    u.set_channel(*channel, ui.ctx());
                    changed = true;
                }
            });
        },
    );
    ui.add_space(S);

    ui_kit::card_frame(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new("アップデート").size(15.5));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(!u.busy(), egui::Button::new("今すぐ確認"))
                    .clicked()
                {
                    u.check(ui.ctx());
                }
            });
        });
        match &u.state {
            State::Idle => {
                ui.label(RichText::new(format!("いまのバージョン: {}", update::current())).weak());
            }
            State::Checking => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("確認しています…");
                });
            }
            State::UpToDate => {
                ui.label(format!("最新のバージョン({})です。", update::current()));
            }
            State::Available(r) => {
                let r = r.clone();
                ui.label(format!(
                    "バージョン {} が公開されています(いまは {})。",
                    r.version,
                    update::current()
                ));
                if !r.notes.is_empty() {
                    ui.add_space(XS);
                    egui::ScrollArea::vertical()
                        .id_salt("release-notes")
                        .min_scrolled_height(160.0)
                        .max_height(220.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new(&r.notes).small().weak());
                        });
                }
                actions(ui, u, &r);
            }
            State::Downloading(r) => {
                let r = r.clone();
                downloading(ui, u, &r);
            }
            State::Installed => {
                ui.label(INSTALLED_MSG);
            }
            State::Failed(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
        }
    });

    changed
}
