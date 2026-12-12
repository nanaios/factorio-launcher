//! ランチャーの画面と状態。
//!
//! 左にプロファイル一覧、右に選んだプロファイルの詳細（Mod / セーブ / 設定のタブ）、
//! 右下にプレイボタンを置く（CurseForge のインスタンス画面に相当）。

use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align, CentralPanel, Frame, Key, Layout, Margin, Panel, RichText, ScrollArea, Sense, Ui,
    vec2,
};
use factorio_launcher_core::{
    APP_NAME, DataDir, FactorioInstall, InstallSource, Profile, ProfileStore, SaveFile, Settings,
    factorio, format, os, paths::DATA_DIR_ENV,
};

use crate::{
    skin::Backdrop,
    theme::{self, color},
    widgets::{
        self, FButton, ProfileItem, TabbedPane, deep_panel, dialog, dialog_body, dialog_buttons,
        heading, text_field, weak,
    },
};

/// 詳細のタブ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Mods,
    Saves,
    Settings,
}

/// 開いているダイアログ。
enum Dialog {
    Create {
        name: String,
        error: Option<String>,
        focused: bool,
    },
    Duplicate {
        source: Profile,
        name: String,
        error: Option<String>,
        focused: bool,
    },
    Delete {
        profile: Profile,
        save_count: usize,
    },
    Settings {
        exe: String,
        error: Option<String>,
    },
    Error(String),
}

/// ダイアログでの操作の結果。描画が終わってから反映する。
enum DialogAction {
    Keep,
    Close,
    Create(String),
    Duplicate(Profile, String),
    Delete(Profile),
    SaveSettings(String),
    /// ダイアログを開いたままフォルダを開く
    OpenFolder(PathBuf),
}

pub struct LauncherApp {
    data_dir: DataDir,
    store: ProfileStore,
    settings: Settings,
    /// 設定で手動指定した Factorio（指定がないか、その場所にないときは `None`）
    manual_install: Option<FactorioInstall>,
    /// 自動で見つけた Factorio（手動指定とは別に持ち、設定ダイアログに並べる）
    detected: Vec<FactorioInstall>,
    profiles: Vec<Profile>,
    selected: Option<String>,
    /// 選択中のプロファイルのセーブ一覧（選択を変えたときに読み直す）
    saves: Result<Vec<SaveFile>, String>,
    tab: Tab,
    /// 設定タブの名前欄。（プロファイル ID, 入力中の名前）
    rename: Option<(String, String)>,
    dialog: Option<Dialog>,
}

