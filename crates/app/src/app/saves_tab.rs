//! 「セーブとサーバー」タブ。左に名前の一覧、右に選んだものの画面写真を並べる。
//!
//! 外部サーバーもセーブと同じ一覧に、最後に遊んだ順で並べる。
//! 選んだものが、右下の「プレイ」で始まる（Factorio のセーブを読み込む画面と同じ）。
//! ほかの操作は右クリックと「⋯」のメニューに置き、バックアップは別のダイアログに分ける。

use std::path::PathBuf;

use eframe::egui::{
    self, Label, Rect, Response, RichText, ScrollArea, Sense, TextStyle, Ui, Vec2, vec2,
};
use factorio_launcher_core::{
    PlayEntry, Profile, SaveFile, SaveHeader, Server, format, mods::ProfileMods, saves,
};

use super::{Dialog, LauncherApp};
use crate::{
    icons::{self, Icon},
    skin::Backdrop,
    theme::{self, color},
    widgets::{self, FButton, deep_panel, list_row, menu_gap, menu_item, weak},
};

const ROW_HEIGHT: f32 = 36.0;
/// 一覧と画面写真の間。くぼみの縁が外側に 4 出る。
const GAP: f32 = 12.0;

/// 一覧の中の 1 つを指すもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum EntryKey {
    Save(PathBuf),
    Server(String),
}

impl EntryKey {
    pub fn of(entry: &PlayEntry) -> Self {
        match entry {
            PlayEntry::Save(save) => Self::Save(save.path.clone()),
            PlayEntry::Server(server) => Self::Server(server.address.clone()),
        }
    }
}

/// タブの状態。
pub(super) struct SavesView {
    /// 選んだセーブかサーバー。ないか消えていれば先頭のものを使う
    selected: Option<EntryKey>,
    pub backups: Result<Vec<PlayEntry>, String>,
}

impl Default for SavesView {
    fn default() -> Self {
        Self {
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
        self.selected = Some(EntryKey::Server(address));
    }
}

pub(super) fn pick<'a>(list: &'a [PlayEntry], key: Option<&EntryKey>) -> Option<&'a PlayEntry> {
    list.iter()
        .find(|entry| Some(&EntryKey::of(entry)) == key)
        .or(list.first())
}

/// 一覧全体への操作（「⋯」と、一覧の空いたところの右クリックのメニュー）。
pub(super) enum SavesAction {
    AddServer,
    Import,
    Backups,
    OpenFolder,
}

/// セーブやサーバーの 1 つに行う操作（行の右クリックのメニュー）。
enum EntryAction {
    Play,
    BackUp,
    Edit,
    Copy,
    NewProfile,
    Delete,
}

impl LauncherApp {
    pub(super) fn saves_menu(&self, ui: &mut Ui, profile: &Profile) -> Option<SavesAction> {
        let mut action = None;
        if menu_item(ui, true, "サーバーを追加") {
            action = Some(SavesAction::AddServer);
        }
        // 標準プロファイルは取り込む元のフォルダそのもの
        if !profile.is_standard()
            && menu_item(ui, self.can_import(), "標準の Factorio から取り込む")
        {
            action = Some(SavesAction::Import);
        }
        menu_gap(ui);
        let any_backup = !matches!(&self.saves_view.backups, Ok(list) if list.is_empty());
        if menu_item(ui, any_backup, "バックアップ一覧") {
            action = Some(SavesAction::Backups);
        }
        if menu_item(ui, true, "フォルダを開く") {
            action = Some(SavesAction::OpenFolder);
        }
        action
    }

    pub(super) fn run_saves_action(&mut self, profile: &Profile, action: SavesAction) {
        match action {
            SavesAction::AddServer => self.open_add_server_dialog(profile.clone()),
            SavesAction::Import => self.open_import_dialog(Some(profile.clone())),
            SavesAction::Backups => self.dialog = Some(Dialog::Backups { selected: None }),
            SavesAction::OpenFolder => {
                // 標準プロファイルでは、一度も起動していないとまだない
                let _ = std::fs::create_dir_all(profile.saves_dir());
                self.open(&profile.saves_dir());
            }
        }
    }

