//! 「セーブとサーバー」タブ。左に一覧、右に選んだものの詳細と操作を並べる。
//!
//! 外部サーバーもセーブと同じ一覧に、最後に遊んだ順で並べる。バックアップだけは別の一覧にする。

use std::path::PathBuf;

use eframe::egui::{Align, Label, Layout, Rect, RichText, ScrollArea, Sense, TextStyle, Ui, vec2};
use factorio_launcher_core::{
    PlayEntry, Profile, SaveFile, SaveHeader, Server, format, mods::ProfileMods, saves,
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
/// セーブの詳細の、画面写真の下に並ぶ文字とボタンの高さ。
const SAVE_BELOW_IMAGE: f32 = 196.0;
/// サーバーの詳細の、目印の下に並ぶ文字とボタンの高さ。
const SERVER_BELOW_IMAGE: f32 = 264.0;
/// 一覧の下のボタンの行と、その上の間。
const LIST_BUTTONS: f32 = 28.0 + 12.0;
/// 一覧と詳細の間。くぼみの縁が外側に 4 出る。
const GAP: f32 = 12.0;

/// 一覧に並べるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shelf {
    /// セーブとサーバー
    Entries,
    Backups,
}

/// 一覧の中の 1 つを指すもの。
#[derive(Clone, Debug, PartialEq, Eq)]
enum EntryKey {
    Save(PathBuf),
    Server(String),
}

impl EntryKey {
    fn of(entry: &PlayEntry) -> Self {
        match entry {
            PlayEntry::Save(save) => Self::Save(save.path.clone()),
            PlayEntry::Server(server) => Self::Server(server.address.clone()),
        }
    }
}

/// タブの状態。
pub(super) struct SavesView {
    shelf: Shelf,
    /// 選んだもの。ないか消えていれば先頭のものを使う
    selected: Option<EntryKey>,
    backups: Result<Vec<PlayEntry>, String>,
}

impl Default for SavesView {
    fn default() -> Self {
        Self {
            shelf: Shelf::Entries,
            selected: None,
            backups: Ok(Vec::new()),
        }
    }
}

impl SavesView {
    pub fn reload(&mut self, profile: Option<&Profile>) {
        self.backups = match profile {
            Some(profile) => saves::list_backups(profile)
                .map(|list| list.into_iter().map(PlayEntry::Save).collect())
                .map_err(|e| e.to_string()),
            None => Ok(Vec::new()),
        };
    }

    /// 登録したり変えたりしたサーバーを選ぶ。
    pub fn select_server(&mut self, address: String) {
        self.shelf = Shelf::Entries;
        self.selected = Some(EntryKey::Server(address));
    }
}

/// セーブの詳細のボタンで行った操作。
enum SaveAction {
    Play,
    BackUp,
    Restore,
    CopyTo,
    NewProfile,
    MatchMods,
    Delete,
}

/// サーバーの詳細のボタンで行った操作。
enum ServerAction {
    Play,
    Edit,
    CopyTo,
    NewProfile,
    Delete,
}

impl LauncherApp {
    pub(super) fn saves_tab(&mut self, ui: &mut Ui, profile: &Profile) {
        let mut reload = false;
        let mut open = false;
        ui.horizontal(|ui| {
            let entry_count = self.entries.as_ref().map_or(0, Vec::len);
            let backup_count = self.saves_view.backups.as_ref().map_or(0, Vec::len);
            for (shelf, label) in [
                (Shelf::Entries, format!("一覧（{entry_count}）")),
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
            });
        });
        ui.add_space(8.0);

        let shelf = self.saves_view.shelf;
        let list = match shelf {
            Shelf::Entries => self.entries.clone(),
            Shelf::Backups => self.saves_view.backups.clone(),
        };
        match list {
            Err(e) => {
                ui.colored_label(color::ERROR, e);
            }
            Ok(list) => self.shelf(ui, profile, &list),
        }

