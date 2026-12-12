//! 「セーブ」タブ。左に一覧、右に選んだセーブの詳細と操作を並べる。

use std::path::PathBuf;

use eframe::egui::{Align, Label, Layout, Rect, RichText, ScrollArea, Sense, TextStyle, Ui, vec2};
use factorio_launcher_core::{
    LaunchTarget, Profile, SaveFile, SaveHeader, format, mods::ProfileMods, saves,
};

use super::{Dialog, LauncherApp};
use crate::{
    images::Loaded,
    skin::Backdrop,
    theme::{self, color},
    widgets::{self, FButton, deep_panel, list_row, weak},
};

const ROW_HEIGHT: f32 = 58.0;
/// 右の詳細の幅。ウィンドウの幅に合わせてこの範囲で変える。
const DETAIL_WIDTH: std::ops::RangeInclusive<f32> = 284.0..=340.0;
/// 詳細の、画面写真の下に並ぶ文字とボタンの高さ。
const DETAIL_BELOW_IMAGE: f32 = 196.0;
/// 一覧と詳細の間。くぼみの縁が外側に 4 出る。
const GAP: f32 = 12.0;

/// 一覧に並べるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shelf {
    Saves,
    Backups,
}

/// セーブタブの状態。
pub(super) struct SavesView {
    shelf: Shelf,
    /// 選んだセーブのパス。ないか消えていれば先頭のものを使う
    selected: Option<PathBuf>,
    backups: Result<Vec<SaveFile>, String>,
}

impl Default for SavesView {
    fn default() -> Self {
        Self {
            shelf: Shelf::Saves,
            selected: None,
            backups: Ok(Vec::new()),
        }
    }
}

impl SavesView {
    pub fn reload(&mut self, profile: Option<&Profile>) {
        self.backups = match profile {
            Some(profile) => saves::list_backups(profile).map_err(|e| e.to_string()),
            None => Ok(Vec::new()),
        };
    }
}

/// 詳細のボタンで行った操作。
enum Action {
    Play,
    BackUp,
    Restore,
    CopyTo,
    NewProfile,
    MatchMods,
    Delete,
}

impl LauncherApp {
    pub(super) fn saves_tab(&mut self, ui: &mut Ui, profile: &Profile) {
        let mut reload = false;
        let mut open = false;
        let mut import = false;
        ui.horizontal(|ui| {
            let save_count = self.saves.as_ref().map_or(0, Vec::len);
            let backup_count = self.saves_view.backups.as_ref().map_or(0, Vec::len);
            for (shelf, label) in [
                (Shelf::Saves, format!("セーブ（{save_count}）")),
                (Shelf::Backups, format!("バックアップ（{backup_count}）")),
            ] {
                let selected = self.saves_view.shelf == shelf;
                if ui.add(FButton::new(label).selected(selected)).clicked() {
                    self.saves_view.shelf = shelf;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                open = ui.add(FButton::new("フォルダ")).clicked();
                reload = ui.add(FButton::new("再読み込み")).clicked();
                if self.main.is_some() {
                    import = ui
                        .add(FButton::new("取り込む"))
                        .on_hover_text("ランチャーを使わずに遊んでいたときのセーブをコピーします")
                        .clicked();
                }
            });
        });
        ui.add_space(8.0);

        let shelf = self.saves_view.shelf;
        let list = match shelf {
            Shelf::Saves => self.saves.clone(),
            Shelf::Backups => self.saves_view.backups.clone(),
        };
        match list {
            Err(e) => {
                ui.colored_label(color::ERROR, e);
            }
            Ok(list) if list.is_empty() => {
                ui.label(weak(match shelf {
                    Shelf::Saves => {
                        "セーブはまだありません。このプロファイルで遊ぶと、ここにセーブが並びます。"
                    }
                    Shelf::Backups => {
                        "バックアップはまだありません。セーブを選んで「バックアップ」を押すと作れます。"
                    }
                }));
            }
            Ok(list) => {
                let action = self.save_shelf(ui, profile, &list);
                if let Some((action, save)) = action {
                    self.run_save_action(profile, &save, action);
                }
            }
        }

        if open {
            let dir = match shelf {
                Shelf::Saves => profile.saves_dir(),
                Shelf::Backups => profile.backups_dir(),
            };
            // バックアップのフォルダは、作るまでない
            let _ = std::fs::create_dir_all(&dir);
            self.open(&dir);
        }
        if reload {
            self.reload_saves();
        }
        if import {
            self.open_import_dialog(Some(profile.clone()));
        }
    }

