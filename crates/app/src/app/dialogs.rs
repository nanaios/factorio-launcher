//! ダイアログ。

use std::path::{Path, PathBuf};

use eframe::egui::{self, Key, RichText, ScrollArea, TextStyle, vec2};
use factorio_launcher_core::{
    FactorioInstall, InstallSource, LaunchTarget, PlayEntry, Profile, Result, SaveFile, Server,
    format,
    import::ImportOptions,
    mods::{Plan, ProfileMods, cache::CacheUsage},
    os,
    paths::DATA_DIR_ENV,
    portal::Credentials,
    profile, saves, server, update,
};

use super::{LauncherApp, Tab, actions::PlanTarget};
use crate::{
    skin::Backdrop,
    theme::color,
    widgets::{
        FButton, checkbox, deep_panel, dialog, dialog_body, dialog_buttons, heading, list_row,
        password_field, progress_bar, text_field, weak,
    },
};

/// サーバーを登録するダイアログに出す、最近つないだサーバーの数。
const MAX_RECENT_SERVERS: usize = 4;

/// 開いているダイアログ。
pub(super) enum Dialog {
    Create(NameForm),
    Duplicate {
        source: Profile,
        form: NameForm,
    },
    Delete {
        profile: Profile,
        save_count: usize,
    },
    Import(ImportForm),
    FromSave {
        save: PathBuf,
        form: NameForm,
    },
    ConfirmPlan {
        target: PlanTarget,
        plan: Plan,
    },
    RemoveMod {
        name: String,
        title: String,
    },
    FromServer {
        server: Server,
        form: NameForm,
    },
    CopyEntry {
        entry: PlayEntry,
        /// コピー先の候補（今のプロファイルを除く）
        targets: Vec<Profile>,
        selected: usize,
    },
    DeleteSave {
        save: SaveFile,
    },
    Server(ServerForm),
    DeleteServer {
        profile: Profile,
        server: Server,
    },
    PlayAnyway {
        profile: Profile,
        target: LaunchTarget,
        problems: Vec<String>,
    },
    GameFailed {
        code: i32,
        log: PathBuf,
    },
    Settings(SettingsForm),
    Error(String),
}

/// 名前の入力欄。
#[derive(Default)]
pub(super) struct NameForm {
    name: String,
    error: Option<String>,
    focused: bool,
}

impl NameForm {
    fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// 名前を確かめる。だめなら入力欄の下に理由を出す。
    fn validate(&mut self) -> Option<String> {
        match profile::validate_name(&self.name) {
            Ok(name) => Some(name),
            Err(e) => {
                self.error = Some(e.to_string());
                None
            }
        }
    }

    /// 入力欄を描く。Enter で決定されたら `true`。
    fn ui(&mut self, ui: &mut egui::Ui) -> bool {
        ui.label("名前");
        let edit = text_field(ui, &mut self.name, "例: Krastorio 2", f32::INFINITY);
        if !self.focused {
            edit.request_focus();
            self.focused = true;
        }
        if let Some(error) = &self.error {
            ui.colored_label(color::ERROR, error);
        }
        edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
    }
}

/// サーバーの登録と編集の入力欄。
pub(super) struct ServerForm {
    profile: Profile,
    /// 編集しているサーバーの、変える前のアドレス。登録するときは `None`
    editing: Option<String>,
    name: String,
    address: String,
    password: String,
    /// Factorio で最近つないだサーバーのうち、まだ登録していないもの
    recent: Vec<String>,
    error: Option<String>,
    focused: bool,
}

/// 既存の Factorio のデータから取り込むものの選択。
pub(super) struct ImportForm {
    /// `None` なら新しいプロファイルを作る
    target: Option<Profile>,
    form: NameForm,
    mods: bool,
    mod_count: usize,
    saves: Vec<(SaveFile, bool)>,
}

pub(super) struct SettingsForm {
    exe: String,
    error: Option<String>,
    check_updates: bool,
    /// Mod Portal にログインしている人
    username: Option<String>,
    cache: CacheUsage,
}

/// ダイアログでの操作の結果。描画が終わってから反映する。
enum Action {
    Keep,
    Close,
    /// 閉じてから行う
    Run(Box<dyn FnOnce(&mut LauncherApp)>),
    /// 開いたまま行う
    KeepAnd(Box<dyn FnOnce(&mut LauncherApp)>),
}

