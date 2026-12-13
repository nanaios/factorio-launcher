//! 「Mod」タブ。入っている Mod の一覧と、有効/無効の切り替え・追加・更新・削除。

use eframe::egui::{
    Align, Color32, Layout, Rect, RichText, ScrollArea, Sense, TextStyle, Ui, Vec2, vec2,
};
use factorio_launcher_core::{
    Profile,
    factorio::EXPANSION_MODS,
    format,
    mods::{InstalledMod, ProfileMods},
};

use super::{LauncherApp, actions::CHECK_MODS};
use crate::{
    icons::Icon,
    skin::Backdrop,
    theme::{self, color},
    widgets::{self, CHECKBOX_SIZE, FButton, ListRow, deep_panel, list_row, search_field, weak},
};

/// Mod の一覧の行の高さ。
const ROW_HEIGHT: f32 = 46.0;

/// オレンジの地の上での警告の文字。
const WARNING_ON_ORANGE: Color32 = Color32::from_rgb(0x8a, 0x14, 0x00);

/// 行で行った操作。描画が終わってから反映する。
enum RowAction {
    Toggle(String, bool),
    Update(String),
    Remove(String),
}

impl LauncherApp {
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
        let enabled_count = mods.mods().iter().filter(|m| m.enabled).count();
        let count = mods.mods().len();

        // 上の行: 絞り込みと、追加・更新のボタン
        let mut pick_files = false;
        let mut browse = false;
        let mut check_updates = false;
        let mut update_all = false;
        ui.horizontal(|ui| {
            search_field(ui, &mut self.mod_filter, "Mod の絞り込み", 170.0);
            ui.label(weak(format!("{enabled_count} / {count}")));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                browse = ui
                    .add_enabled(can_browse, FButton::confirm("Mod を探す"))
                    .clicked();
                let pick = FButton::new("zip").with_icon(Icon::Add);
                pick_files = ui.add_enabled(!running, pick).clicked();
                if !self.mod_updates.is_empty() {
                    let label = format!("すべて更新（{}）", self.mod_updates.len());
                    update_all = ui.add_enabled(!running, FButton::confirm(label)).clicked();
                } else if checking {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                    widgets::paint_spinner(ui, rect.expand(6.0));
                } else {
                    let check = FButton::icon(Icon::Refresh, "更新を確認");
                    check_updates = ui.add_enabled(count > 0, check).clicked();
                }
            });
        });
        ui.add_space(8.0);
        for broken in mods.broken() {
            ui.colored_label(color::WARNING, broken);
        }

        let mut action = None;
        let mut set_all = None;
        let mut open_folder = false;
        // 下のボタンの行のぶんを残す。くぼみの縁が下の面の余白に収まるようにもする
        let list_height = (ui.available_height() - 28.0 - 14.0).max(60.0);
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
        deep_panel(ui, Backdrop::Shallow, 0, |ui| {
            ScrollArea::vertical()
                .max_height(list_height)
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    // 遊んでいる間は変えられないので、ホバーしても光らせない
                    if running {
                        ui.disable();
                    }
                    if filter.is_empty() {
                        for name in std::iter::once("base").chain(EXPANSION_MODS) {
                            builtin_row(ui, mods, name, running, &mut action);
                        }
                    }
                    for m in shown {
                        self.mod_row(ui, mods, m, running, &mut action);
                    }
                    if count == 0 {
                        let size = vec2(ui.available_width(), 160.0);
                        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        widgets::paint_empty(ui, rect, Icon::Mod);
                    }
                });
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let can_change = !running && count > 0;
            if ui
                .add_enabled(can_change, FButton::new("すべて有効"))
                .clicked()
            {
                set_all = Some(true);
            }
            if ui
                .add_enabled(can_change, FButton::new("すべて無効"))
                .clicked()
            {
                set_all = Some(false);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                open_folder = ui.add(FButton::icon(Icon::Folder, "フォルダ")).clicked();
            });
        });

        // ここから下で状態を変える
        if let Some(enabled) = set_all {
            self.change_mods(|mods| mods.set_all_enabled(enabled).map(|()| None));
        }
        match action {
            Some(RowAction::Toggle(name, enabled)) => self.change_mods(|mods| {
                let also = mods.set_enabled(&name, enabled)?;
                Ok((!also.is_empty()).then(|| format!("{} も有効にしました", also.join("、"))))
            }),
            Some(RowAction::Update(name)) => {
                self.install_from_portal(profile.clone(), vec![name]);
            }
            Some(RowAction::Remove(name)) => self.remove_mod(profile, &name),
            None => {}
        }
        if open_folder {
            // 標準プロファイルでは、一度も起動していないとまだない
            let _ = std::fs::create_dir_all(profile.mods_dir());
            self.open(&profile.mods_dir());
        }
        if check_updates {
            self.check_mod_updates(profile);
        }
        if update_all {
            let names = self.mod_updates.keys().cloned().collect();
            self.install_from_portal(profile.clone(), names);
        }
        if browse {
            self.open_portal();
        }
        if pick_files
            && let Some(paths) = rfd::FileDialog::new()
                .set_title("追加する Mod の zip")
                .add_filter("Factorio の Mod", &["zip"])
                .pick_files()
        {
            self.add_local_mods(profile, paths);
        }
    }

    /// 選択中のプロファイルの Mod を変え、知らせることがあれば出す。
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
        if !ui.is_rect_visible(row.rect) {
            return;
        }
        paint_row_checkbox(ui, &row, m.enabled, !running);

        // 右端のボタン。先に並べて、文字に使える幅を決める
        let latest = self.mod_updates.get(&info.name);
        let buttons_left = row.right(ui, |ui| {
            let mut left = ui.max_rect().right();
            // 外すボタンは、行に乗っている間だけ出す
            if row.highlighted && !m.is_dir {
                let remove = ui.add(FButton::icon(Icon::Trash, "外す").small().red());
                if remove.clicked() {
                    *action = Some(RowAction::Remove(info.name.clone()));
                }
                left = remove.rect.left();
            }
            if let Some(latest) = latest {
                let update = FButton::confirm(latest.to_string()).with_icon(Icon::Update);
                let update = ui.add_enabled(!running, update.small());
                if update.clicked() {
                    *action = Some(RowAction::Update(info.name.clone()));
                }
                left = update.rect.left();
            }
            left
        });
        let right = row.rect.right() - buttons_left;

        let title_color = if m.enabled {
            row.text_color()
        } else {
            row.weak_color()
        };
        let left = CHECKBOX_SIZE + 22.0;
        let end = row.text(
            ui,
            RichText::new(&info.title).color(title_color),
            theme::heading2_style(),
            vec2(left, 4.0),
            right + 70.0,
        );
        let version = RichText::new(info.version.to_string()).color(row.weak_color());
        row.text(
            ui,
            version,
            TextStyle::Small,
            vec2(end - row.rect.left() + 8.0, 7.0),
            right,
        );

        let problems: Vec<String> = mods.problems(m).iter().map(ToString::to_string).collect();
        let detail = if problems.is_empty() {
            let size = if m.is_dir {
                "展開したフォルダ".to_owned()
            } else {
                format::file_size(m.size)
            };
            RichText::new(format!("{}　·　{size}", info.author)).color(row.weak_color())
        } else {
            let warning = match (row.highlighted, m.enabled) {
                (true, _) => WARNING_ON_ORANGE,
                (false, true) => color::WARNING,
                (false, false) => color::TEXT_WEAK,
            };
            RichText::new(problems.join("、")).color(warning)
        };
        row.text(ui, detail, TextStyle::Small, vec2(left, 24.0), right);

        let mut tooltip = info.description.trim().to_owned();
        // 1 つなら行に収まるので、繰り返さない
        if problems.len() > 1 {
            tooltip = format!("{}\n\n{tooltip}", problems.join("\n"));
        }
        let response = if tooltip.trim().is_empty() {
            row.response
        } else {
            row.response.on_hover_text(tooltip.trim())
        };
        if response.clicked() && !running {
            *action = Some(RowAction::Toggle(info.name.clone(), !m.enabled));
        }
    }
}