    pub(super) fn saves_tab(&mut self, ui: &mut Ui, profile: &Profile) {
        let list = match &self.entries {
            Ok(list) => list.clone(),
            Err(e) => {
                ui.colored_label(color::ERROR, e);
                return;
            }
        };
        let selected = self.saves_view.chosen(&list).cloned();

        // くぼみの縁が下の面の余白に収まるよう、高さを少し残す
        let size = vec2(
            ui.available_width(),
            (ui.available_height() - 4.0).max(60.0),
        );
        let preview_width = if list.is_empty() { 0.0 } else { size.x * 0.5 };
        let gap = if list.is_empty() { 0.0 } else { GAP };
        let [mut left, mut right] = widgets::split(ui, size, preview_width, gap);

        let mut list_action = None;
        let mut entry_action = None;
        let picked = deep_panel(&mut left, Backdrop::Shallow, 0, |ui| {
            let background = widgets::list_background(ui, size.y);
            widgets::context_menu(&background, |ui| {
                list_action = self.saves_menu(ui, profile);
            });
            entry_list(ui, &list, selected.as_ref(), size.y, |ui, entry| {
                if let Some(action) = self.entry_menu(ui, profile, entry) {
                    entry_action = Some((entry.clone(), action));
                }
            })
        })
        .inner;
        if let Some(entry) = &selected {
            self.entry_preview(&mut right, entry);
            if let PlayEntry::Save(save) = entry {
                self.mods_mismatch(&mut right, profile, save);
            }
        }

        if let Some(picked) = picked {
            self.saves_view.selected = Some(EntryKey::of(&picked.entry));
            if picked.double && self.game.is_none() {
                entry_action = Some((picked.entry, EntryAction::Play));
            }
        }
        if let Some(action) = list_action {
            self.run_saves_action(profile, action);
        }
        if let Some((entry, action)) = entry_action {
            self.run_entry_action(profile, entry, action);
        }
    }

    fn entry_menu(&self, ui: &mut Ui, profile: &Profile, entry: &PlayEntry) -> Option<EntryAction> {
        let running = self.is_running(&profile.id);
        let is_save = matches!(entry, PlayEntry::Save(_));
        let mut action = None;
        let mut item = |ui: &mut Ui, enabled, label, chosen| {
            if menu_item(ui, enabled, label) {
                action = Some(chosen);
            }
        };
        item(ui, self.can_play(), "プレイ", EntryAction::Play);
        menu_gap(ui);
        if is_save {
            item(ui, true, "バックアップ", EntryAction::BackUp);
        } else {
            item(ui, true, "編集", EntryAction::Edit);
        }
        let has_target = self.profiles.len() > 1;
        item(ui, has_target, "コピー", EntryAction::Copy);
        // セーブから作るときは、使っている Mod を調べるのに Factorio のバージョンが要る
        let can_create = !is_save || self.active_install().is_some();
        let create = EntryAction::NewProfile;
        item(ui, can_create, "プロファイルを作る", create);
        menu_gap(ui);
        // 遊んでいる間は、書き込み途中のセーブを消さないようにする
        item(ui, !(is_save && running), "削除", EntryAction::Delete);
        action
    }

    fn run_entry_action(&mut self, profile: &Profile, entry: PlayEntry, action: EntryAction) {
        match (action, entry) {
            (EntryAction::Play, entry) => self.play(profile.clone(), entry.target(), false),
            (EntryAction::Copy, entry) => {
                let from = profile.id.clone();
                self.dialog = Some(Dialog::Copy { entry, from });
            }
            (EntryAction::NewProfile, PlayEntry::Save(save)) => {
                self.dialog = Some(Dialog::from_save(&save));
            }
            (EntryAction::NewProfile, PlayEntry::Server(server)) => {
                self.dialog = Some(Dialog::from_server(server));
            }
            (EntryAction::BackUp, PlayEntry::Save(save)) => match saves::back_up(profile, &save) {
                Ok(_) => {
                    self.reload_saves();
                    self.notify("バックアップしました");
                }
                Err(e) => self.show_error(e.to_string()),
            },
            (EntryAction::Edit, PlayEntry::Server(server)) => {
                self.dialog = Some(Dialog::edit_server(profile.clone(), &server));
            }
            (EntryAction::Delete, PlayEntry::Save(save)) => self.delete_save(save),
            (EntryAction::Delete, PlayEntry::Server(server)) => {
                self.delete_server(profile.clone(), server);
            }
            // メニューに出さない組み合わせ
            (EntryAction::BackUp, PlayEntry::Server(_))
            | (EntryAction::Edit, PlayEntry::Save(_)) => {}
        }
    }