impl Action {
    fn run(f: impl FnOnce(&mut LauncherApp) + 'static) -> Self {
        Self::Run(Box::new(f))
    }

    fn keep_and(f: impl FnOnce(&mut LauncherApp) + 'static) -> Self {
        Self::KeepAnd(Box::new(f))
    }

    fn close_or_keep(close: bool) -> Self {
        if close { Self::Close } else { Self::Keep }
    }
}

impl Dialog {
    pub fn create() -> Self {
        Self::Create(NameForm::default())
    }

    pub fn duplicate(source: Profile) -> Self {
        Self::Duplicate {
            form: NameForm::new(format!("{} のコピー", source.name())),
            source,
        }
    }

    pub fn from_save(save: &SaveFile) -> Self {
        Self::FromSave {
            form: NameForm::new(&save.name),
            save: save.path.clone(),
        }
    }

    pub fn from_server(server: Server) -> Self {
        Self::FromServer {
            form: NameForm::new(&server.name),
            server,
        }
    }

    pub fn edit_server(profile: Profile, server: &Server) -> Self {
        Self::Server(ServerForm {
            profile,
            editing: Some(server.address.clone()),
            name: server.name.clone(),
            address: server.address.clone(),
            password: server.password.clone(),
            recent: Vec::new(),
            error: None,
            focused: false,
        })
    }

    pub fn copy_entry(entry: PlayEntry, current: &str, profiles: &[Profile]) -> Self {
        Self::CopyEntry {
            entry,
            targets: profiles
                .iter()
                .filter(|p| p.id != current)
                .cloned()
                .collect(),
            selected: 0,
        }
    }
}

