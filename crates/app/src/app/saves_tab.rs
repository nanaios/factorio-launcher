//! 「セーブとサーバー」タブ。左に一覧、右に選んだものの詳細と操作を並べる。
//!
//! 外部サーバーもセーブと同じ一覧に、最後に遊んだ順で並べる。バックアップだけは別の一覧にする。
//! 選んだものが、右下の「プレイ」で始まる（Factorio のセーブを読み込む画面と同じ）。

use std::path::PathBuf;

use eframe::egui::{
    Align, Label, Layout, Rect, Response, RichText, ScrollArea, Sense, TextStyle, Ui, vec2,
};
use factorio_launcher_core::{
    PlayEntry, Profile, SaveFile, SaveHeader, Server, format, mods::ProfileMods, saves,
};

use super::{Dialog, LauncherApp};
use crate::{
    icons::{self, Icon},
    skin::Backdrop,
    theme::{self, color},
    widgets::{self, FButton, deep_panel, list_row, weak},
};

const ROW_HEIGHT: f32 = 58.0;
/// 右の詳細の幅。ウィンドウの幅に合わせてこの範囲で変える。
const DETAIL_WIDTH: std::ops::RangeInclusive<f32> = 284.0..=340.0;
/// 詳細の、画面写真や目印の下に並ぶ文字とボタンの高さ。
const BELOW_IMAGE: f32 = 160.0;
/// 一覧の下のボタンの行と、その上の間。
const LIST_BUTTONS: f32 = 28.0 + 12.0;
/// 一覧と詳細の間。くぼみの縁が外側に 4 出る。
const GAP: f32 = 12.0;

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
    /// セーブとサーバーの代わりに、バックアップを並べている
    show_backups: bool,
    /// 選んだセーブかサーバー。ないか消えていれば先頭のものを使う
    selected: Option<EntryKey>,
    selected_backup: Option<EntryKey>,
    backups: Result<Vec<PlayEntry>, String>,
}

impl Default for SavesView {
    fn default() -> Self {
        Self {
            show_backups: false,
            selected: None,
            selected_backup: None,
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

    /// セーブとサーバーの中で選ばれているもの。選んでいなければ先頭（最後に遊んだもの）。
    pub fn chosen<'a>(&self, entries: &'a [PlayEntry]) -> Option<&'a PlayEntry> {
        pick(entries, self.selected.as_ref())
    }

    /// 選んだものを忘れ、最後に遊んだものに戻す。
    pub fn forget_choice(&mut self) {
        self.selected = None;
    }

    /// 登録したり変えたりしたサーバーを選ぶ。
    pub fn select_server(&mut self, address: String) {
        self.select(EntryKey::Server(address));
    }

    fn select(&mut self, key: EntryKey) {
        self.show_backups = false;
        self.selected = Some(key);
    }
}

fn pick<'a>(list: &'a [PlayEntry], key: Option<&EntryKey>) -> Option<&'a PlayEntry> {
    list.iter()
        .find(|entry| Some(&EntryKey::of(entry)) == key)
        .or(list.first())
}

/// セーブの詳細のボタンで行った操作。
enum SaveAction {
    BackUp,
    Restore,
    CopyTo(Profile),
    NewProfile,
    MatchMods,
    Delete,
}

/// サーバーの詳細のボタンで行った操作。
enum ServerAction {
    Edit,
    CopyTo(Profile),
    NewProfile,
    Delete,
}

impl LauncherApp {
    pub(super) fn saves_tab(&mut self, ui: &mut Ui, profile: &Profile) {
        let view = &self.saves_view;
        let (list, key) = if view.show_backups {
            (&view.backups, &view.selected_backup)
        } else {
            (&self.entries, &view.selected)
        };
        let list = match list {
            Ok(list) => list.clone(),
            Err(e) => {
                ui.colored_label(color::ERROR, e);
                return;
            }
        };
        let selected = pick(&list, key.as_ref()).cloned();

        // くぼみの縁が下の面の余白に収まるよう、高さを少し残す
        let height = (ui.available_height() - 4.0).max(60.0);
        let detail_width =
            (ui.available_width() * 0.5).clamp(*DETAIL_WIDTH.start(), *DETAIL_WIDTH.end());
        let size = vec2(ui.available_width(), height);
        let [mut left, mut right] = widgets::split(ui, size, detail_width, GAP);

        let list_height = (height - LIST_BUTTONS).max(60.0);
        self.entry_list(&mut left, profile, &list, selected.as_ref(), list_height);
        self.list_buttons(&mut left, profile);
        match selected {
            Some(PlayEntry::Save(save)) => {
                if let Some(action) = self.save_details(&mut right, profile, &save) {
                    self.run_save_action(profile, &save, action);
                }
            }
            Some(PlayEntry::Server(server)) => {
                if let Some(action) = self.server_details(&mut right, profile, &server) {
                    self.run_server_action(profile, server, action);
                }
            }
            None => {}
        }
    }