impl LauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);

        let mut errors = Vec::new();
        let data_dir = DataDir::resolve().unwrap_or_else(|e| {
            errors.push(e.to_string());
            DataDir::at("factorio-launcher-data")
        });
        if let Err(e) = data_dir.ensure() {
            errors.push(e.to_string());
        }
        let settings = Settings::load(&data_dir.settings_file()).unwrap_or_else(|e| {
            errors.push(e.to_string());
            Settings::default()
        });

        let mut app = Self {
            store: ProfileStore::new(data_dir.profiles_dir()),
            data_dir,
            manual_install: None,
            detected: Vec::new(),
            profiles: Vec::new(),
            selected: settings.last_profile.clone(),
            settings,
            saves: Ok(Vec::new()),
            tab: Tab::Mods,
            rename: None,
            dialog: None,
        };
        app.detect_factorio();
        app.reload_profiles();
        if !errors.is_empty() {
            app.dialog = Some(Dialog::Error(errors.join("\n")));
        }
        app
    }

    // -----------------------------------------------------------------------
    // 状態の更新

    fn detect_factorio(&mut self) {
        self.manual_install = self
            .settings
            .factorio_exe
            .as_deref()
            .and_then(|exe| FactorioInstall::from_exe(exe, InstallSource::Manual).ok());
        self.detected = factorio::detect_auto();
    }

    /// 使う Factorio。手動指定が有効ならそれ、なければ最初に見つかったもの。
    fn active_install(&self) -> Option<&FactorioInstall> {
        self.manual_install.as_ref().or(self.detected.first())
    }

    /// 手動指定したのに、その場所に Factorio がない。
    fn manual_exe_missing(&self) -> bool {
        self.settings.factorio_exe.is_some() && self.manual_install.is_none()
    }

    fn reload_profiles(&mut self) {
        match self.store.list() {
            Ok(list) => {
                self.profiles = list.profiles;
                if !list.broken.is_empty() {
                    let messages: Vec<_> = list.broken.iter().map(ToString::to_string).collect();
                    self.show_error(format!(
                        "読み込めなかったプロファイルがあります。\n{}",
                        messages.join("\n")
                    ));
                }
            }
            Err(e) => self.show_error(e.to_string()),
        }
        let still_exists = self
            .selected
            .as_ref()
            .is_some_and(|id| self.profiles.iter().any(|p| &p.id == id));
        if !still_exists {
            self.selected = self.profiles.first().map(|p| p.id.clone());
        }
        self.reload_saves();
    }

    fn reload_saves(&mut self) {
        self.saves = match self.selected_profile() {
            Some(profile) => profile.saves().map_err(|e| e.to_string()),
            None => Ok(Vec::new()),
        };
    }

    fn selected_profile(&self) -> Option<&Profile> {
        let id = self.selected.as_ref()?;
        self.profiles.iter().find(|p| &p.id == id)
    }

    fn select(&mut self, id: String) {
        if self.selected.as_ref() == Some(&id) {
            return;
        }
        self.selected = Some(id.clone());
        self.reload_saves();
        self.settings.last_profile = Some(id);
        self.save_settings();
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.settings.save(&self.data_dir.settings_file()) {
            self.show_error(e.to_string());
        }
    }

    fn show_error(&mut self, message: String) {
        self.dialog = Some(Dialog::Error(message));
    }

    fn open_folder(&mut self, path: &Path) {
        if let Err(e) = os::open_folder(path) {
            self.show_error(e.to_string());
        }
    }

    // -----------------------------------------------------------------------
    // 画面

    fn title_bar(&mut self, ui: &mut Ui) {
        widgets::title_bar(ui, APP_NAME, true, |ui| {
            if ui.add(FButton::new("設定")).clicked() {
                self.dialog = Some(Dialog::Settings {
                    exe: self
                        .settings
                        .factorio_exe
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default(),
                    error: None,
                });
            }
        });
    }

    fn profile_column(&mut self, ui: &mut Ui) {
        // ボタンの行（高さ 28）と、くぼみの縁・間隔のぶんを残す
        let button_row = ui.spacing().interact_size.y + 16.0;
        let list_height = (ui.available_height() - button_row).max(80.0);
        let mut clicked = None;
        deep_panel(ui, Backdrop::Frame, 0, |ui| {
            ScrollArea::vertical()
                .max_height(list_height)
                .auto_shrink(false)
                .show(ui, |ui| {
                    // Factorio のリストと同じく、項目は隙間なく並べる
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if self.profiles.is_empty() {
                        ui.add_space(12.0);
                        ui.vertical_centered(|ui| {
                            ui.label(weak("まだプロファイルがありません"));
                        });
                    }
                    for profile in &self.profiles {
                        let detail = match profile.meta.last_played_at {
                            Some(ts) => format!("最終プレイ {}", format::local_datetime(ts)),
                            None => {
                                format!("作成 {}", format::local_datetime(profile.meta.created_at))
                            }
                        };
                        let item = ProfileItem {
                            id: &profile.id,
                            name: profile.name(),
                            detail,
                            selected: self.selected.as_ref() == Some(&profile.id),
                        };
                        if ui.add(item).clicked() {
                            clicked = Some(profile.id.clone());
                        }
                    }
                });
        });
        if let Some(id) = clicked {
            self.select(id);
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.add(FButton::confirm("新規作成")).clicked() {
                self.dialog = Some(Dialog::Create {
                    name: String::new(),
                    error: None,
                    focused: false,
                });
            }
            let selected = self.selected_profile().cloned();
            if ui
                .add_enabled(selected.is_some(), FButton::new("複製"))
                .clicked()
                && let Some(source) = selected.clone()
            {
                self.dialog = Some(Dialog::Duplicate {
                    name: format!("{} のコピー", source.name()),
                    source,
                    error: None,
                    focused: false,
                });
            }
            if ui
                .add_enabled(selected.is_some(), FButton::danger("削除"))
                .clicked()
                && let Some(profile) = selected
            {
                let save_count = profile.saves().map(|s| s.len()).unwrap_or(0);
                self.dialog = Some(Dialog::Delete {
                    profile,
                    save_count,
                });
            }
        });
    }

    fn details(&mut self, ui: &mut Ui) {
        let Some(profile) = self.selected_profile().cloned() else {
            self.empty_state(ui);
            return;
        };

        // くぼんだパネルの上に、プロファイルの名前とタブを並べる（Factorio のタブ付きの画面と同じ組み方）
        deep_panel(ui, Backdrop::Frame, 0, |ui| {
            ui.set_min_size(ui.available_size());
            Frame::NONE.inner_margin(12).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                    widgets::paint_profile_icon(
                        ui,
                        rect,
                        profile.name(),
                        widgets::icon_color(&profile.id),
                    );
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        widgets::title(ui, profile.name());
                        let played = profile.meta.last_played_at.map_or_else(
                            || "まだ遊んでいません".to_owned(),
                            |ts| format!("最終プレイ {}", format::local_datetime(ts)),
                        );
                        ui.label(weak(format!(
                            "作成 {}　·　{played}",
                            format::local_datetime(profile.meta.created_at)
                        )));
                    });
                });
            });

            let mut pane = TabbedPane::begin(ui);
            let tab_changed = pane.tabs(
                ui,
                &mut self.tab,
                &[
                    (Tab::Mods, "Mod"),
                    (Tab::Saves, "セーブ"),
                    (Tab::Settings, "設定"),
                ],
            );
            // 外でセーブが増えていることがあるので、タブを開くたびに読み直す
            if tab_changed && self.tab == Tab::Saves {
                self.reload_saves();
            }
            pane.content(ui, |ui| match self.tab {
                Tab::Mods => self.mods_tab(ui),
                Tab::Saves => self.saves_tab(ui, &profile),
                Tab::Settings => self.profile_settings_tab(ui, &profile),
            });
        });
    }

    fn empty_state(&mut self, ui: &mut Ui) {
        deep_panel(ui, Backdrop::Frame, 12, |ui| {
            ui.set_min_size(ui.available_size());
            ui.add_space(ui.available_height() * 0.3);
            ui.vertical_centered(|ui| {
                widgets::title(ui, "プロファイルを作りましょう");
                ui.add_space(4.0);
                ui.label(weak(
                    "プロファイルごとに Mod・セーブ・Mod 設定が分かれます。\nバニラ用、Mod パック用など、遊び方ごとに作ってください。",
                ));
                ui.add_space(12.0);
                if ui.add(FButton::confirm("新規作成").forward()).clicked() {
                    self.dialog = Some(Dialog::Create {
                        name: String::new(),
                        error: None,
                        focused: false,
                    });
                }
            });
        });
    }

    fn mods_tab(&self, ui: &mut Ui) {
        heading(ui, "組み込み Mod");
        match self.active_install() {
            Some(install) => {
                egui::Grid::new("builtin_mods")
                    .num_columns(3)
                    .spacing(vec2(24.0, 6.0))
                    .show(ui, |ui| {
                        builtin_mod_row(ui, "base", "本体", true);
                        for name in factorio::EXPANSION_MODS {
                            builtin_mod_row(ui, name, "拡張", install.has_expansion(name));
                        }
                    });
            }
            None => {
                ui.label(weak("Factorio が見つからないため表示できません"));
            }
        }
        ui.add_space(12.0);
        heading(ui, "Mod");
        ui.label(weak(
            "Mod の追加・有効/無効の切り替え・Mod Portal からのダウンロードは今後のバージョンで対応します。",
        ));
    }

    fn saves_tab(&mut self, ui: &mut Ui, profile: &Profile) {
        let mut reload = false;
        let mut open = false;
        ui.horizontal(|ui| {
            heading(ui, "セーブ");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                open = ui.add(FButton::new("フォルダを開く")).clicked();
                reload = ui.add(FButton::new("再読み込み")).clicked();
            });
        });
        ui.add_space(8.0);
        match &self.saves {
            Err(e) => {
                ui.colored_label(color::ERROR, e);
            }
            Ok(saves) if saves.is_empty() => {
                ui.label(weak(
                    "セーブはまだありません。このプロファイルで遊ぶと、ここにセーブが並びます。",
                ));
            }
            Ok(saves) => {
                // くぼみの縁が下の面の余白に収まるよう、高さを少し残す
                let height = (ui.available_height() - 4.0).max(60.0);
                deep_panel(ui, Backdrop::Shallow, 8, |ui| {
                    ScrollArea::vertical()
                        .max_height(height - 16.0)
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            egui::Grid::new("saves")
                                .num_columns(3)
                                .spacing(vec2(24.0, 6.0))
                                .striped(true)
                                .show(ui, |ui| {
                                    ui.label(weak("名前"));
                                    ui.label(weak("更新日時"));
                                    ui.label(weak("サイズ"));
                                    ui.end_row();
                                    for save in saves {
                                        ui.label(&save.name);
                                        ui.label(
                                            save.modified
                                                .map(format::local_datetime)
                                                .unwrap_or_default(),
                                        );
                                        ui.label(format::file_size(save.size));
                                        ui.end_row();
                                    }
                                });
                        });
                });
            }
        }
        if open {
            self.open_folder(&profile.saves_dir());
        }
        if reload {
            self.reload_saves();
        }
    }

    fn profile_settings_tab(&mut self, ui: &mut Ui, profile: &Profile) {
        if self.rename.as_ref().is_none_or(|(id, _)| id != &profile.id) {
            self.rename = Some((profile.id.clone(), profile.name().to_owned()));
        }
        let mut rename_to = None;

        heading(ui, "名前");
        if let Some((_, name)) = &mut self.rename {
            ui.horizontal(|ui| {
                let edit = text_field(ui, name, "", 320.0);
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let changed = name.trim() != profile.name();
                if (ui.add_enabled(changed, FButton::new("変更")).clicked() || enter) && changed {
                    rename_to = Some(name.clone());
                }
            });
        }

        ui.add_space(12.0);
        heading(ui, "フォルダ");
        ui.label(weak(profile.dir.display().to_string()));
        let open = ui.add(FButton::new("フォルダを開く")).clicked();

        if let Some(new_name) = rename_to {
            let mut renamed = profile.clone();
            match self.store.rename(&mut renamed, &new_name) {
                Ok(()) => self.reload_profiles(),
                Err(e) => self.show_error(e.to_string()),
            }
            self.rename = None;
        }
        if open {
            self.open_folder(&profile.dir);
        }
    }

    /// 下の行。Factorio のダイアログの下の行と同じく、つまみの縦縞の右に決定（プレイ）ボタンを置く。
    fn bottom_bar(&mut self, ui: &mut Ui) {
        let height = 40.0;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled(
                    false,
                    FButton::confirm("プレイ")
                        .forward()
                        .large()
                        .min_size(vec2(220.0, height)),
                )
                .on_disabled_hover_text("ゲームの起動は次のマイルストーン（M3）で対応します");

                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    // 使う Factorio の詳細は設定ダイアログに出す。ここには遊べない理由だけを出す
                    if self.active_install().is_none() {
                        ui.colored_label(
                            color::WARNING,
                            "Factorio が見つかりません。右上の「設定」で場所を指定してください",
                        );
                    }
                    let width = ui.available_width();
                    if width > 8.0 {
                        widgets::drag_filler(ui, vec2(width, height), true);
                    }
                });
            });
        });
    }

    /// 設定ダイアログに出す、いま使っている Factorio。
    fn factorio_status(&self, ui: &mut Ui) {
        match self.active_install() {
            Some(install) => {
                ui.label(
                    RichText::new(format!("使用中: Factorio {}", install.summary()))
                        .color(color::HEADING),
                );
                ui.label(weak(install.exe.display().to_string()).small());
            }
            None => {
                ui.colored_label(color::WARNING, "Factorio が見つかりません");
            }
        }
        if self.manual_exe_missing() {
            ui.colored_label(
                color::WARNING,
                RichText::new(
                    "指定した factorio.exe が見つからないため、自動で見つけたものを使っています",
                )
                .small(),
            );
        }
    }

    // -----------------------------------------------------------------------
    // ダイアログ

    fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut current) = self.dialog.take() else {
            return;
        };
        let action = match &mut current {
            Dialog::Create {
                name,
                error,
                focused,
            } => name_dialog(
                ctx,
                ("新しいプロファイル", "作成"),
                name,
                error.as_deref(),
                focused,
                DialogAction::Create,
            ),
            Dialog::Duplicate {
                source,
                name,
                error,
                focused,
            } => name_dialog(
                ctx,
                ("プロファイルの複製", "複製"),
                name,
                error.as_deref(),
                focused,
                |name| DialogAction::Duplicate(source.clone(), name),
            ),
            Dialog::Delete {
                profile,
                save_count,
            } => delete_dialog(ctx, profile, *save_count),
            Dialog::Settings { exe, error } => self.settings_dialog(ctx, exe, error.as_deref()),
            Dialog::Error(message) => error_dialog(ctx, message),
        };

        match action {
            DialogAction::Keep => self.dialog = Some(current),
            DialogAction::Close => {}
            DialogAction::OpenFolder(path) => {
                self.dialog = Some(current);
                self.open_folder(&path);
            }
            DialogAction::Create(name) => match self.store.create(&name) {
                Ok(profile) => self.after_created(profile),
                Err(e) => {
                    if let Dialog::Create { error, .. } = &mut current {
                        *error = Some(e.to_string());
                    }
                    self.dialog = Some(current);
                }
            },
            DialogAction::Duplicate(source, name) => match self.store.duplicate(&source, &name) {
                Ok(profile) => self.after_created(profile),
                Err(e) => {
                    if let Dialog::Duplicate { error, .. } = &mut current {
                        *error = Some(e.to_string());
                    }
                    self.dialog = Some(current);
                }
            },
            DialogAction::Delete(profile) => {
                if let Err(e) = self.store.delete(&profile) {
                    self.show_error(e.to_string());
                }
                self.reload_profiles();
            }
            DialogAction::SaveSettings(exe) => {
                let exe = exe.trim().trim_matches('"');
                let validated = if exe.is_empty() {
                    Ok(None)
                } else {
                    FactorioInstall::from_exe(exe.as_ref(), InstallSource::Manual)
                        .map(|install| Some(install.exe))
                };
                match validated {
                    Ok(path) => {
                        self.settings.factorio_exe = path;
                        self.save_settings();
                        self.detect_factorio();
                    }
                    Err(e) => {
                        if let Dialog::Settings { error, .. } = &mut current {
                            *error = Some(e.to_string());
                        }
                        self.dialog = Some(current);
                    }
                }
            }
        }
    }

    fn after_created(&mut self, profile: Profile) {
        self.reload_profiles();
        self.tab = Tab::Mods;
        self.select(profile.id);
    }

    fn settings_dialog(
        &self,
        ctx: &egui::Context,
        exe: &mut String,
        error: Option<&str>,
    ) -> DialogAction {
        let mut open_data_dir = false;
        let ((closed, saved), close) = dialog(ctx, "settings", "設定", 560.0, |ui| {
            dialog_body(ui, |ui| {
                heading(ui, "Factorio 本体");
                self.factorio_status(ui);
                ui.add_space(6.0);
                ui.label(weak("factorio.exe の場所。空欄なら自動で探します。"));
                text_field(
                    ui,
                    exe,
                    r"例: D:\Games\Factorio\bin\x64\factorio.exe",
                    f32::INFINITY,
                );
                if let Some(error) = error {
                    ui.colored_label(color::ERROR, error);
                }

                let detected = &self.detected;
                ui.add_space(4.0);
                if detected.is_empty() {
                    ui.label(weak("自動では見つかりませんでした"));
                } else {
                    ui.label(weak("見つかった Factorio:"));
                    for install in detected {
                        ui.horizontal(|ui| {
                            if ui.add(FButton::new("使う")).clicked() {
                                *exe = install.exe.display().to_string();
                            }
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(install.summary());
                                ui.label(weak(install.exe.display().to_string()).small());
                            });
                        });
                    }
                }

                ui.add_space(12.0);
                heading(ui, "データフォルダ");
                ui.label(weak("プロファイルと Mod のキャッシュを置く場所です。"));
                ui.horizontal(|ui| {
                    ui.label(self.data_dir.root().display().to_string());
                    open_data_dir = ui.add(FButton::new("開く")).clicked();
                });
                if self.data_dir.is_overridden() {
                    ui.colored_label(
                        color::WARNING,
                        RichText::new(format!("環境変数 {DATA_DIR_ENV} で場所を変えています"))
                            .small(),
                    );
                }
            });
            dialog_buttons(
                ui,
                Some(FButton::danger("閉じる")),
                FButton::confirm("保存"),
            )
        });
        if open_data_dir {
            DialogAction::OpenFolder(self.data_dir.root().to_owned())
        } else if saved {
            DialogAction::SaveSettings(exe.clone())
        } else {
            close_or_keep(closed || close)
        }
    }
}