impl LauncherApp {
    pub(super) fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut current) = self.dialog.take() else {
            return;
        };
        let action = match &mut current {
            Dialog::Create(form) => self.create_dialog(ctx, form),
            Dialog::Duplicate { source, form } => {
                let source = source.clone();
                name_dialog(
                    ctx,
                    ("プロファイルの複製", "複製"),
                    None,
                    form,
                    |name| Action::run(move |app| app.duplicate_profile(source, name)),
                )
            }
            Dialog::FromSave { save, form } => {
                let save = save.clone();
                let note = "このセーブをコピーし、使っている Mod を入れたプロファイルを作ります。";
                name_dialog(
                    ctx,
                    ("セーブからプロファイルを作る", "次へ"),
                    Some(note),
                    form,
                    |name| Action::run(move |app| app.create_from_save(name, save)),
                )
            }
            Dialog::Delete {
                profile,
                save_count,
            } => delete_dialog(ctx, profile, *save_count),
            Dialog::Import(form) => import_dialog(ctx, form),
            Dialog::ConfirmPlan { target, plan } => plan_dialog(ctx, target, plan),
            Dialog::RemoveMod { name, title } => remove_mod_dialog(ctx, name, title),
            Dialog::FromServer { server, form } => {
                let server = server.clone();
                let note = "このサーバーを登録した、Mod のない新しいプロファイルを作ります。つなぐときに Factorio の「MOD をサーバーと同期」を選ぶと、サーバーと同じ Mod が入ります。";
                name_dialog(
                    ctx,
                    ("サーバー用のプロファイルを作る", "作成"),
                    Some(note),
                    form,
                    |name| Action::run(move |app| app.create_for_server(&name, &server)),
                )
            }
            Dialog::CopyEntry {
                entry,
                targets,
                selected,
            } => copy_entry_dialog(ctx, entry, targets, selected),
            Dialog::DeleteSave { save } => delete_save_dialog(ctx, save),
            Dialog::Server(form) => server_dialog(ctx, form),
            Dialog::DeleteServer { profile, server } => delete_server_dialog(ctx, profile, server),
            Dialog::PlayAnyway {
                profile,
                target,
                problems,
            } => play_anyway_dialog(ctx, profile, target, problems),
            Dialog::GameFailed { code, log } => game_failed_dialog(ctx, *code, log),
            Dialog::Settings(form) => self.settings_dialog(ctx, form),
            Dialog::Error(message) => error_dialog(ctx, message),
        };
        match action {
            Action::Keep => self.dialog = Some(current),
            Action::Close => {}
            Action::Run(f) => f(self),
            Action::KeepAnd(f) => {
                self.dialog = Some(current);
                f(self);
            }
        }
    }

    /// 前の処理が終わるのを待つ間の表示。
    pub(super) fn show_progress(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.foreground else {
            return;
        };
        let progress = job.progress();
        let cancelling = job.is_cancelled();
        let (cancel, _) = dialog(ctx, "progress", &job.title, 440.0, |ui| {
            dialog_body(ui, |ui| {
                let text = if cancelling {
                    "中止しています"
                } else if progress.text.is_empty() {
                    "お待ちください"
                } else {
                    &progress.text
                };
                ui.add(egui::Label::new(text).truncate());
                ui.add_space(6.0);
                progress_bar(ui, progress.fraction);
                ui.add_space(4.0);
            });
            ui.add_space(8.0);
            ui.add_enabled(!cancelling, FButton::danger("中止").back())
                .clicked()
        });
        if cancel {
            job.cancel();
        }
    }

    fn create_dialog(&self, ctx: &egui::Context, form: &mut NameForm) -> Action {
        let has_main = self.can_import();
        let ((cancelled, submitted, import), close) =
            dialog(ctx, "name", "新しいプロファイル", 420.0, |ui| {
                let (enter, import) = dialog_body(ui, |ui| {
                    let enter = form.ui(ui);
                    let mut import = false;
                    if has_main {
                        ui.add_space(8.0);
                        ui.label(weak(
                            "ランチャーを使わずに遊んでいたときの Mod やセーブからも作れます。",
                        ));
                        import = ui.add(FButton::new("今の Factorio から取り込む")).clicked();
                    }
                    (enter, import)
                });
                let (cancelled, submitted) = dialog_buttons(
                    ui,
                    Some(FButton::danger("キャンセル")),
                    FButton::confirm("作成"),
                );
                (cancelled, submitted || enter, import)
            });
        if import {
            return Action::run(|app| app.open_import_dialog(None));
        }
        if submitted {
            return match form.validate() {
                Some(name) => Action::run(move |app| {
                    let result = app.store.create(&name);
                    app.after_created(result, Tab::Mods);
                }),
                None => Action::Keep,
            };
        }
        Action::close_or_keep(cancelled || close)
    }

    /// 取り込みのダイアログを開く。`target` がなければ新しいプロファイルを作る。
    pub(super) fn open_import_dialog(&mut self, target: Option<Profile>) {
        let Some(main) = &self.main else {
            return;
        };
        let saves = match main.saves() {
            Ok(saves) => saves,
            Err(e) => return self.show_error(e.to_string()),
        };
        let mod_count = ProfileMods::load_dir(&main.mods_dir(), self.active_install())
            .map_or(0, |mods| mods.mods().len());
        let is_new = target.is_none();
        self.dialog = Some(Dialog::Import(ImportForm {
            target,
            form: NameForm::new("今の Factorio"),
            mods: is_new,
            mod_count,
            saves: saves
                .into_iter()
                .map(|save| {
                    // 今あるプロファイルに足すときは、ほしいものだけを選んでもらう
                    let checked = is_new && !save.is_autosave();
                    (save, checked)
                })
                .collect(),
        }));
    }

    /// サーバーを登録するダイアログを開く。
    pub(super) fn open_add_server_dialog(&mut self, profile: Profile) {
        let mut recent = server::recent_addresses(&self.data_dir, self.main.as_ref());
        recent.retain(|address| {
            let servers = &profile.meta.servers;
            !servers
                .iter()
                .any(|s| s.address.eq_ignore_ascii_case(address))
        });
        recent.truncate(MAX_RECENT_SERVERS);
        self.dialog = Some(Dialog::Server(ServerForm {
            profile,
            editing: None,
            name: String::new(),
            address: String::new(),
            password: String::new(),
            recent,
            error: None,
            focused: false,
        }));
    }

    pub(super) fn open_settings_dialog(&mut self) {
        let mods_dirs: Vec<PathBuf> = self.profiles.iter().map(Profile::mods_dir).collect();
        self.dialog = Some(Dialog::Settings(SettingsForm {
            exe: self
                .settings
                .factorio_exe
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            error: None,
            check_updates: self.settings.check_updates,
            username: Credentials::find(&self.data_dir, self.main.as_ref()).map(|c| c.username),
            cache: self
                .cache
                .usage(mods_dirs.iter().map(PathBuf::as_path))
                .unwrap_or_default(),
        }));
    }

    /// 設定ダイアログに出す、いま使っている Factorio。
    fn factorio_status(&self, ui: &mut egui::Ui) {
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

    fn settings_dialog(&self, ctx: &egui::Context, form: &mut SettingsForm) -> Action {
        let mut open_data_dir = false;
        let mut clean_cache = false;
        let mut check_now = false;
        let ((closed, saved), close) = dialog(ctx, "settings", "設定", 560.0, |ui| {
            dialog_body(ui, |ui| {
                heading(ui, "Factorio 本体");
                self.factorio_status(ui);
                ui.add_space(4.0);
                ui.label(weak("factorio.exe の場所。空欄なら自動で探します。"));
                ui.horizontal(|ui| {
                    let width = ui.available_width() - 88.0;
                    text_field(
                        ui,
                        &mut form.exe,
                        r"例: D:\Games\Factorio\bin\x64\factorio.exe",
                        width - 12.0,
                    );
                    if ui.add(FButton::new("参照")).clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .set_title("factorio.exe を選ぶ")
                            .add_filter("実行ファイル", &["exe"])
                            .pick_file()
                    {
                        form.exe = path.display().to_string();
                    }
                });
                if let Some(error) = &form.error {
                    ui.colored_label(color::ERROR, error);
                }
                detected_list(ui, &self.detected, &mut form.exe);

                ui.add_space(8.0);
                heading(ui, "Mod Portal");
                match &form.username {
                    Some(name) => ui.label(format!("{name} としてログインしています")),
                    None => ui.label(weak(
                        "ログインしていません。Factorio を起動して、ゲーム内の Mod 画面でログインしてください。",
                    )),
                };

                ui.add_space(8.0);
                heading(ui, "データフォルダ");
                ui.horizontal(|ui| {
                    // 長いパスでボタンが押し出されないようにする
                    let path = self.data_dir.root().display().to_string();
                    ui.scope(|ui| {
                        ui.set_max_width(ui.available_width() - 56.0);
                        ui.add(egui::Label::new(path).truncate());
                    });
                    open_data_dir = ui.add(FButton::new("開く").small()).clicked();
                });
                if self.data_dir.is_overridden() {
                    ui.colored_label(
                        color::WARNING,
                        RichText::new(format!("環境変数 {DATA_DIR_ENV} で場所を変えています"))
                            .small(),
                    );
                }
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "Mod のキャッシュ: {} 個、{}",
                        form.cache.files,
                        format::file_size(form.cache.bytes)
                    ));
                    if !form.cache.unused.is_empty() {
                        let label = format!(
                            "使っていない {} 個（{}）を消す",
                            form.cache.unused.len(),
                            format::file_size(form.cache.unused_bytes)
                        );
                        clean_cache = ui.add(FButton::danger(label).small()).clicked();
                    }
                });

                ui.add_space(8.0);
                heading(ui, "ランチャー");
                ui.horizontal(|ui| {
                    ui.label(format!("バージョン {}", update::current_version()));
                    check_now = ui.add(FButton::new("更新を確認").small()).clicked();
                });
                checkbox(
                    ui,
                    &mut form.check_updates,
                    "起動したときに新しいバージョンを確認する",
                );
            });
            dialog_buttons(
                ui,
                Some(FButton::danger("閉じる")),
                FButton::confirm("保存"),
            )
        });
        if open_data_dir {
            let root = self.data_dir.root().to_owned();
            Action::keep_and(move |app| app.open(&root))
        } else if clean_cache {
            let usage = std::mem::take(&mut form.cache);
            Action::keep_and(move |app| match app.cache.remove_unused(&usage) {
                Ok(()) => app.open_settings_dialog(),
                Err(e) => app.show_error(e.to_string()),
            })
        } else if check_now {
            Action::run(|app| app.check_app_update(true))
        } else if saved {
            match validate_exe(&form.exe) {
                Ok(exe) => {
                    let check_updates = form.check_updates;
                    Action::run(move |app| {
                        app.settings.factorio_exe = exe;
                        app.settings.check_updates = check_updates;
                        app.save_settings();
                        app.detect_factorio();
                        // Factorio が変わると、標準プロファイルの使うフォルダも変わることがある
                        app.reload_profiles();
                    })
                }
                Err(e) => {
                    form.error = Some(e.to_string());
                    Action::Keep
                }
            }
        } else {
            Action::close_or_keep(closed || close)
        }
    }
}

