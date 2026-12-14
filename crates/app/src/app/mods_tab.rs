//! 「Mod」タブ。入っている Mod の一覧と、有効/無効の切り替え。
//!
//! 行には名前だけを出し、細かいことはホバーで見せる。ほかの操作は右クリックと「⋯」のメニューに置く。

use eframe::egui::{
    Align, Color32, Layout, Rect, Response, RichText, ScrollArea, Sense, TextStyle, Ui, Vec2, vec2,
};
use factorio_launcher_core::{
    Profile,
    factorio::EXPANSION_MODS,
    format,
    mods::{InstalledMod, ProfileMods, settings},
    portal::Portal,
};

use super::{LauncherApp, actions::CHECK_MODS, dialogs::Dialog};
use crate::{
    icons::Icon,
    skin::Backdrop,
    theme::{self, color},
    widgets::{
        self, CHECKBOX_SIZE, FButton, ListRow, deep_panel, list_row, menu_gap, menu_item,
        search_field,
    },
};

/// Mod の一覧の行の高さ。
const ROW_HEIGHT: f32 = 36.0;

/// オレンジの地の上での警告の文字。
const WARNING_ON_ORANGE: Color32 = Color32::from_rgb(0x8a, 0x14, 0x00);

/// 行で行った操作。描画が終わってから反映する。
enum RowAction {
    Toggle(String, bool),
    Update(String),
    OpenWeb(String),
    Remove(String),
}

/// Mod 全体への操作（「⋯」と、一覧の空いたところの右クリックのメニュー）。
pub(super) enum ModsAction {
    AddZip,
    CheckUpdates,
    SetAll(bool),
    /// Mod 設定をほかのプロファイルに写す
    CopySettings,
    OpenFolder,
}

impl LauncherApp {
    pub(super) fn mods_menu(&self, ui: &mut Ui, profile: &Profile) -> Option<ModsAction> {
        let running = self.is_running(&profile.id);
        let any = self.mods.as_ref().is_ok_and(|m| !m.mods().is_empty());
        let checking = self.is_working(CHECK_MODS);
        let mut action = None;
        let mut item = |ui: &mut Ui, enabled, label, chosen| {
            if menu_item(ui, enabled, label) {
                action = Some(chosen);
            }
        };
        item(ui, !running, "zip から追加", ModsAction::AddZip);
        let check = ModsAction::CheckUpdates;
        item(ui, any && !checking, "更新を確認", check);
        menu_gap(ui);
        item(ui, any && !running, "すべて有効", ModsAction::SetAll(true));
        item(ui, any && !running, "すべて無効", ModsAction::SetAll(false));
        menu_gap(ui);
        // 写す先は、ほかのプロファイルを選ぶダイアログで決める
        let can_copy = self.profiles.len() > 1 && settings::file(profile).is_file();
        item(ui, can_copy, "Mod 設定をコピー", ModsAction::CopySettings);
        item(ui, true, "フォルダを開く", ModsAction::OpenFolder);
        action
    }

    pub(super) fn run_mods_action(&mut self, profile: &Profile, action: ModsAction) {
        match action {
            ModsAction::AddZip => {
                if let Some(paths) = rfd::FileDialog::new()
                    .set_title("追加する Mod の zip")
                    .add_filter("Factorio の Mod", &["zip"])
                    .pick_files()
                {
                    self.add_local_mods(profile, paths);
                }
            }
            ModsAction::CheckUpdates => self.check_mod_updates(profile),
            ModsAction::SetAll(enabled) => {
                self.change_mods(|mods| mods.set_all_enabled(enabled).map(|()| None));
            }
            ModsAction::CopySettings => {
                self.dialog = Some(Dialog::CopyModSettings {
                    from: profile.clone(),
                });
            }
            ModsAction::OpenFolder => {
                // 標準プロファイルでは、一度も起動していないとまだない
                let _ = std::fs::create_dir_all(profile.mods_dir());
                self.open(&profile.mods_dir());
            }
        }
    }

    pub(super) fn mods_tab(&mut self, ui: &mut Ui, profile: &Profile) {
        let running = self.is_running(&profile.id);
        let can_browse = !running && self.active_install().is_some();
        let checking = self.is_working(CHECK_MODS);
        let mods = match &self.mods {
            Ok(mods) => mods,
            Err(e) => {
                ui.colored_label(color::ERROR, e);
                return;
            }
        };

        let mut browse = false;
        let mut update_all = false;
        ui.horizontal(|ui| {
            search_field(ui, &mut self.mod_filter, "Mod の絞り込み", 240.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                browse = ui
                    .add_enabled(can_browse, FButton::confirm("Mod を探す"))
                    .clicked();
                if checking {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                    widgets::paint_spinner(ui, rect.expand(6.0));
                } else if !self.mod_updates.is_empty() {
                    let label = format!("すべて更新（{}）", self.mod_updates.len());
                    update_all = ui.add_enabled(!running, FButton::new(label)).clicked();
                }
            });
        });
        ui.add_space(8.0);
        for broken in mods.broken() {
            ui.colored_label(color::WARNING, broken);
        }

