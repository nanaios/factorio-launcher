//! 最初の画面。プロファイルのタイルだけを並べ、押すとそのプロファイルの画面を開く。
//!
//! プロファイルへの操作は、タイルの右クリックのメニューに置く。

use eframe::egui::{Align, Layout, Rect, Response, ScrollArea, Ui, vec2};
use factorio_launcher_core::{APP_NAME, LaunchTarget, PlayEntry, Profile, format};

use super::{
    BOTTOM_BUTTON_HEIGHT, Dialog, LauncherApp, bottom_panel, center_panel, fill_with_stripes,
    top_panel,
};
use crate::{
    icons::Icon,
    skin::Backdrop,
    widgets::{self, FButton, ProfileTile, deep_panel, menu_gap, menu_item},
};

/// ダブルクリックの 1 回目と 2 回目の間の、長めに見た時間。
const DOUBLE_CLICK_SECONDS: f64 = 0.4;

/// タイルで行った操作。描画が終わってから反映する。
enum TileAction {
    Open,
    Play,
    PlayMainMenu,
    Settings,
    Duplicate,
    Delete,
}

impl LauncherApp {
    pub(super) fn home_screen(&mut self, ui: &mut Ui) {
        top_panel(ui, |ui| self.home_title_bar(ui));
        if self.active_install().is_none() {
            bottom_panel(ui, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.missing_factorio(ui);
                    self.status_rect = fill_with_stripes(ui);
                });
            });
        } else {
            // 下の行がないので、知らせは左下の隅に重ねる
            let size = vec2(420.0, BOTTOM_BUTTON_HEIGHT);
            let corner = ui.ctx().content_rect().left_bottom() + vec2(20.0, -20.0 - size.y);
            self.status_rect = Rect::from_min_size(corner, size);
        }
        let action = center_panel(ui, |ui| self.tiles(ui));

        if let Some((profile, action)) = action {
            self.run_tile_action(profile, action);
        }
    }

    fn home_title_bar(&mut self, ui: &mut Ui) {
        let title = |ui: &mut Ui| widgets::title(ui, APP_NAME);
        widgets::title_bar(ui, true, title, |ui| {
            if ui.add(FButton::icon(Icon::Gear, "設定")).clicked() {
                self.open_settings_dialog();
            }
            if let Some(update) = &self.app_update {
                let label = format!("新しいバージョン {}", update.version);
                if ui.add(FButton::confirm(label)).clicked() {
                    self.open_url(update.url.clone());
                }
            }
        });
    }

    fn tiles(&mut self, ui: &mut Ui) -> Option<(Profile, TileAction)> {
        let can_play = self.can_play();
        let mut action = None;
        let mut create = false;
        deep_panel(ui, Backdrop::Frame, 12, |ui| {
            ui.set_min_size(ui.available_size());
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    for profile in &self.profiles {
                        let tile = ProfileTile {
                            name: profile.name(),
                            playing: self.is_running(&profile.id),
                            can_play,
                        };
                        let (tile, play) = tile.show(ui, |ui, rect| {
                            self.images.paint_profile_icon(ui, rect, profile);
                        });
                        let mut chosen = self.tile_menu(&tile, profile);
                        if play {
                            chosen = Some(TileAction::Play);
                        } else if tile.clicked() {
                            chosen = Some(TileAction::Open);
                        }
                        if let Some(chosen) = chosen {
                            action = Some((profile.clone(), chosen));
                        }
                        if let Some(ts) = profile.meta.last_played_at {
                            let played = format::relative_time(ts);
                            tile.on_hover_text(format!("最後のプレイ　{played}"));
                        }
                    }
                    create = widgets::add_tile(ui, "新規プロファイル").clicked();
                });
            });
        });
        if create {
            self.dialog = Some(Dialog::create());
        }
        action
    }

    fn tile_menu(&self, tile: &Response, profile: &Profile) -> Option<TileAction> {
        let can_play = self.can_play();
        let standard = profile.is_standard();
        // 遊んでいる間は、書き込み途中のセーブをコピーしたり消したりしないようにする
        let idle = !self.is_running(&profile.id);
        let mut action = None;
        widgets::context_menu(tile, |ui| {
            let mut item = |ui: &mut Ui, enabled, label, chosen| {
                if menu_item(ui, enabled, label) {
                    action = Some(chosen);
                }
            };
            item(ui, can_play, "プレイ", TileAction::Play);
            let main_menu = TileAction::PlayMainMenu;
            item(ui, can_play, "メインメニューから始める", main_menu);
            menu_gap(ui);
            item(ui, true, "設定", TileAction::Settings);
            let can_duplicate = idle && (!standard || self.can_import());
            item(ui, can_duplicate, "複製", TileAction::Duplicate);
            if !standard {
                menu_gap(ui);
                item(ui, idle, "削除", TileAction::Delete);
            }
        });
        action
    }

    fn run_tile_action(&mut self, profile: Profile, action: TileAction) {
        match action {
            TileAction::Open => {
                self.open_profile(profile.id);
                // ダブルクリックの 2 回目で、開いた画面のものを押してしまわないようにする
                self.ignore_clicks_until = self.ctx.input(|i| i.time) + DOUBLE_CLICK_SECONDS;
            }
            TileAction::Play => self.play_latest(profile),
            TileAction::PlayMainMenu => self.play(profile, LaunchTarget::MainMenu, false),
            TileAction::Settings => {
                self.dialog = Some(Dialog::profile_settings(&profile));
            }
            // いつもの Factorio のフォルダには関係のないものも入っているので、要るものを選んでもらう
            TileAction::Duplicate if profile.is_standard() => self.open_import_dialog(None),
            TileAction::Duplicate => self.dialog = Some(Dialog::duplicate(profile)),
            TileAction::Delete => self.dialog = Some(Dialog::Delete { profile }),
        }
    }

    /// 最後に遊んだセーブかサーバーから始める。どちらもなければメインメニューから。
    /// トレイのメニューから遊ぶときも、これを使う。
    pub(super) fn play_latest(&mut self, profile: Profile) {
        match profile.play_entries() {
            Ok(entries) => {
                let latest = entries.first();
                let target = latest.map_or(LaunchTarget::MainMenu, PlayEntry::target);
                self.play(profile, target, false);
            }
            Err(e) => self.show_error(e.to_string()),
        }
    }
}