/// 入力された factorio.exe の場所を確かめる。空欄なら `None`。
fn validate_exe(text: &str) -> Result<Option<PathBuf>> {
    // エクスプローラーの「パスのコピー」は前後に " が付く
    let text = text.trim().trim_matches('"');
    if text.is_empty() {
        return Ok(None);
    }
    FactorioInstall::from_exe(text.as_ref(), InstallSource::Manual).map(|install| Some(install.exe))
}

fn detected_list(ui: &mut egui::Ui, detected: &[FactorioInstall], exe: &mut String) {
    if detected.is_empty() {
        ui.label(weak("自動では見つかりませんでした"));
        return;
    }
    for install in detected {
        ui.horizontal(|ui| {
            if ui.add(FButton::new("使う").small()).clicked() {
                *exe = install.exe.display().to_string();
            }
            ui.label(format!("自動検出: {}", install.summary()));
        });
    }
}

/// 名前を入力するダイアログ。決定されたら `on_submit` で結果を作る。
fn name_dialog(
    ctx: &egui::Context,
    (title, confirm): (&str, &str),
    note: Option<&str>,
    form: &mut NameForm,
    on_submit: impl FnOnce(String) -> Action,
) -> Action {
    let ((cancelled, submitted), close) = dialog(ctx, "name", title, 420.0, |ui| {
        let enter = dialog_body(ui, |ui| {
            if let Some(note) = note {
                ui.label(weak(note));
                ui.add_space(4.0);
            }
            form.ui(ui)
        });
        let (cancelled, submitted) = dialog_buttons(
            ui,
            Some(FButton::danger("キャンセル")),
            FButton::confirm(confirm),
        );
        (cancelled, submitted || enter)
    });
    if submitted {
        form.validate().map_or(Action::Keep, on_submit)
    } else {
        Action::close_or_keep(cancelled || close)
    }
}