        let mut action = None;
        let mut mods_action = None;
        let filter = self.mod_filter.trim().to_lowercase();
        let shown: Vec<&InstalledMod> = mods
            .mods()
            .iter()
            .filter(|m| {
                filter.is_empty()
                    || m.info.title.to_lowercase().contains(&filter)
                    || m.info.name.to_lowercase().contains(&filter)
            })
            .collect();
        // くぼみの縁が下の面の余白に収まるよう、高さを少し残す
        let height = (ui.available_height() - 4.0).max(60.0);
        deep_panel(ui, Backdrop::Shallow, 0, |ui| {
            let background = widgets::list_background(ui, height);
            widgets::context_menu(&background, |ui| mods_action = self.mods_menu(ui, profile));
            // 持っていない拡張は出さない。本体は切り替えられないので、並べない
            let expansions: Vec<&str> = EXPANSION_MODS
                .into_iter()
                .filter(|name| filter.is_empty() && mods.version_of(name).is_some())
                .collect();
            if shown.is_empty() && expansions.is_empty() {
                let icon = if filter.is_empty() {
                    Icon::Mod
                } else {
                    Icon::Search
                };
                ui.allocate_space(background.rect.size());
                widgets::paint_empty(ui, background.rect, icon);
                return;
            }
            ScrollArea::vertical()
                .max_height(height)
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    // 遊んでいる間は変えられないので、ホバーしても光らせない
                    if running {
                        ui.disable();
                    }
                    for name in expansions {
                        expansion_row(ui, mods, name, running, &mut action);
                    }
                    for m in shown {
                        self.mod_row(ui, mods, m, running, &mut action);
                    }
                });
        });

        // ここから下で状態を変える
        match action {
            Some(RowAction::Toggle(name, enabled)) => self.change_mods(|mods| {
                let also = mods.set_enabled(&name, enabled)?;
                Ok((!also.is_empty()).then(|| format!("{} も有効にしました", also.join("、"))))
            }),
            Some(RowAction::Update(name)) => {
                self.install_from_portal(profile.clone(), vec![name]);
            }
            Some(RowAction::OpenWeb(name)) => self.open_url(Portal::web_url(&name)),
            Some(RowAction::Remove(name)) => self.remove_mod(profile, &name),
            None => {}
        }
        if let Some(action) = mods_action {
            self.run_mods_action(profile, action);
        }
        if update_all {
            let names = self.mod_updates.keys().cloned().collect();
            self.install_from_portal(profile.clone(), names);
        }
        if browse {
            self.open_portal();
        }
    }

    /// 開いているプロファイルの Mod を変え、知らせることがあれば出す。
    pub(super) fn change_mods(
        &mut self,
        change: impl FnOnce(&mut ProfileMods) -> factorio_launcher_core::Result<Option<String>>,
    ) {
        if let Some(profile) = self.selected_profile().cloned()
            && self.refuse_while_running(&profile)
        {
            return;
        }
        let Ok(mods) = &mut self.mods else {
            return;
        };
        match change(mods) {
            Ok(Some(text)) => self.notify(text),
            Ok(None) => {}
            Err(e) => self.show_error(e.to_string()),
        }
    }

    /// プロファイルから外す。確認は出さず、元に戻せるようにする。
    fn remove_mod(&mut self, profile: &Profile, name: &str) {
        if self.refuse_while_running(profile) {
            return;
        }
        let Ok(mods) = &mut self.mods else {
            return;
        };
        let Some(removed) = mods.get(name).cloned() else {
            return;
        };
        // ゲーム内で入れた Mod はキャッシュにないので、外す前に入れておく
        let result = self.cache.add(&removed.path).and_then(|cached| {
            mods.remove(name)?;
            Ok(cached)
        });
        match result {
            Ok(cached) => {
                // 残しておくと、「すべて更新」で入れ直してしまう
                self.mod_updates.remove(name);
                self.notify_removed(removed.info.title.clone(), move |app| {
                    app.change_mods(|mods| {
                        mods.add(&cached)?;
                        mods.set_enabled(&removed.info.name, removed.enabled)?;
                        Ok(None)
                    });
                });
            }
            Err(e) => self.show_error(e.to_string()),
        }
    }

    fn mod_row(
        &self,
        ui: &mut Ui,
        mods: &ProfileMods,
        m: &InstalledMod,
        running: bool,
        action: &mut Option<RowAction>,
    ) {
        let info = &m.info;
        let row = list_row(ui, ROW_HEIGHT, false, &info.title);
        let latest = self.mod_updates.get(&info.name);
        self.mod_row_menu(&row.response, m, running, action);
        if !ui.is_rect_visible(row.rect) {
            return;
        }
        paint_row_checkbox(ui, &row, m.enabled, !running);

        // 右端の更新ボタン。先に置いて、文字に使える幅を決める
        let mut right = 0.0;
        if let Some(latest) = latest {
            let name = format!("{latest} に更新");
            let update = FButton::icon(Icon::Update, &name).green().small();
            let update = row.right(ui, |ui| ui.add_enabled(!running, update));
            if update.clicked() {
                *action = Some(RowAction::Update(info.name.clone()));
            }
            right = row.rect.right() - update.rect.left();
        }

        let title_color = if m.enabled {
            row.text_color()
        } else {
            row.weak_color()
        };
        let title = RichText::new(&info.title).color(title_color);
        let left = CHECKBOX_SIZE + 22.0;
        let end = row.text(
            ui,
            title,
            theme::heading2_style(),
            vec2(left, 6.0),
            right + 40.0,
        );
        // 無効にしている Mod の問題は、有効にするまで困らないのでホバーだけで見せる
        let problems: Vec<String> = mods.problems(m).iter().map(ToString::to_string).collect();
        if m.enabled && !problems.is_empty() {
            let warning = if row.highlighted {
                WARNING_ON_ORANGE
            } else {
                color::WARNING
            };
            let problems = RichText::new(problems.join("、")).color(warning);
            let offset = vec2(end - row.rect.left() + 14.0, 9.0);
            row.text(ui, problems, TextStyle::Small, offset, right);
        }

        let size = if m.is_dir {
            "展開したフォルダ".to_owned()
        } else {
            format::file_size(m.size)
        };
        let mut tooltip = vec![format!("{}　·　{}　·　{size}", info.version, info.author)];
        tooltip.extend((!problems.is_empty()).then(|| problems.join("\n")));
        let description = info.description.trim();
        tooltip.extend((!description.is_empty()).then(|| description.to_owned()));
        let response = row.response.on_hover_text(tooltip.join("\n\n"));
        if response.clicked() && !running {
            *action = Some(RowAction::Toggle(info.name.clone(), !m.enabled));
        }
    }

    fn mod_row_menu(
        &self,
        row: &Response,
        m: &InstalledMod,
        running: bool,
        action: &mut Option<RowAction>,
    ) {
        let name = &m.info.name;
        widgets::context_menu(row, |ui| {
            if let Some(latest) = self.mod_updates.get(name)
                && menu_item(ui, !running, &format!("{latest} に更新"))
            {
                *action = Some(RowAction::Update(name.clone()));
            }
            if menu_item(ui, true, "Mod Portal で開く") {
                *action = Some(RowAction::OpenWeb(name.clone()));
            }
            menu_gap(ui);
            // 開発中のフォルダは消さない
            if menu_item(ui, !running && !m.is_dir, "外す") {
                *action = Some(RowAction::Remove(name.clone()));
            }
        });
    }
}