        if open {
            let dir = match shelf {
                Shelf::Entries => profile.saves_dir(),
                Shelf::Backups => profile.backups_dir(),
            };
            // バックアップのフォルダは、作るまでない
            let _ = std::fs::create_dir_all(&dir);
            self.open(&dir);
        }
        if reload {
            self.reload_saves();
        }
    }

    /// 一覧と、選んだものの詳細。
    fn shelf(&mut self, ui: &mut Ui, profile: &Profile, list: &[PlayEntry]) {
        let selected = list
            .iter()
            .find(|e| Some(EntryKey::of(e)) == self.saves_view.selected)
            .or(list.first())
            .cloned();
        // くぼみの縁が下の面の余白に収まるよう、高さを少し残す
        let height = (ui.available_height() - 4.0).max(60.0);
        let detail_width =
            (ui.available_width() * 0.5).clamp(*DETAIL_WIDTH.start(), *DETAIL_WIDTH.end());
        let size = vec2(ui.available_width(), height);
        let [mut left, mut right] = widgets::split(ui, size, detail_width, GAP);

        let has_buttons = self.saves_view.shelf == Shelf::Entries;
        let list_height = if has_buttons {
            (height - LIST_BUTTONS).max(60.0)
        } else {
            height
        };
        deep_panel(&mut left, Backdrop::Shallow, 0, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical()
                .max_height(list_height)
                .auto_shrink(false)
                .show_rows(ui, ROW_HEIGHT, list.len().max(1), |ui, rows| {
                    for entry in list.get(rows).unwrap_or_default() {
                        if self.entry_row(ui, entry, Some(entry) == selected.as_ref()) {
                            self.saves_view.selected = Some(EntryKey::of(entry));
                        }
                    }
                    if list.is_empty() {
                        ui.add_space(12.0);
                        ui.vertical_centered(|ui| {
                            ui.label(weak(if has_buttons {
                                "セーブもサーバーもまだありません。\nこのプロファイルで遊ぶとセーブが並びます。"
                            } else {
                                "バックアップはまだありません。\nセーブを選んで「バックアップ」を押すと作れます。"
                            }));
                        });
                    }
                });
        });
        if has_buttons {
            self.list_buttons(&mut left, profile);
        }

        match selected {
            Some(PlayEntry::Save(save)) => {
                if let Some(action) = self.save_details(&mut right, profile, &save) {
                    self.run_save_action(profile, &save, action);
                }
            }
            Some(PlayEntry::Server(server)) => {
                if let Some(action) = self.server_details(&mut right, &server) {
                    self.run_server_action(profile, server, action);
                }
            }
            None => {}
        }
    }

    /// 一覧の下の、並べるものを足すボタン。
    fn list_buttons(&mut self, ui: &mut Ui, profile: &Profile) {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui
                .add(FButton::new("サーバーを追加"))
                .on_hover_text("外部のマルチプレイサーバーを登録して、セーブと同じように始められるようにします")
                .clicked()
            {
                self.open_add_server_dialog(profile.clone());
            }
            // 標準プロファイルは取り込む元のフォルダそのもの
            if !profile.is_standard()
                && self.can_import()
                && ui
                    .add(FButton::new("取り込む"))
                    .on_hover_text("ランチャーを使わずに遊んでいたときのセーブをコピーします")
                    .clicked()
            {
                self.open_import_dialog(Some(profile.clone()));
            }
        });
    }

    /// 1 行。押されたら `true`。
    fn entry_row(&mut self, ui: &mut Ui, entry: &PlayEntry, selected: bool) -> bool {
        let row = list_row(ui, ROW_HEIGHT, selected, entry.name());
        let image = Rect::from_min_size(
            row.rect.min + vec2(8.0, 6.0),
            vec2((ROW_HEIGHT - 12.0) * 16.0 / 9.0, ROW_HEIGHT - 12.0),
        );
        let time = entry.time().map(format::local_datetime).unwrap_or_default();
        let detail = match entry {
            PlayEntry::Save(save) => {
                let loaded = self.images.save(save);
                match loaded.as_ref().and_then(|l| l.texture.as_ref()) {
                    Some(texture) => widgets::paint_image_cover(ui, texture, image),
                    None => widgets::paint_image_placeholder(ui, image, ""),
                }
                format!("{time}　·　{}", format::file_size(save.size))
            }
            PlayEntry::Server(server) => {
                widgets::paint_server_icon(ui, image);
                if server.last_played_at.is_some() {
                    time
                } else {
                    "サーバー　·　未接続".to_owned()
                }
            }
        };
        let left = image.right() - row.rect.left() + 10.0;
        row.text(
            ui,
            entry.name(),
            theme::heading2_style(),
            vec2(left, 8.0),
            0.0,
        );
        let detail = RichText::new(detail).color(row.weak_color());
        row.text(ui, detail, TextStyle::Small, vec2(left, 31.0), 0.0);
        row.response.clicked()
    }

    fn save_details(
        &mut self,
        ui: &mut Ui,
        profile: &Profile,
        save: &SaveFile,
    ) -> Option<SaveAction> {
        let loaded = self.images.save(save);
        let width = ui.available_width();
        let rect = detail_image(ui, SAVE_BELOW_IMAGE);
        match &loaded {
            Some(Loaded {
                texture: Some(texture),
                ..
            }) => widgets::paint_image_cover(ui, texture, rect),
            Some(_) => widgets::paint_image_placeholder(ui, rect, "画面写真なし"),
            None => widgets::paint_image_placeholder(ui, rect, "読み込み中"),
        }
        detail_name(ui, &save.name);
        let header = loaded.as_ref().and_then(|l| l.header.as_deref());
        if let Some(header) = header {
            self.save_mods_summary(ui, header);
        } else if loaded.is_some() {
            ui.label(weak("使っている Mod を読み取れませんでした").small());
        }

        let mut action = None;
        let mut button =
            |ui: &mut Ui, enabled: bool, button: FButton, hint: &str, a: SaveAction| {
                if half_button(ui, width, enabled, button, hint) {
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
                        SaveAction::Restore,
                    );
                    button(ui, true, FButton::danger("削除"), "", SaveAction::Delete);
                });
                return;
            }
            ui.horizontal(|ui| {
                button(
                    ui,
                    has_header,
                    FButton::new("新規プロファイル"),
                    "このセーブと同じ Mod を入れた、新しいプロファイルを作ります",
                    SaveAction::NewProfile,
                );
                button(
                    ui,
                    !running,
                    FButton::danger("削除"),
                    "",
                    SaveAction::Delete,
                );
            });
            ui.horizontal(|ui| {
                button(
                    ui,
                    has_header && !running,
                    FButton::new("Mod を合わせる"),
                    "このプロファイルの Mod を、セーブが使っているものに合わせます",
                    SaveAction::MatchMods,
                );
                button(
                    ui,
                    self.profiles.len() > 1,
                    FButton::new("コピー"),
                    "ほかのプロファイルにコピーします",
                    SaveAction::CopyTo,
                );
            });
            ui.horizontal(|ui| {
                button(
                    ui,
                    can_play,
                    FButton::confirm("プレイ"),
                    "",
                    SaveAction::Play,
                );
                button(
                    ui,
                    true,
                    FButton::new("バックアップ"),
                    "",
                    SaveAction::BackUp,
                );
            });
        });
        action
    }

    fn server_details(&self, ui: &mut Ui, server: &Server) -> Option<ServerAction> {
        let width = ui.available_width();
        let rect = detail_image(ui, SERVER_BELOW_IMAGE);
        widgets::paint_server_icon(ui, rect);
        detail_name(ui, &server.name);
        let password = if server.password.is_empty() {
            ""
        } else {
            "　·　パスワードあり"
        };
        ui.add(Label::new(weak(format!("{}{password}", server.address))).truncate());
        ui.label(
            weak(server.last_played_at.map_or_else(
                || "まだつないでいません".to_owned(),
                |ts| format!("最後につないだ日時 {}", format::local_datetime(ts)),
            ))
            .small(),
        );
        ui.label(
            weak("Mod が違うと、つなぐときに Factorio が同期するか聞きます。今の Mod を変えたくなければ「新規プロファイル」で分けられます。")
                .small(),
        );

        let mut action = None;
        let can_play = self.game.is_none() && self.active_install().is_some();
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.set_width(width);
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let button = FButton::new("新規プロファイル");
                let hint = "このサーバー専用の、新しいプロファイルを作ります";
                if half_button(ui, width, true, button, hint) {
                    action = Some(ServerAction::NewProfile);
                }
                if half_button(ui, width, true, FButton::danger("削除"), "") {
                    action = Some(ServerAction::Delete);
                }
            });
            ui.horizontal(|ui| {
                if half_button(ui, width, true, FButton::new("編集"), "") {
                    action = Some(ServerAction::Edit);
                }
                let has_target = self.profiles.len() > 1;
                let hint = "ほかのプロファイルにも登録します";
                if half_button(ui, width, has_target, FButton::new("コピー"), hint) {
                    action = Some(ServerAction::CopyTo);
                }
            });
            let play = FButton::confirm("プレイ").min_size(vec2(width, 28.0));
            if ui
                .add_enabled(can_play, play)
                .on_hover_text("Factorio を起動して、このサーバーにつなぎます")
                .clicked()
            {
                action = Some(ServerAction::Play);
            }
        });
        action
    }

    fn run_server_action(&mut self, profile: &Profile, server: Server, action: ServerAction) {
        match action {
            ServerAction::Play => {
                let target = PlayEntry::Server(server).target();
                self.play(profile.clone(), target, false);
            }
            ServerAction::Edit => {
                self.dialog = Some(Dialog::edit_server(profile.clone(), &server));
            }
            ServerAction::CopyTo => {
                let entry = PlayEntry::Server(server);
                self.dialog = Some(Dialog::copy_entry(entry, &profile.id, &self.profiles));
            }
            ServerAction::NewProfile => {
                self.dialog = Some(Dialog::from_server(server));
            }
            ServerAction::Delete => {
                self.dialog = Some(Dialog::DeleteServer {
                    profile: profile.clone(),
                    server,
                });
            }
        }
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

    fn run_save_action(&mut self, profile: &Profile, save: &SaveFile, action: SaveAction) {
        let done = |app: &mut Self, result: factorio_launcher_core::Result<PathBuf>, text: &str| {
            match result {
                Ok(_) => app.notice = Some(text.to_owned()),
                Err(e) => app.show_error(e.to_string()),
            }
            app.reload_saves();
        };
        match action {
            SaveAction::Play => {
                let target = PlayEntry::Save(save.clone()).target();
                self.play(profile.clone(), target, false);
            }
            SaveAction::BackUp => {
                let result = saves::back_up(profile, save);
                done(self, result, "バックアップしました");
            }
            SaveAction::Restore => {
                let result = saves::restore(profile, save);
                done(self, result, "セーブの一覧に戻しました");
            }
            SaveAction::CopyTo => {
                let entry = PlayEntry::Save(save.clone());
                self.dialog = Some(Dialog::copy_entry(entry, &profile.id, &self.profiles));
            }
            SaveAction::NewProfile => {
                self.dialog = Some(Dialog::from_save(save));
            }
            SaveAction::MatchMods => {
                self.match_mods_to_save(profile.clone(), save.path.clone());
            }
            SaveAction::Delete => {
                self.dialog = Some(Dialog::DeleteSave { save: save.clone() });
            }
        }
    }
}

/// 詳細の上の、画面写真や目印を描く場所。ウィンドウが低いときは縮めて、`below` の高さを下に残す。
fn detail_image(ui: &mut Ui, below: f32) -> Rect {
    let width = ui.available_width();
    let height = (width * 9.0 / 16.0)
        .min(ui.available_height() - below)
        .max(40.0);
    ui.allocate_exact_size(vec2(width, height), Sense::hover())
        .0
}

fn detail_name(ui: &mut Ui, name: &str) {
    ui.add_space(4.0);
    ui.add(
        Label::new(
            RichText::new(name)
                .text_style(theme::heading2_style())
                .color(color::HEADING),
        )
        .truncate(),
    );
}

/// 詳細の下に、横に 2 つずつ並べるボタン。`width` は詳細の幅。押されたら `true`。
fn half_button(ui: &mut Ui, width: f32, enabled: bool, button: FButton, hint: &str) -> bool {
    let button_width = (width - ui.spacing().item_spacing.x) / 2.0;
    let response = ui.add_enabled(enabled, button.min_size(vec2(button_width, 28.0)));
    let response = if hint.is_empty() {
        response
    } else {
        response.on_hover_text(hint)
    };
    response.clicked()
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