fn import_dialog(ctx: &egui::Context, form: &mut ImportForm) -> Action {
    let title = match &form.target {
        Some(profile) => format!("「{}」への取り込み", profile.name()),
        None => "今の Factorio から取り込む".to_owned(),
    };
    let anything = form.mods || form.saves.iter().any(|(_, checked)| *checked);
    let ((cancelled, submitted), close) = dialog(ctx, "import", &title, 480.0, |ui| {
        dialog_body(ui, |ui| {
            ui.label(weak(
                "ランチャーを使わずに遊んでいたときのデータをコピーします。元のデータは変わりません。",
            ));
            ui.add_space(4.0);
            if form.target.is_none() {
                form.form.ui(ui);
                ui.add_space(4.0);
                let label = format!("Mod と Mod 設定（{} 個）", form.mod_count);
                checkbox(ui, &mut form.mods, &label);
            }
            let total: u64 = form
                .saves
                .iter()
                .filter(|(_, checked)| *checked)
                .map(|(save, _)| save.size)
                .sum();
            ui.label(format!("セーブ（合計 {}）", format::file_size(total)));
            deep_panel(ui, Backdrop::Shallow, 8, |ui| {
                ScrollArea::vertical()
                    .max_height(200.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_min_height(28.0);
                        if form.saves.is_empty() {
                            ui.label(weak("セーブはありません"));
                        }
                        for (save, checked) in &mut form.saves {
                            let time = save
                                .modified
                                .map(format::local_datetime)
                                .unwrap_or_default();
                            let label = format!(
                                "{}　（{time}、{}）",
                                save.name,
                                format::file_size(save.size)
                            );
                            checkbox(ui, checked, &label);
                        }
                    });
            });
        });
        let confirm = if form.target.is_some() {
            "取り込む"
        } else {
            "作成"
        };
        dialog_buttons(
            ui,
            Some(FButton::danger("キャンセル")),
            FButton::confirm(confirm),
        )
    });
    if !submitted {
        return Action::close_or_keep(cancelled || close);
    }
    let options = ImportOptions {
        mods: form.mods,
        saves: form
            .saves
            .iter()
            .filter(|(_, checked)| *checked)
            .map(|(save, _)| save.path.clone())
            .collect(),
    };
    match form.target.clone() {
        Some(_) if !anything => Action::Close,
        Some(profile) => Action::run(move |app| app.import_into(profile, options)),
        None => match form.form.validate() {
            Some(name) => Action::run(move |app| app.create_from_main(name, options)),
            None => Action::Keep,
        },
    }
}