    /// セーブかバックアップをごみ箱に移す。確認は出さず、元に戻せるようにする。
    pub(super) fn delete_save(&mut self, save: SaveFile) {
        if let Err(e) = saves::delete(&save) {
            return self.show_error(e.to_string());
        }
        self.reload_saves();
        let name = save.name.clone();
        let restore = move || saves::undelete(&save);
        self.notify_trashed(name, restore, Self::reload_saves);
    }

    fn delete_server(&mut self, mut profile: Profile, server: Server) {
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

    /// バックアップを `saves/` に戻して選ぶ。一覧を見れば分かるので、知らせは出さない。
    pub(super) fn restore_backup(&mut self, backup: &SaveFile) {
        let Some(profile) = self.selected_profile().cloned() else {
            return;
        };
        match saves::restore(&profile, backup) {
            Ok(path) => {
                self.reload_saves();
                self.saves_view.selected = Some(EntryKey::Save(path));
            }
            Err(e) => self.show_error(e.to_string()),
        }
    }

    /// セーブかサーバーを、ほかのプロファイルにコピーする。
    pub(super) fn copy_entry(&mut self, entry: &PlayEntry, mut target: Profile) {
        let copied = match entry {
            PlayEntry::Save(save) => saves::copy_into(&save.path, &target.saves_dir()).map(|_| ()),
            PlayEntry::Server(server) => server
                .copy()
                .and_then(|server| self.store.add_server(&mut target, server)),
        };
        // サーバーは profile.toml に入っているので、読み直さないと次に古いもので上書きしてしまう
        self.reload_profiles();
        match copied {
            Ok(()) => self.notify(format!("「{}」にコピーしました", target.name())),
            Err(e) => self.show_error(e.to_string()),
        }
    }

    /// 選んだものの画面写真。サーバーは目印とアドレス。細かいことはホバーで見せる。
    pub(super) fn entry_preview(&mut self, ui: &mut Ui, entry: &PlayEntry) {
        // ウィンドウが低いときは縮めて、下に 1 行を残す
        let width = ui.available_width();
        let height = (width * 9.0 / 16.0)
            .min(ui.available_height() - 40.0)
            .max(40.0);
        let (rect, image) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        match entry {
            PlayEntry::Save(save) => {
                let loaded = self.images.save(save);
                match loaded.as_ref().and_then(|l| l.texture.as_ref()) {
                    Some(texture) => widgets::paint_image_cover(ui, texture, rect),
                    None => widgets::paint_image_placeholder(ui, rect, loaded.is_none()),
                }
                let header = loaded.and_then(|loaded| loaded.header);
                image.on_hover_text(save_details(save, header.as_deref()));
            }
            PlayEntry::Server(server) => {
                widgets::paint_server_icon(ui, rect);
                if server.name != server.address {
                    ui.add(Label::new(weak(server.address.as_str())).truncate());
                }
            }
        }
    }

    /// セーブの Mod がプロファイルと違うときだけ、その数と「合わせる」を出す。何が違うかはホバーで見せる。
    fn mods_mismatch(&mut self, ui: &mut Ui, profile: &Profile, save: &SaveFile) {
        let Some(header) = self.images.save(save).and_then(|loaded| loaded.header) else {
            return;
        };
        let differences = match &self.mods {
            Ok(mods) => mod_differences(&header, mods),
            Err(_) => Vec::new(),
        };
        if differences.is_empty() {
            return;
        }
        let can_match = self.active_install().is_some() && !self.is_running(&profile.id);
        let clicked = ui
            .horizontal(|ui| {
                let text = format!("今の Mod と {} 個違います", differences.len());
                ui.label(RichText::new(text).small().color(color::WARNING))
                    .on_hover_text(shorten(differences).join("\n"));
                let button = FButton::new("合わせる").small();
                ui.add_enabled(can_match, button).clicked()
            })
            .inner;
        if clicked {
            self.match_mods_to_save(profile.clone(), save.path.clone());
        }
    }
}

/// 一覧で押されたもの。
pub(super) struct Picked {
    pub entry: PlayEntry,
    pub double: bool,
}

/// 名前と日時だけの一覧。行の右クリックで `menu` の中身を開く。右クリックでも、その行を選ぶ。
pub(super) fn entry_list(
    ui: &mut Ui,
    list: &[PlayEntry],
    selected: Option<&PlayEntry>,
    height: f32,
    mut menu: impl FnMut(&mut Ui, &PlayEntry),
) -> Option<Picked> {
    if list.is_empty() {
        let size = vec2(ui.available_width(), height);
        let (_, rect) = ui.allocate_space(size);
        widgets::paint_empty(ui, rect, Icon::Save);
        return None;
    }
    let mut picked = None;
    ui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .max_height(height)
        .auto_shrink(false)
        .show_rows(ui, ROW_HEIGHT, list.len(), |ui, rows| {
            for entry in &list[rows] {
                let row = entry_row(ui, entry, Some(entry) == selected);
                if row.clicked() || row.secondary_clicked() {
                    picked = Some(Picked {
                        entry: entry.clone(),
                        double: row.double_clicked(),
                    });
                }
                widgets::context_menu(&row, |ui| menu(ui, entry));
            }
        });
    picked
}

/// 1 行。左に名前、右に最後に遊んだのがどれくらい前か。サーバーには目印を添える。
fn entry_row(ui: &mut Ui, entry: &PlayEntry, selected: bool) -> Response {
    let row = list_row(ui, ROW_HEIGHT, selected, entry.name());
    let (time, is_server) = match entry {
        PlayEntry::Save(save) => (save.modified, false),
        PlayEntry::Server(server) => (server.last_played_at, true),
    };
    let time = time.map(format::relative_time).unwrap_or_default();
    let time = RichText::new(time).color(row.weak_color());
    let right = row.text_right(ui, time, TextStyle::Small, 9.0);
    let icon_width = if is_server { 24.0 } else { 0.0 };
    let end = row.text(
        ui,
        entry.name(),
        theme::heading2_style(),
        vec2(10.0, 6.0),
        right + 8.0 + icon_width,
    );
    if is_server {
        let center = egui::pos2(end + 16.0, row.rect.center().y);
        let square = Rect::from_center_size(center, Vec2::splat(15.0));
        icons::paint(ui.painter(), square, Icon::Server, row.weak_color());
    }
    row.response
}

/// 画面写真のホバーで見せる、セーブの細かいこと。
fn save_details(save: &SaveFile, header: Option<&SaveHeader>) -> String {
    let mut lines = vec![save.name.clone()];
    let time = save.modified.map(format::local_datetime);
    let size = format::file_size(save.size);
    lines.push(
        time.into_iter()
            .chain([size])
            .collect::<Vec<_>>()
            .join("　·　"),
    );
    if let Some(header) = header {
        lines.push(format!("Factorio {}", header.version));
        if header.mod_count() > 0 {
            lines.push(String::new());
            let mods = header.mods.iter();
            let mods = mods.map(|(name, version)| format!("{name} {version}"));
            lines.extend(shorten(mods.collect()));
        }
    }
    lines.join("\n")
}

/// ホバーの中身が画面からはみ出さないよう、長い一覧の残りを数だけにする。
fn shorten(mut lines: Vec<String>) -> Vec<String> {
    const MAX: usize = 16;
    if lines.len() > MAX {
        let rest = lines.split_off(MAX - 1).len();
        lines.push(format!("ほか {rest} 個"));
    }
    lines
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lists_are_shortened() {
        let lines = |n: usize| (0..n).map(|i| i.to_string()).collect::<Vec<_>>();
        assert_eq!(shorten(lines(16)), lines(16));
        let short = shorten(lines(40));
        assert_eq!(short.len(), 16);
        assert_eq!(short[15], "ほか 25 個");
    }
}