fn close_or_keep(close: bool) -> DialogAction {
    if close {
        DialogAction::Close
    } else {
        DialogAction::Keep
    }
}

/// 組み込み Mod の表の 1 行（Grid の中で使う）。
fn builtin_mod_row(ui: &mut Ui, name: &str, kind: &str, installed: bool) {
    let (text, text_color) = if installed {
        ("導入済み", color::SUCCESS)
    } else {
        ("未導入", color::TEXT_WEAK)
    };
    ui.label(name);
    ui.label(weak(kind));
    ui.colored_label(text_color, text);
    ui.end_row();
}

/// 名前を入力するダイアログ（作成・複製）。決定されたら `on_submit` で結果を作る。
fn name_dialog(
    ctx: &egui::Context,
    (title, confirm): (&str, &str),
    name: &mut String,
    error: Option<&str>,
    focused: &mut bool,
    on_submit: impl FnOnce(String) -> DialogAction,
) -> DialogAction {
    let ((cancelled, submitted), close) = dialog(ctx, "name", title, 420.0, |ui| {
        let enter = dialog_body(ui, |ui| {
            ui.label("名前");
            let edit = text_field(ui, name, "例: Krastorio 2", f32::INFINITY);
            if !*focused {
                edit.request_focus();
                *focused = true;
            }
            if let Some(error) = error {
                ui.colored_label(color::ERROR, error);
            }
            edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
        });
        let (cancelled, submitted) = dialog_buttons(
            ui,
            Some(FButton::danger("キャンセル")),
            FButton::confirm(confirm),
        );
        (cancelled, submitted || enter)
    });
    if submitted {
        on_submit(name.clone())
    } else {
        close_or_keep(cancelled || close)
    }
}