fn plan_dialog(ctx: &egui::Context, target: &PlanTarget, plan: &Plan) -> Action {
    let ((cancelled, confirmed), close) =
        dialog(ctx, "plan", "Mod の変更の確認", 520.0, |ui| {
            dialog_body(ui, |ui| {
                ScrollArea::vertical()
                    .max_height(360.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        plan_contents(ui, plan, matches!(target, PlanTarget::Profile(_)));
                    });
            });
            dialog_buttons(
                ui,
                Some(FButton::danger("キャンセル")),
                FButton::confirm(match target {
                    PlanTarget::Profile(_) => "進める",
                    PlanTarget::NewFromSave { .. } => "作成",
                }),
            )
        });
    if confirmed {
        let (target, plan) = (target.clone(), plan.clone());
        Action::run(move |app| app.run_plan(target, plan))
    } else {
        Action::close_or_keep(cancelled || close)
    }
}

/// 計画の中身。`existing` は、今あるプロファイルを変えるとき。
fn plan_contents(ui: &mut egui::Ui, plan: &Plan, existing: bool) {
    for note in &plan.notes {
        ui.label(weak(note));
    }
    if !plan.problems.is_empty() {
        ui.colored_label(color::WARNING, "このまま進めると、次の問題が残ります:");
        for problem in &plan.problems {
            ui.colored_label(color::WARNING, format!("・{problem}"));
        }
        ui.add_space(6.0);
    }
    if !plan.mods.is_empty() {
        heading(ui, "入れる Mod");
        egui::Grid::new("plan_mods")
            .num_columns(3)
            .spacing(vec2(16.0, 4.0))
            .show(ui, |ui| {
                for m in &plan.mods {
                    ui.label(&m.title);
                    match m.replaces {
                        Some(old) => ui.label(format!("{old} → {}", m.version)),
                        None => ui.label(m.version.to_string()),
                    };
                    ui.label(weak(match &m.required_by {
                        Some(by) => format!("{by} に必要"),
                        None => String::new(),
                    }));
                    ui.end_row();
                }
            });
    }
    if !plan.enable.is_empty() {
        ui.add_space(4.0);
        ui.label(format!("有効にする Mod: {}", plan.enable.join("、")));
    }
    if plan.enable_only.is_some() && existing {
        ui.add_space(4.0);
        ui.label(weak(
            "セーブが使っている Mod だけを有効にし、ほかは無効にします（削除はしません）。",
        ));
    }
    if !plan.recommended.is_empty() {
        ui.add_space(4.0);
        ui.label(weak(format!(
            "一緒に入れることが勧められている Mod: {}",
            plan.recommended.join("、")
        )));
    }
}

fn delete_dialog(ctx: &egui::Context, profile: &Profile, save_count: usize) -> Action {
    let saves = if save_count == 0 {
        "Mod や設定を含め".to_owned()
    } else {
        format!("セーブ {save_count} 個を含め")
    };
    let confirmed = confirm_dialog(
        ctx,
        ("プロファイルの削除", "削除する"),
        &format!("「{}」を削除しますか？", profile.name()),
        Some(&format!(
            "{saves}、フォルダごと削除します。元に戻せません。"
        )),
        &profile.dir.display().to_string(),
    );
    let profile = profile.clone();
    confirmed.unwrap_or_else(|| {
        Action::run(move |app| {
            if let Err(e) = app.store.delete(&profile) {
                app.show_error(e.to_string());
            }
            app.reload_profiles();
        })
    })
}

fn remove_mod_dialog(ctx: &egui::Context, name: &str, title: &str) -> Action {
    let confirmed = confirm_dialog(
        ctx,
        ("Mod の削除", "削除する"),
        &format!("「{title}」をこのプロファイルから削除しますか？"),
        None,
        "ほかのプロファイルには影響しません。この Mod を使っているセーブは、次に読み込んだときに中身が変わります。",
    );
    let name = name.to_owned();
    confirmed.unwrap_or_else(|| {
        Action::run(move |app| app.change_mods(|mods| mods.remove(&name).map(|()| None)))
    })
}

fn delete_save_dialog(ctx: &egui::Context, save: &SaveFile) -> Action {
    let confirmed = confirm_dialog(
        ctx,
        ("セーブの削除", "削除する"),
        &format!("「{}」を削除しますか？", save.name),
        None,
        "ごみ箱に移します。",
    );
    let save = save.clone();
    confirmed.unwrap_or_else(|| {
        Action::run(move |app| {
            if let Err(e) = saves::delete(&save) {
                app.show_error(e.to_string());
            }
            app.reload_saves();
        })
    })
}