/// 拡張（Space Age など）の行。
fn expansion_row(
    ui: &mut Ui,
    mods: &ProfileMods,
    name: &str,
    running: bool,
    action: &mut Option<RowAction>,
) {
    let title = match name {
        "space-age" => "Space Age",
        "quality" => "Quality",
        "elevated-rails" => "Elevated Rails",
        other => other,
    };
    let enabled = mods.is_enabled(name);
    let row = list_row(ui, ROW_HEIGHT, false, title);
    paint_row_checkbox(ui, &row, enabled, !running);
    let color = if enabled {
        row.text_color()
    } else {
        row.weak_color()
    };
    let offset = vec2(CHECKBOX_SIZE + 22.0, 6.0);
    let title = RichText::new(title).color(color);
    row.text(ui, title, theme::heading2_style(), offset, 0.0);
    if row.response.clicked() && !running {
        *action = Some(RowAction::Toggle(name.to_owned(), !enabled));
    }
}

fn paint_row_checkbox(ui: &Ui, row: &ListRow, checked: bool, enabled: bool) {
    let center = row.rect.left_center() + vec2(12.0 + CHECKBOX_SIZE / 2.0, 0.0);
    let square = Rect::from_center_size(center, Vec2::splat(CHECKBOX_SIZE));
    // 行がオレンジのときに四角まで同じ色にすると見えなくなるので、ホバーの見た目にはしない
    widgets::paint_checkbox(ui, square, checked, false, enabled);
}