fn delete_dialog(ctx: &egui::Context, profile: &Profile, save_count: usize) -> DialogAction {
    let ((cancelled, confirmed), close) =
        dialog(ctx, "delete", "プロファイルの削除", 440.0, |ui| {
            dialog_body(ui, |ui| {
                ui.label(format!("「{}」を削除しますか？", profile.name()));
                ui.add_space(4.0);
                let saves = if save_count == 0 {
                    "Mod や設定を含め".to_owned()
                } else {
                    format!("セーブ {save_count} 個を含め")
                };
                ui.colored_label(
                    color::WARNING,
                    format!("{saves}、フォルダごと削除します。元に戻せません。"),
                );
                ui.label(weak(profile.dir.display().to_string()).small());
            });
            dialog_buttons(
                ui,
                Some(FButton::new("キャンセル")),
                FButton::danger("削除する"),
            )
        });
    if confirmed {
        DialogAction::Delete(profile.clone())
    } else {
        close_or_keep(cancelled || close)
    }
}

fn error_dialog(ctx: &egui::Context, message: &str) -> DialogAction {
    let ((_, ok), close) = dialog(ctx, "error", "エラー", 440.0, |ui| {
        dialog_body(ui, |ui| {
            ui.colored_label(color::ERROR, message);
        });
        dialog_buttons(ui, None, FButton::new("OK"))
    });
    close_or_keep(ok || close)
}