fn delete_server_dialog(ctx: &egui::Context, profile: &Profile, server: &Server) -> Action {
    let confirmed = confirm_dialog(
        ctx,
        ("サーバーの登録の削除", "削除する"),
        &format!("「{}」を一覧から削除しますか？", server.name),
        None,
        "ランチャーの登録だけを消します。サーバーには何もしません。",
    );
    let (mut profile, address) = (profile.clone(), server.address.clone());
    confirmed.unwrap_or_else(|| {
        Action::run(move |app| {
            if let Err(e) = app.store.remove_server(&mut profile, &address) {
                app.show_error(e.to_string());
            }
            app.reload_profiles();
        })
    })
}

fn server_dialog(ctx: &egui::Context, form: &mut ServerForm) -> Action {
    let (title, confirm) = if form.editing.is_some() {
        ("サーバーの編集", "保存")
    } else {
        ("サーバーの追加", "追加")
    };
    let ((cancelled, submitted), close) = dialog(ctx, "server", title, 460.0, |ui| {
        let enter = dialog_body(ui, |ui| {
            ui.label("アドレス");
            let address = text_field(
                ui,
                &mut form.address,
                "例: example.com や 192.168.0.10:34197",
                f32::INFINITY,
            );
            if !form.focused {
                address.request_focus();
                form.focused = true;
            }
            if let Some(error) = &form.error {
                ui.colored_label(color::ERROR, error);
            }
            if !form.recent.is_empty() {
                ui.label(weak("最近 Factorio でつないだサーバー").small());
                ui.horizontal_wrapped(|ui| {
                    for recent in &form.recent {
                        if ui.add(FButton::new(recent.as_str()).small()).clicked() {
                            form.address.clone_from(recent);
                        }
                    }
                });
            }
            ui.add_space(6.0);
            ui.label("名前（省くとアドレスになります）");
            let name = text_field(ui, &mut form.name, "", f32::INFINITY);
            ui.add_space(6.0);
            ui.label("サーバーのパスワード（なければ空欄）");
            let password = password_field(ui, &mut form.password, "", f32::INFINITY);
            ui.label(
                weak("パスワードは暗号化せずに、プロファイルのフォルダの profile.toml に保存します。")
                    .small(),
            );
            let fields = [&address, &name, &password];
            fields.iter().any(|r| r.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter))
        });
        let (cancelled, submitted) = dialog_buttons(
            ui,
            Some(FButton::danger("キャンセル")),
            FButton::confirm(confirm),
        );
        (cancelled, submitted || enter)
    });
    if !submitted {
        return Action::close_or_keep(cancelled || close);
    }
    let server = match Server::new(&form.name, &form.address, &form.password) {
        Ok(server) => server,
        Err(e) => {
            form.error = Some(e.to_string());
            return Action::Keep;
        }
    };
    // 書き込みに失敗しても入力が消えないよう、うまくいってから閉じる
    let (mut profile, editing) = (form.profile.clone(), form.editing.clone());
    Action::keep_and(move |app| {
        let address = server.address.clone();
        let result = match &editing {
            Some(old) => app.store.update_server(&mut profile, old, server),
            None => app.store.add_server(&mut profile, server),
        };
        match result {
            Ok(()) => {
                app.dialog = None;
                app.reload_profiles();
                app.saves_view.select_server(address);
            }
            Err(e) => {
                if let Some(Dialog::Server(form)) = &mut app.dialog {
                    form.error = Some(e.to_string());
                }
            }
        }
    })
}

/// 赤いボタンで決定する確認。決定されたら `None`、それ以外は次の動作を返す。
fn confirm_dialog(
    ctx: &egui::Context,
    (title, confirm): (&str, &str),
    question: &str,
    warning: Option<&str>,
    note: &str,
) -> Option<Action> {
    let ((cancelled, confirmed), close) = dialog(ctx, "confirm", title, 440.0, |ui| {
        dialog_body(ui, |ui| {
            ui.label(question);
            ui.add_space(4.0);
            if let Some(warning) = warning {
                ui.colored_label(color::WARNING, warning);
            }
            ui.label(weak(note).small());
        });
        dialog_buttons(
            ui,
            Some(FButton::new("キャンセル")),
            FButton::danger(confirm),
        )
    });
    (!confirmed).then(|| Action::close_or_keep(cancelled || close))
}