/// 組み込み Mod（本体と拡張）の行。持っていない拡張は出さない。
fn builtin_row(
    ui: &mut Ui,
    mods: &ProfileMods,
    name: &str,
    running: bool,
    action: &mut Option<RowAction>,
) {
    // 本体のバージョンが読めないときも、有効/無効は切り替えられる
    if mods.version_of(name).is_none() {
        return;
    }
    let title = match name {
        "base" => "Base",
        "space-age" => "Space Age",
        "quality" => "Quality",
        "elevated-rails" => "Elevated Rails",
        other => other,
    };
    // base を無効にすると Factorio が動かないので、切り替えさせない
    let can_toggle = !running && name != "base";
    let enabled = mods.is_enabled(name);
    let row = list_row(ui, 32.0, false, title);
    paint_row_checkbox(ui, &row, enabled, can_toggle);
    let left = CHECKBOX_SIZE + 22.0;
    let end = row.text(ui, title, theme::heading2_style(), vec2(left, 5.0), 0.0);
    let version = mods.factorio().map(|v| v.to_string()).unwrap_or_default();
    let version = RichText::new(version).color(row.weak_color());
    row.text(
        ui,
        version,
        TextStyle::Small,
        vec2(end - row.rect.left() + 8.0, 8.0),
        0.0,
    );
    if row.response.clicked() && can_toggle {
        *action = Some(RowAction::Toggle(name.to_owned(), !enabled));
    }
}

fn paint_row_checkbox(ui: &Ui, row: &ListRow, checked: bool, enabled: bool) {
    let center = row.rect.left_center() + vec2(12.0 + CHECKBOX_SIZE / 2.0, 0.0);
    let square = Rect::from_center_size(center, Vec2::splat(CHECKBOX_SIZE));
    // 行がオレンジのときに四角まで同じ色にすると見えなくなるので、ホバーの見た目にはしない
    widgets::paint_checkbox(ui, square, checked, false, enabled);
}