    /// 一覧と詳細。詳細で押されたボタンと、その対象を返す。
    fn save_shelf(
        &mut self,
        ui: &mut Ui,
        profile: &Profile,
        list: &[SaveFile],
    ) -> Option<(Action, SaveFile)> {
        let selected = list
            .iter()
            .find(|s| Some(&s.path) == self.saves_view.selected.as_ref())
            .unwrap_or(&list[0])
            .clone();
        // くぼみの縁が下の面の余白に収まるよう、高さを少し残す
        let height = (ui.available_height() - 4.0).max(60.0);
        let detail_width =
            (ui.available_width() * 0.5).clamp(*DETAIL_WIDTH.start(), *DETAIL_WIDTH.end());
        let size = vec2(ui.available_width(), height);
        let [mut left, mut right] = widgets::split(ui, size, detail_width, GAP);
        deep_panel(&mut left, Backdrop::Shallow, 0, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical()
                .max_height(height)
                .auto_shrink(false)
                .show_rows(ui, ROW_HEIGHT, list.len(), |ui, rows| {
                    for save in &list[rows] {
                        if self.save_row(ui, save, save.path == selected.path) {
                            self.saves_view.selected = Some(save.path.clone());
                        }
                    }
                });
        });
        self.save_details(&mut right, profile, &selected)
            .map(|action| (action, selected))
    }

    /// 1 行。押されたら `true`。
    fn save_row(&mut self, ui: &mut Ui, save: &SaveFile, selected: bool) -> bool {
        let row = list_row(ui, ROW_HEIGHT, selected, &save.name);
        let image = Rect::from_min_size(
            row.rect.min + vec2(8.0, 6.0),
            vec2((ROW_HEIGHT - 12.0) * 16.0 / 9.0, ROW_HEIGHT - 12.0),
        );
        let loaded = self.images.save(save);
        match loaded.as_ref().and_then(|l| l.texture.as_ref()) {
            Some(texture) => widgets::paint_image_cover(ui, texture, image),
            None => widgets::paint_image_placeholder(ui, image, ""),
        }
        let left = image.right() - row.rect.left() + 10.0;
        row.text(
            ui,
            save.name.as_str(),
            theme::heading2_style(),
            vec2(left, 8.0),
            0.0,
        );
        let time = save
            .modified
            .map(format::local_datetime)
            .unwrap_or_default();
        let detail = RichText::new(format!("{time}　·　{}", format::file_size(save.size)))
            .color(row.weak_color());
        row.text(ui, detail, TextStyle::Small, vec2(left, 31.0), 0.0);
        row.response.clicked()
    }

    fn save_details(&mut self, ui: &mut Ui, profile: &Profile, save: &SaveFile) -> Option<Action> {
        let loaded = self.images.save(save);
        let width = ui.available_width();
        // ウィンドウが低いときは写真を縮めて、文字とボタンが重ならないようにする
        let image_height = (width * 9.0 / 16.0)
            .min(ui.available_height() - DETAIL_BELOW_IMAGE)
            .max(40.0);
        let (rect, _) = ui.allocate_exact_size(vec2(width, image_height), Sense::hover());
        match &loaded {
            Some(Loaded {
                texture: Some(texture),
                ..
            }) => widgets::paint_image_cover(ui, texture, rect),
            Some(_) => widgets::paint_image_placeholder(ui, rect, "画面写真なし"),
            None => widgets::paint_image_placeholder(ui, rect, "読み込み中"),
        }
        ui.add_space(4.0);
        ui.add(
            Label::new(
                RichText::new(&save.name)
                    .text_style(theme::heading2_style())
                    .color(color::HEADING),
            )
            .truncate(),
        );
        let header = loaded.as_ref().and_then(|l| l.header.as_deref());
        if let Some(header) = header {
            self.save_mods_summary(ui, header);
        } else if loaded.is_some() {
            ui.label(weak("使っている Mod を読み取れませんでした").small());
        }

        let mut action = None;
        // 2 つずつ並べる
        let button_width = (width - ui.spacing().item_spacing.x) / 2.0;
        let mut button = |ui: &mut Ui, enabled: bool, button: FButton, hint: &str, a: Action| {
            let button = button.min_size(vec2(button_width, 28.0));
            let response = ui.add_enabled(enabled, button);
            let response = if hint.is_empty() {
                response
            } else {
                response.on_hover_text(hint)
            };
            if response.clicked() {
                action = Some(a);
            }
        };
        // ボタンは下にそろえる
        let running = self.is_running(&profile.id);
        let can_play = self.game.is_none() && self.active_install().is_some();
        let has_header = header.is_some() && self.active_install().is_some();
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.set_width(width);
            ui.add_space(2.0);
            if self.saves_view.shelf == Shelf::Backups {
                ui.horizontal(|ui| {
                    button(
                        ui,
                        true,
                        FButton::confirm("復元"),
                        "セーブの一覧に戻します。今のセーブは上書きしません",
                        Action::Restore,
                    );
                    button(ui, true, FButton::danger("削除"), "", Action::Delete);
                });
                return;
            }
            ui.horizontal(|ui| {
                button(
                    ui,
                    has_header,
                    FButton::new("新規プロファイル"),
                    "このセーブと同じ Mod を入れた、新しいプロファイルを作ります",
                    Action::NewProfile,
                );
                button(ui, !running, FButton::danger("削除"), "", Action::Delete);
            });
            ui.horizontal(|ui| {
                button(
                    ui,
                    has_header && !running,
                    FButton::new("Mod を合わせる"),
                    "このプロファイルの Mod を、セーブが使っているものに合わせます",
                    Action::MatchMods,
                );
                button(
                    ui,
                    self.profiles.len() > 1,
                    FButton::new("コピー"),
                    "ほかのプロファイルにコピーします",
                    Action::CopyTo,
                );
            });
            ui.horizontal(|ui| {
                button(ui, can_play, FButton::confirm("プレイ"), "", Action::Play);
                button(ui, true, FButton::new("バックアップ"), "", Action::BackUp);
            });
        });
        action
    }

    /// セーブの Factorio のバージョンと、使っている Mod がプロファイルにそろっているか。
    fn save_mods_summary(&self, ui: &mut Ui, header: &SaveHeader) {
        let count = header.mod_count();
        let mods = if count == 0 {
            "Mod なし".to_owned()
        } else {
            format!("Mod {count} 個")
        };
        let summary = ui.label(weak(format!("Factorio {}　·　{mods}", header.version)));
        let Ok(profile_mods) = &self.mods else {
            return;
        };
        let differences = mod_differences(header, profile_mods);
        if count > 0 {
            let list: Vec<String> = header
                .mods
                .iter()
                .map(|(name, version)| format!("{name} {version}"))
                .collect();
            summary.on_hover_text(list.join("\n"));
        }
        if differences.is_empty() {
            if count > 0 {
                ui.label(
                    RichText::new("Mod はそろっています")
                        .small()
                        .color(color::SUCCESS),
                );
            }
            return;
        }
        ui.label(
            RichText::new(format!("今の Mod と {} 個違います", differences.len()))
                .small()
                .color(color::WARNING),
        )
        .on_hover_text(differences.join("\n"));
    }

    fn run_save_action(&mut self, profile: &Profile, save: &SaveFile, action: Action) {
        let done = |app: &mut Self, result: factorio_launcher_core::Result<PathBuf>, text: &str| {
            match result {
                Ok(_) => app.notice = Some(text.to_owned()),
                Err(e) => app.show_error(e.to_string()),
            }
            app.reload_saves();
        };
        match action {
            Action::Play => {
                let target = LaunchTarget::Save(save.path.clone());
                self.play(profile.clone(), target, false);
            }
            Action::BackUp => {
                let result = saves::back_up(profile, save);
                done(self, result, "バックアップしました");
            }
            Action::Restore => {
                let result = saves::restore(profile, save);
                done(self, result, "セーブの一覧に戻しました");
            }
            Action::CopyTo => {
                self.dialog = Some(Dialog::copy_save(save.clone(), &profile.id, &self.profiles));
            }
            Action::NewProfile => {
                self.dialog = Some(Dialog::from_save(save));
            }
            Action::MatchMods => {
                self.match_mods_to_save(profile.clone(), save.path.clone());
            }
            Action::Delete => {
                self.dialog = Some(Dialog::DeleteSave { save: save.clone() });
            }
        }
    }
}

/// セーブが使っている Mod と、プロファイルで有効な Mod の違い。
///
/// 別のメジャーバージョンの Factorio のセーブなら、Mod のバージョンは違って当たり前なので比べない。
fn mod_differences(header: &SaveHeader, mods: &ProfileMods) -> Vec<String> {
    let same_major = mods
        .factorio()
        .is_none_or(|v| v.major_minor() == header.version.major_minor());
    let mut differences = Vec::new();
    for (name, version) in &header.mods {
        let is_builtin = name == "base"
            || factorio_launcher_core::factorio::EXPANSION_MODS.contains(&name.as_str());
        match mods.version_of(name) {
            None => differences.push(format!("{name} {version} が入っていません")),
            Some(_) if !mods.is_enabled(name) => {
                differences.push(format!("{name} が無効です"));
            }
            Some(installed) if same_major && !is_builtin && installed != *version => {
                differences.push(format!("{name} は {version} → {installed}"));
            }
            Some(_) => {}
        }
    }
    for m in mods.mods().iter().filter(|m| m.enabled) {
        if !header.mods.iter().any(|(name, _)| *name == m.info.name) {
            differences.push(format!("{} はセーブで使っていません", m.info.name));
        }
    }
    differences
}