    fn entry_list(
        &mut self,
        ui: &mut Ui,
        profile: &Profile,
        list: &[PlayEntry],
        selected: Option<&PlayEntry>,
        height: f32,
    ) {
        let show_backups = self.saves_view.show_backups;
        let mut play = None;
        deep_panel(ui, Backdrop::Shallow, 0, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if list.is_empty() {
                let size = vec2(ui.available_width(), height);
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                let icon = if show_backups {
                    Icon::Archive
                } else {
                    Icon::Save
                };
                widgets::paint_empty(ui, rect, icon);
                return;
            }
            ScrollArea::vertical()
                .id_salt(show_backups)
                .max_height(height)
                .auto_shrink(false)
                .show_rows(ui, ROW_HEIGHT, list.len(), |ui, rows| {
                    for entry in &list[rows] {
                        let row = self.entry_row(ui, entry, Some(entry) == selected);
                        if !row.clicked() {
                            continue;
                        }
                        let key = Some(EntryKey::of(entry));
                        if show_backups {
                            self.saves_view.selected_backup = key;
                        } else {
                            self.saves_view.selected = key;
                            if row.double_clicked() && self.game.is_none() {
                                play = Some(entry.target());
                            }
                        }
                    }
                });
        });
        if let Some(target) = play {
            self.play(profile.clone(), target, false);
        }
    }

    /// 一覧の下の、並べるものを足したり切り替えたりするボタン。
    fn list_buttons(&mut self, ui: &mut Ui, profile: &Profile) {
        ui.add_space(8.0);
        // 狭いウィンドウでは、文字のボタンが並びきらない
        let narrow = ui.available_width() < 340.0;
        ui.horizontal(|ui| {
            let add_server = FButton::new("サーバー").with_icon(Icon::Add);
            if ui.add(add_server).clicked() {
                self.open_add_server_dialog(profile.clone());
            }
            // 標準プロファイルは取り込む元のフォルダそのもの
            let import = FButton::icon(Icon::Import, "標準の Factorio から取り込む");
            if !profile.is_standard() && self.can_import() && ui.add(import).clicked() {
                self.open_import_dialog(Some(profile.clone()));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let shown = self.saves_view.show_backups;
                if ui.add(FButton::icon(Icon::Folder, "フォルダ")).clicked() {
                    let dir = if shown {
                        profile.backups_dir()
                    } else {
                        profile.saves_dir()
                    };
                    // バックアップのフォルダは、作るまでない
                    let _ = std::fs::create_dir_all(&dir);
                    self.open(&dir);
                }
                let backups = if narrow {
                    FButton::icon(Icon::Archive, "バックアップ一覧")
                } else {
                    FButton::new("バックアップ一覧")
                };
                let backups = backups.selected(shown);
                if ui.add(backups).clicked() {
                    self.saves_view.show_backups = !shown;
                }
            });
        });
    }

    /// 1 行。サーバーは、画面写真の代わりの目印で見分ける。
    fn entry_row(&mut self, ui: &mut Ui, entry: &PlayEntry, selected: bool) -> Response {
        let row = list_row(ui, ROW_HEIGHT, selected, entry.name());
        let image = Rect::from_min_size(
            row.rect.min + vec2(8.0, 6.0),
            vec2((ROW_HEIGHT - 12.0) * 16.0 / 9.0, ROW_HEIGHT - 12.0),
        );
        let detail = match entry {
            PlayEntry::Save(save) => {
                self.paint_save_image(ui, image, save);
                let time = save.modified.map(format::relative_time);
                let size = format::file_size(save.size);
                format!("{}　·　{size}", time.unwrap_or_default())
            }
            PlayEntry::Server(server) => {
                widgets::paint_server_icon(ui, image);
                let played = server.last_played_at;
                played.map(format::relative_time).unwrap_or_default()
            }
        };
        let left = image.right() - row.rect.left() + 10.0;
        row.text(
            ui,
            entry.name(),
            theme::heading2_style(),
            vec2(left, if detail.is_empty() { 18.0 } else { 8.0 }),
            0.0,
        );
        let detail = RichText::new(detail).color(row.weak_color());
        row.text(ui, detail, TextStyle::Small, vec2(left, 31.0), 0.0);
        row.response
    }

    fn paint_save_image(&mut self, ui: &Ui, rect: Rect, save: &SaveFile) {
        let loaded = self.images.save(save);
        match loaded.as_ref().and_then(|l| l.texture.as_ref()) {
            Some(texture) => widgets::paint_image_cover(ui, texture, rect),
            None => widgets::paint_image_placeholder(ui, rect, loaded.is_none()),
        }
    }

    fn save_details(
        &mut self,
        ui: &mut Ui,
        profile: &Profile,
        save: &SaveFile,
    ) -> Option<SaveAction> {
        let rect = detail_image(ui, BELOW_IMAGE);
        self.paint_save_image(ui, rect, save);
        detail_name(ui, &save.name);
        let header = self.images.save(save).and_then(|loaded| loaded.header);
        let running = self.is_running(&profile.id);
        let has_header = header.is_some() && self.active_install().is_some();
        let mut action = None;
        if let Some(header) = &header
            && self.save_mods_summary(ui, header, has_header && !running)
        {
            action = Some(SaveAction::MatchMods);
        }

        // ボタンは下にそろえる
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(2.0);
            if self.saves_view.show_backups {
                match wide_and_delete(ui, FButton::confirm("復元"), true, true) {
                    Some(Pressed::Wide) => action = Some(SaveAction::Restore),
                    Some(Pressed::Delete) => action = Some(SaveAction::Delete),
                    None => {}
                }
                return;
            }
            let create = FButton::new("新規プロファイル");
            match wide_and_delete(ui, create, has_header, !running) {
                Some(Pressed::Wide) => action = Some(SaveAction::NewProfile),
                Some(Pressed::Delete) => action = Some(SaveAction::Delete),
                None => {}
            }
            ui.horizontal(|ui| {
                if half_button(ui, 2, FButton::new("バックアップ")).clicked() {
                    action = Some(SaveAction::BackUp);
                }
                if let Some(target) = self.copy_button(ui, profile) {
                    action = Some(SaveAction::CopyTo(target));
                }
            });
        });
        action
    }

    fn server_details(
        &self,
        ui: &mut Ui,
        profile: &Profile,
        server: &Server,
    ) -> Option<ServerAction> {
        let rect = detail_image(ui, BELOW_IMAGE);
        widgets::paint_server_icon(ui, rect);
        detail_name(ui, &server.name);
        ui.horizontal(|ui| {
            let has_password = !server.password.is_empty();
            let lock = if has_password { 24.0 } else { 0.0 };
            ui.scope(|ui| {
                ui.set_max_width(ui.available_width() - lock);
                ui.add(Label::new(weak(server.address.as_str())).truncate());
            });
            if has_password {
                let (rect, lock) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                icons::paint(ui.painter(), rect, Icon::Lock, color::TEXT_WEAK);
                lock.on_hover_text("パスワード");
            }
        });

        let mut action = None;
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(2.0);
            match wide_and_delete(ui, FButton::new("新規プロファイル"), true, true) {
                Some(Pressed::Wide) => action = Some(ServerAction::NewProfile),
                Some(Pressed::Delete) => action = Some(ServerAction::Delete),
                None => {}
            }
            ui.horizontal(|ui| {
                if half_button(ui, 2, FButton::new("編集")).clicked() {
                    action = Some(ServerAction::Edit);
                }
                if let Some(target) = self.copy_button(ui, profile) {
                    action = Some(ServerAction::CopyTo(target));
                }
            });
        });
        action
    }

    /// 「コピー」のボタン。押すとほかのプロファイルが並び、選ぶとすぐにコピーする。
    fn copy_button(&self, ui: &mut Ui, current: &Profile) -> Option<Profile> {
        let mut chosen = None;
        let has_target = self.profiles.len() > 1;
        let button = FButton::new("コピー").opens_menu();
        let button = ui
            .add_enabled_ui(has_target, |ui| half_button(ui, 1, button))
            .inner;
        widgets::menu(&button, |ui| {
            for profile in self.profiles.iter().filter(|p| p.id != current.id) {
                if widgets::profile_row(ui, &profile.id, profile.name()).clicked() {
                    chosen = Some(profile.clone());
                }
            }
        });
        chosen
    }

    fn run_server_action(&mut self, profile: &Profile, server: Server, action: ServerAction) {
        match action {
            ServerAction::Edit => {
                self.dialog = Some(Dialog::edit_server(profile.clone(), &server));
            }
            ServerAction::CopyTo(mut target) => {
                let copied = server
                    .copy()
                    .and_then(|server| self.store.add_server(&mut target, server));
                self.copied(copied, &target);
            }
            ServerAction::NewProfile => {
                self.dialog = Some(Dialog::from_server(server));
            }
            ServerAction::Delete => {
                let mut profile = profile.clone();
                if let Err(e) = self.store.remove_server(&mut profile, &server.address) {
                    return self.show_error(e.to_string());
                }
                self.reload_profiles();
                self.notify_removed(server.name.clone(), move |app| {
                    if let Err(e) = app.store.add_server(&mut profile, server) {
                        app.show_error(e.to_string());
                    }
                    app.reload_profiles();
                });
            }
        }
    }

    /// コピーした後の反映。サーバーは profile.toml に入っているので、読み直さないと次に古いもので上書きしてしまう。
    fn copied(&mut self, result: factorio_launcher_core::Result<()>, target: &Profile) {
        self.reload_profiles();
        match result {
            Ok(()) => self.notify(format!("「{}」にコピーしました", target.name())),
            Err(e) => self.show_error(e.to_string()),
        }
    }

    /// セーブの Factorio のバージョンと、使っている Mod の数。プロファイルの Mod と違えば、合わせるボタンも出す。
    /// 中身はホバーで見せる。合わせるボタンが押されたら `true`。
    fn save_mods_summary(&self, ui: &mut Ui, header: &SaveHeader, can_match: bool) -> bool {
        let count = header.mod_count();
        let mods = if count == 0 {
            "Mod なし".to_owned()
        } else {
            format!("Mod {count} 個")
        };
        let summary = ui.label(weak(format!("Factorio {}　·　{mods}", header.version)));
        if count > 0 {
            let list: Vec<String> = header
                .mods
                .iter()
                .map(|(name, version)| format!("{name} {version}"))
                .collect();
            summary.on_hover_text(list.join("\n"));
        }
        let differences = match &self.mods {
            Ok(mods) => mod_differences(header, mods),
            Err(_) => Vec::new(),
        };
        if differences.is_empty() {
            return false;
        }
        ui.horizontal(|ui| {
            let text = format!("今の Mod と {} 個違います", differences.len());
            ui.label(RichText::new(text).small().color(color::WARNING))
                .on_hover_text(differences.join("\n"));
            let button = FButton::new("合わせる").small();
            ui.add_enabled(can_match, button).clicked()
        })
        .inner
    }

    fn run_save_action(&mut self, profile: &Profile, save: &SaveFile, action: SaveAction) {
        match action {
            SaveAction::BackUp => match saves::back_up(profile, save) {
                Ok(_) => {
                    self.reload_saves();
                    self.notify("バックアップしました");
                }
                Err(e) => self.show_error(e.to_string()),
            },
            // 戻したものを選んで見せるので、知らせは出さない
            SaveAction::Restore => match saves::restore(profile, save) {
                Ok(path) => {
                    self.reload_saves();
                    self.saves_view.select(EntryKey::Save(path));
                }
                Err(e) => self.show_error(e.to_string()),
            },
            SaveAction::CopyTo(target) => {
                let copied = saves::copy_into(&save.path, &target.saves_dir());
                self.copied(copied.map(|_| ()), &target);
            }
            SaveAction::NewProfile => {
                self.dialog = Some(Dialog::from_save(save));
            }
            SaveAction::MatchMods => {
                self.match_mods_to_save(profile.clone(), save.path.clone());
            }
            SaveAction::Delete => {
                if let Err(e) = saves::delete(save) {
                    return self.show_error(e.to_string());
                }
                self.reload_saves();
                let name = save.name.clone();
                let save = save.clone();
                self.notify_trashed(name, move || saves::undelete(&save), Self::reload_saves);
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

/// 横に並べるボタンの 1 つ。`remaining` は、自分も含めてこの行に残っている数。
fn half_button(ui: &mut Ui, remaining: u8, button: FButton) -> Response {
    let gaps = ui.spacing().item_spacing.x * f32::from(remaining - 1);
    let width = (ui.available_width() - gaps) / f32::from(remaining);
    ui.add(button.min_size(vec2(width, 28.0)))
}

/// [`wide_and_delete`] で押されたほう。
enum Pressed {
    Wide,
    Delete,
}

/// 残りの幅いっぱいのボタンと、右端の削除ボタン。
fn wide_and_delete(
    ui: &mut Ui,
    wide: FButton,
    wide_enabled: bool,
    delete_enabled: bool,
) -> Option<Pressed> {
    let mut pressed = None;
    ui.horizontal(|ui| {
        let width = ui.available_width() - 28.0 - ui.spacing().item_spacing.x;
        let wide = wide.min_size(vec2(width, 28.0));
        if ui.add_enabled(wide_enabled, wide).clicked() {
            pressed = Some(Pressed::Wide);
        }
        let delete = FButton::icon(Icon::Trash, "削除").red();
        if ui.add_enabled(delete_enabled, delete).clicked() {
            pressed = Some(Pressed::Delete);
        }
    });
    pressed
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
            None => differences.push(format!("{name} {version} がない")),
            Some(_) if !mods.is_enabled(name) => {
                differences.push(format!("{name} が無効"));
            }
            Some(installed) if same_major && !is_builtin && installed != *version => {
                differences.push(format!("{name} {installed}（セーブは {version}）"));
            }
            Some(_) => {}
        }
    }
    for m in mods.mods().iter().filter(|m| m.enabled) {
        if !header.mods.iter().any(|(name, _)| *name == m.info.name) {
            differences.push(format!("{} はセーブにない", m.info.name));
        }
    }
    differences
}