fn copy_entry_dialog(
    ctx: &egui::Context,
    entry: &PlayEntry,
    targets: &[Profile],
    selected: &mut usize,
) -> Action {
    let ((cancelled, confirmed), close) = dialog(
        ctx,
        "copy_entry",
        "プロファイルへのコピー",
        440.0,
        |ui| {
            dialog_body(ui, |ui| {
                ui.label(format!("「{}」のコピー先を選んでください", entry.name()));
                ui.add_space(4.0);
                deep_panel(ui, Backdrop::Shallow, 0, |ui| {
                    ScrollArea::vertical()
                        .max_height(220.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            for (i, profile) in targets.iter().enumerate() {
                                let row = list_row(ui, 32.0, i == *selected, profile.name());
                                row.text(ui, profile.name(), TextStyle::Body, vec2(10.0, 6.0), 0.0);
                                if row.response.clicked() {
                                    *selected = i;
                                }
                            }
                        });
                });
            });
            dialog_buttons(
                ui,
                Some(FButton::danger("キャンセル")),
                FButton::confirm("コピー"),
            )
        },
    );
    match targets.get(*selected) {
        Some(target) if confirmed => {
            let (entry, mut target) = (entry.clone(), target.clone());
            Action::run(move |app| {
                let result = match &entry {
                    PlayEntry::Save(save) => {
                        saves::copy_into(&save.path, &target.saves_dir()).map(|_| ())
                    }
                    PlayEntry::Server(server) => server
                        .copy()
                        .and_then(|server| app.store.add_server(&mut target, server)),
                };
                match result {
                    Ok(()) => {
                        // サーバーは profile.toml に入っているので、読み直さないと次に古いもので上書きしてしまう
                        app.reload_profiles();
                        app.notice = Some(format!("「{}」にコピーしました", target.name()));
                    }
                    Err(e) => app.show_error(e.to_string()),
                }
            })
        }
        _ => Action::close_or_keep(cancelled || close),
    }
}

fn play_anyway_dialog(
    ctx: &egui::Context,
    profile: &Profile,
    target: &LaunchTarget,
    problems: &[String],
) -> Action {
    let ((cancelled, confirmed), close) = dialog(ctx, "play_anyway", "Mod の問題", 520.0, |ui| {
        dialog_body(ui, |ui| {
            ui.label("有効な Mod に問題があります。このまま起動すると、Factorio が Mod を読み込めないことがあります。");
            ui.add_space(4.0);
            ScrollArea::vertical()
                .max_height(240.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for problem in problems {
                        ui.colored_label(color::WARNING, format!("・{problem}"));
                    }
                });
        });
        dialog_buttons(
            ui,
            Some(FButton::danger("戻る")),
            FButton::confirm("そのまま起動"),
        )
    });
    if confirmed {
        let (profile, target) = (profile.clone(), target.clone());
        Action::run(move |app| app.play(profile, target, true))
    } else {
        Action::close_or_keep(cancelled || close)
    }
}

fn game_failed_dialog(ctx: &egui::Context, code: i32, log: &Path) -> Action {
    let mut open_log = false;
    let ((_, ok), close) = dialog(ctx, "game_failed", "Factorio の異常終了", 440.0, |ui| {
        dialog_body(ui, |ui| {
            ui.label(format!(
                "Factorio がエラーで終了しました（終了コード {code}）。"
            ));
            ui.label(weak(
                "ログの終わりのほうに理由が書かれていることがあります。",
            ));
            ui.add_space(4.0);
            open_log = ui
                .add_enabled(log.is_file(), FButton::new("ログを開く"))
                .clicked();
        });
        dialog_buttons(ui, None, FButton::new("OK"))
    });
    if open_log {
        let log = log.to_owned();
        return Action::keep_and(move |app| {
            if let Err(e) = os::open(&log) {
                app.show_error(e.to_string());
            }
        });
    }
    Action::close_or_keep(ok || close)
}

fn error_dialog(ctx: &egui::Context, message: &str) -> Action {
    let ((_, ok), close) = dialog(ctx, "error", "エラー", 440.0, |ui| {
        dialog_body(ui, |ui| {
            ScrollArea::vertical()
                .max_height(300.0)
                .auto_shrink([false, true])
                .show(ui, |ui| ui.colored_label(color::ERROR, message));
        });
        dialog_buttons(ui, None, FButton::new("OK"))
    });
    Action::close_or_keep(ok || close)
}