impl eframe::App for LauncherApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        // ウィンドウ全体を Factorio のウィンドウの地にする。パネルは地を塗らずに上に重ねる。
        // くぼんだパネルの縁は外側 4 ポイントに描くので、パネルの余白はどこも 4 以上にする
        widgets::paint_window(ui, ui.max_rect());
        Panel::top("title_bar")
            .frame(widgets::plain_frame(Margin {
                left: 12,
                right: 12,
                top: 8,
                bottom: 4,
            }))
            .show_separator_line(false)
            .show(ui, |ui| self.title_bar(ui));
        Panel::bottom("bottom_bar")
            .frame(widgets::plain_frame(Margin {
                left: 12,
                right: 12,
                top: 8,
                bottom: 12,
            }))
            .show_separator_line(false)
            .show(ui, |ui| self.bottom_bar(ui));
        Panel::left("profiles")
            .frame(widgets::plain_frame(Margin {
                left: 12,
                right: 6,
                top: 8,
                bottom: 4,
            }))
            .resizable(false)
            .exact_size(320.0)
            .show_separator_line(false)
            .show(ui, |ui| self.profile_column(ui));
        CentralPanel::default()
            .frame(widgets::plain_frame(Margin {
                left: 6,
                right: 12,
                top: 8,
                bottom: 4,
            }))
            .show(ui, |ui| self.details(ui));

        self.show_dialog(ui.ctx());
    }
}
