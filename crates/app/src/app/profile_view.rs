//! プロファイルの画面。「セーブとサーバー」と「Mod」のタブと、下の行の「プレイ」。

use eframe::egui::{Align, Label, Layout, Rect, RichText, Sense, Ui, vec2};
use factorio_launcher_core::{LaunchTarget, PlayEntry, Profile};

use super::{
    BOTTOM_BUTTON_HEIGHT, Dialog, LauncherApp, Tab, back_button, bottom_panel, center_panel,
    fill_with_stripes, mods_tab::ModsAction, saves_tab::SavesAction, top_panel,
};
use crate::{
    icons::Icon,
    skin::Backdrop,
    theme::color,
    widgets::{self, FButton, TabbedPane, deep_panel, menu_item},
};

impl LauncherApp {
    /// 描いた面の場所を返す（zip を落とせる場所を示すのに使う）。
    pub(super) fn profile_screen(&mut self, ui: &mut Ui, profile: &Profile) -> Rect {
        top_panel(ui, |ui| self.profile_title_bar(ui, profile));
        bottom_panel(ui, |ui| self.play_bar(ui, profile));
        center_panel(ui, |ui| {
            deep_panel(ui, Backdrop::Frame, 0, |ui| {
                ui.set_min_size(ui.available_size());
                ui.add_space(8.0);
                self.tabs(ui, profile);
            })
            .response
            .rect
        })
    }

    fn profile_title_bar(&mut self, ui: &mut Ui, profile: &Profile) {
        let title = |ui: &mut Ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
            widgets::paint_profile_icon(ui, rect, &profile.id, profile.name());
            ui.scope(|ui| {
                // 長い名前でも、設定のボタンを押し出さない
                ui.set_max_width(ui.available_width() - 80.0);
                widgets::title(ui, profile.name());
            });
        };
        widgets::title_bar(ui, true, title, |ui| {
            let settings = FButton::icon(Icon::Gear, "プロファイルの設定");
            if ui.add(settings).clicked() {
                let id = profile.id.clone();
                self.dialog = Some(Dialog::ProfileSettings { id });
            }
        });
    }

    fn tabs(&mut self, ui: &mut Ui, profile: &Profile) {
        let mut tab = self.tab;
        let mut saves_action: Option<SavesAction> = None;
        let mut mods_action: Option<ModsAction> = None;
        let mut pane = TabbedPane::begin(ui);
        let tabs = [(Tab::Saves, "セーブとサーバー"), (Tab::Mods, "Mod")];
        let changed = pane.tabs(ui, &mut tab, &tabs, |ui| {
            // 一覧の空いたところの右クリックと同じメニュー
            let more = ui.add(FButton::icon(Icon::More, "メニュー"));
            widgets::menu(&more, |ui| match self.tab {
                Tab::Saves => saves_action = self.saves_menu(ui, profile),
                Tab::Mods => mods_action = self.mods_menu(ui, profile),
            });
        });
        self.tab = tab;
        // 外でファイルが変わっていることがあるので、タブを開くたびに読み直す
        if changed {
            match tab {
                Tab::Saves => self.reload_saves(),
                Tab::Mods => self.reload_mods(),
            }
        }
        pane.content(ui, |ui| match tab {
            Tab::Saves => self.saves_tab(ui, profile),
            Tab::Mods => self.mods_tab(ui, profile),
        });
        if let Some(action) = saves_action {
            self.run_saves_action(profile, action);
        }
        if let Some(action) = mods_action {
            self.run_mods_action(profile, action);
        }
    }

    /// 下の行。Factorio のダイアログと同じく、左に「戻る」、右に決定（プレイ）のボタンを置く。
    fn play_bar(&mut self, ui: &mut Ui, profile: &Profile) {
        let ready = self.can_play();
        let entry = self.play_entry().cloned();
        let mut target = None;
        let mut back = false;
        ui.horizontal(|ui| {
            back = back_button(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if self.game.is_some() {
                    "プレイ中"
                } else {
                    "プレイ"
                };
                let play = FButton::confirm(label)
                    .forward()
                    .large()
                    .min_size(vec2(220.0, BOTTOM_BUTTON_HEIGHT));
                let play = ui.add_enabled(ready, play);
                if play.clicked() {
                    let entry = entry.as_ref();
                    target = Some(entry.map_or(LaunchTarget::MainMenu, PlayEntry::target));
                }
                widgets::context_menu(&play, |ui| {
                    if menu_item(ui, true, "メインメニューから始める") {
                        target = Some(LaunchTarget::MainMenu);
                    }
                });

                if self.active_install().is_none() {
                    self.missing_factorio(ui);
                } else if let Some(game) = &self.game {
                    if game.profile_id != profile.id {
                        ui.label(RichText::new(&game.profile_name).color(color::SUCCESS));
                    }
                } else if let Some(entry) = &entry
                    // セーブのタブでは、一覧で選ばれているものを見れば分かる
                    && self.tab != Tab::Saves
                {
                    ui.scope(|ui| {
                        ui.set_max_width((ui.available_width() - 60.0).min(300.0));
                        ui.add(Label::new(entry.name()).truncate());
                    });
                }
                self.status_rect = fill_with_stripes(ui);
            });
        });

        if back {
            self.close_profile();
        } else if let Some(target) = target {
            self.play(profile.clone(), target, false);
        }
    }
}
