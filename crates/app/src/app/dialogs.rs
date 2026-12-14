//! ダイアログ。

use std::path::{Path, PathBuf};

use eframe::egui::{self, Key, Label, ScrollArea, Sense, TextStyle, Ui, Vec2, vec2};
use factorio_launcher_core::{
    FactorioInstall, InstallSource, LaunchTarget, PlayEntry, Profile, SaveFile, Server, format,
    import::ImportOptions,
    mods::{Plan, ProfileMods, cache::CacheUsage},
    os,
    portal::Credentials,
    profile, server, update,
};

use super::{
    CHECK_APP, LauncherApp, Tab,
    actions::PlanTarget,
    saves_tab::{EntryKey, entry_list, pick},
};
use crate::{
    icons::Icon,
    skin::Backdrop,
    theme::color,
    widgets::{
        self, FButton, checkbox, deep_panel, dialog, dialog_body, dialog_buttons, form_row,
        heading, list_row, menu_gap, menu_item, password_field, progress_bar, text_field, weak,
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
    },
    /// ごみ箱に入らなかったプロファイルを、完全に消すか
    DeleteForever {
        profile: Profile,
        reason: String,
    },
    Import(ImportForm),
    FromSave {
        save: PathBuf,
        form: NameForm,
    },
    ConfirmPlan {
        target: PlanTarget,
        plan: Plan,
        /// 有効/無効だけが変わる Mod の名前
        enable: Vec<String>,
        disable: Vec<String>,
    },
    FromServer {
        server: Server,
        form: NameForm,
    },
    Server(ServerForm),
    /// セーブかサーバーを、どのプロファイルにコピーするか
    Copy {
        entry: PlayEntry,
        /// コピー元のプロファイルの ID
        from: String,
    },
    /// Mod 設定を、どのプロファイルに写すか
    CopyModSettings {
        from: Profile,
    },
    Backups {
        selected: Option<EntryKey>,
    },
    ProfileSettings {
        id: String,
        /// 選んだ画像をアイコンにできなかった理由
        icon_error: Option<String>,
    },
    PlayAnyway {
        profile: Profile,
        target: LaunchTarget,
        problems: Vec<String>,
    },
    GameFailed {
        code: i32,
        log: PathBuf,
        /// ログから読み取った理由
        reason: Option<String>,
    },
    Settings(SettingsForm),
    /// ランチャーの新しいバージョン
    AppUpdate,
    /// Mod Portal にログインしていない
    Login(String),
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
    fn ui(&mut self, ui: &mut Ui) -> bool {
        ui.label("名前");
        let edit = text_field(ui, &mut self.name, "", f32::INFINITY);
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

/// 設定。変えたらすぐに保存するので、入力中のものは持たない。
pub(super) struct SettingsForm {
    /// 選んだ factorio.exe が使えない理由
    error: Option<String>,
    /// Mod Portal にログインしている人
    username: Option<String>,
    cache: CacheUsage,
}

/// ダイアログでの操作の結果。描画が終わってから反映する。
pub(super) enum Action {
    Keep,
    Close,
    /// 閉じてから行う
    Run(Box<dyn FnOnce(&mut LauncherApp)>),
    /// 開いたまま行う
    KeepAnd(Box<dyn FnOnce(&mut LauncherApp)>),
}

impl Action {
    pub fn run(f: impl FnOnce(&mut LauncherApp) + 'static) -> Self {
        Self::Run(Box::new(f))
    }

    pub fn keep_and(f: impl FnOnce(&mut LauncherApp) + 'static) -> Self {
        Self::KeepAnd(Box::new(f))
    }

    pub fn close_or_keep(close: bool) -> Self {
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

    pub fn profile_settings(profile: &Profile) -> Self {
        Self::ProfileSettings {
            id: profile.id.clone(),
            icon_error: None,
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
}

impl LauncherApp {
    pub(super) fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut current) = self.dialog.take() else {
            return;
        };
        let action = match &mut current {
            Dialog::Create(form) => name_dialog(
                ctx,
                ("新しいプロファイル", "作成"),
                form,
                |name| {
                    Action::run(move |app| {
                        let result = app.store.create(&name);
                        app.after_created(result, Tab::Mods);
                    })
                },
            ),
            Dialog::Duplicate { source, form } => {
                let source = source.clone();
                name_dialog(
                    ctx,
                    ("プロファイルの複製", "複製"),
                    form,
                    |name| Action::run(move |app| app.duplicate_profile(source, name)),
                )
            }
            Dialog::FromSave { save, form } => {
                let save = save.clone();
                let title = "セーブからプロファイルを作る";
                name_dialog(ctx, (title, "作成"), form, |name| {
                    Action::run(move |app| app.create_from_save(name, save))
                })
            }
            Dialog::FromServer { server, form } => {
                let server = server.clone();
                let title = "サーバー用のプロファイルを作る";
                name_dialog(ctx, (title, "作成"), form, |name| {
                    Action::run(move |app| app.create_for_server(&name, &server))
                })
            }
            Dialog::Delete { profile } => delete_dialog(ctx, profile),
            Dialog::DeleteForever { profile, reason } => {
                delete_forever_dialog(ctx, profile, reason)
            }
            Dialog::Import(form) => import_dialog(ctx, form),
            Dialog::ConfirmPlan {
                target,
                plan,
                enable,
                disable,
            } => plan_dialog(ctx, target, plan, enable, disable),
            Dialog::Server(form) => server_dialog(ctx, form),
            Dialog::Copy { entry, from } => self.copy_dialog(ctx, entry, from),
            Dialog::CopyModSettings { from } => self.copy_mod_settings_dialog(ctx, from),
            Dialog::Backups { selected } => self.backups_dialog(ctx, selected),
            Dialog::ProfileSettings { id, icon_error } => {
                self.profile_settings_dialog(ctx, id, icon_error.as_deref())
            }
            Dialog::PlayAnyway {
                profile,
                target,
                problems,
            } => play_anyway_dialog(ctx, profile, target, problems),
            Dialog::GameFailed { code, log, reason } => {
                game_failed_dialog(ctx, *code, log, reason.as_deref())
            }
            Dialog::Settings(form) => self.settings_dialog(ctx, form),
            Dialog::AppUpdate => self.app_update_dialog(ctx),
            Dialog::Login(message) => self.login_dialog(ctx, message),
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
        // すぐに終わるものは、ちらつかないよう何も出さずに操作だけを止める
        if let Some(wait) = job.quiet_for() {
            widgets::block_input(ctx);
            ctx.request_repaint_after(wait);
            return;
        }
        let progress = job.progress();
        let cancelling = job.is_cancelled();
        let (cancel, _) = dialog(ctx, "progress", &job.title, 440.0, |ui| {
            dialog_body(ui, |ui| {
                ui.add(Label::new(&progress.text).truncate());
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
            form: NameForm::new("標準の Factorio のコピー"),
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
            error: None,
            username: self.account(),
            cache: self
                .cache
                .usage(mods_dirs.iter().map(PathBuf::as_path))
                .unwrap_or_default(),
        }));
    }

    /// Mod Portal にログインしている人。
    pub(super) fn account(&self) -> Option<String> {
        Credentials::find(&self.data_dir, self.main.as_ref()).map(|found| found.username)
    }

    fn settings_dialog(&mut self, ctx: &egui::Context, form: &mut SettingsForm) -> Action {
        let mut action = Action::Keep;
        let ((_, closed), close) = dialog(ctx, "settings", "設定", 560.0, |ui| {
            dialog_body(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                form_row(ui, "Factorio", |ui| {
                    match self.install_menu(ui) {
                        Some(InstallChoice::Found(exe)) => {
                            form.error = None;
                            action = Action::keep_and(|app| app.use_factorio(exe));
                        }
                        Some(InstallChoice::Browse) => match browse_factorio() {
                            Some(Ok(exe)) => {
                                form.error = None;
                                action = Action::keep_and(|app| app.use_factorio(Some(exe)));
                            }
                            Some(Err(e)) => form.error = Some(e),
                            None => {}
                        },
                        None => {}
                    }
                    if let Some(error) = &form.error {
                        ui.colored_label(color::ERROR, error);
                    }
                });
                form_row(ui, "Mod Portal", |ui| {
                    ui.horizontal(|ui| match &form.username {
                        Some(name) => {
                            ui.label(name);
                        }
                        None => {
                            ui.colored_label(color::WARNING, "未ログイン");
                            if self.login_button(ui) {
                                action = Action::run(LauncherApp::play_to_log_in);
                            }
                        }
                    });
                });
                form_row(ui, "Mod のキャッシュ", |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format::file_size(form.cache.bytes));
                        if form.cache.unused.is_empty() {
                            return;
                        }
                        let unused = format::file_size(form.cache.unused_bytes);
                        let clean = FButton::new(format!("未使用の {unused} を消す"));
                        if ui.add(clean.small()).clicked() {
                            let usage = std::mem::take(&mut form.cache);
                            action = Action::keep_and(move |app| {
                                match app.cache.remove_unused(&usage) {
                                    Ok(()) => app.open_settings_dialog(),
                                    Err(e) => app.show_error(e.to_string()),
                                }
                            });
                        }
                    });
                });
                form_row(ui, "データ", |ui| {
                    let root = self.data_dir.root();
                    let open = ui.add(FButton::new("フォルダ"));
                    if open.on_hover_text(root.display().to_string()).clicked() {
                        let root = root.to_owned();
                        action = Action::keep_and(move |app| app.open(&root));
                    }
                });
                form_row(ui, "ランチャー", |ui| {
                    ui.horizontal(|ui| {
                        ui.label(update::current_version().to_string());
                        if let Some(update) = &self.app_update {
                            let button =
                                FButton::confirm(format!("新しいバージョン {}", update.version));
                            if ui.add(button.small()).clicked() {
                                action = Action::run(LauncherApp::open_app_update);
                            }
                        } else if self.is_working(CHECK_APP) {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                            widgets::paint_spinner(ui, rect.expand(6.0));
                        } else if self.app_is_latest {
                            ui.label(weak("最新"));
                        } else {
                            let check = FButton::icon(Icon::Refresh, "更新を確認");
                            if ui.add(check.small()).clicked() {
                                action = Action::keep_and(|app| app.check_app_update(true));
                            }
                        }
                    });
                    let label = "更新を自動で確認";
                    if checkbox(ui, &mut self.settings.check_updates, label).changed() {
                        action = Action::keep_and(LauncherApp::save_settings);
                    }
                    let label = "閉じてもトレイに常駐";
                    if cfg!(windows) && checkbox(ui, &mut self.settings.resident, label).changed() {
                        action = Action::keep_and(|app| {
                            app.save_settings();
                            app.apply_resident();
                        });
                    }
                });
            });
            dialog_buttons(ui, None, FButton::new("閉じる"))
        });
        match action {
            Action::Keep => Action::close_or_keep(closed || close),
            action => action,
        }
    }

    /// 使っている Factorio を出すボタン。押すと、見つかったものと「ほかの場所」が並ぶ。
    fn install_menu(&self, ui: &mut Ui) -> Option<InstallChoice> {
        if let Some(exe) = &self.settings.factorio_exe
            && self.manual_install.is_none()
        {
            // 前に選んだ場所から、なくなっている
            let text = format!("{} が見つかりません", exe.display());
            ui.colored_label(color::WARNING, text);
        }
        let Some(active) = self.active_install() else {
            let choose = ui.add(FButton::new("場所を選ぶ"));
            return choose.clicked().then_some(InstallChoice::Browse);
        };
        let detected = self.detected.iter();
        let manual = self
            .manual_install
            .iter()
            .filter(|manual| !self.detected.iter().any(|d| d.exe == manual.exe));
        let mut chosen = None;
        let button = ui.add(FButton::new(active.summary()).opens_menu());
        widgets::menu(&button, |ui| {
            for install in detected.chain(manual) {
                let selected = active.exe == install.exe;
                let summary = install.summary();
                let row = list_row(ui, 30.0, selected, &summary);
                row.text(ui, &summary, TextStyle::Body, vec2(10.0, 5.0), 0.0);
                let path = install.exe.display().to_string();
                if row.response.on_hover_text(path).clicked() && !selected {
                    // いちばん先に見つかるものは、場所を覚えずに毎回探す
                    let automatic = self.detected.first().is_some_and(|d| d.exe == install.exe);
                    let exe = (!automatic).then(|| install.exe.clone());
                    chosen = Some(InstallChoice::Found(exe));
                }
            }
            menu_gap(ui);
            if menu_item(ui, true, "ほかの場所を選ぶ") {
                chosen = Some(InstallChoice::Browse);
            }
        });
        button.on_hover_text(active.exe.display().to_string());
        chosen
    }

    /// 使う Factorio を変える。`None` なら自動で見つけたもの。
    fn use_factorio(&mut self, exe: Option<PathBuf>) {
        self.settings.factorio_exe = exe;
        self.save_settings();
        self.detect_factorio();
        // Factorio が変わると、標準プロファイルの使うフォルダも変わることがある
        self.reload_profiles();
    }

    /// ログインは Factorio のゲーム内で行うので、Factorio を起動するボタンを出す。押されたら `true`。
    pub(super) fn login_button(&self, ui: &mut Ui) -> bool {
        let can_play = self.game.is_none() && self.active_install().is_some();
        ui.add_enabled(can_play, FButton::new("Factorio でログイン"))
            .clicked()
    }

    pub(super) fn play_to_log_in(&mut self) {
        self.portal_view = None;
        // 最初の画面の設定からも来るので、開いているものがなければ標準の Factorio で起動する
        let profile = self.selected_profile().or(self.profiles.first());
        if let Some(profile) = profile.cloned() {
            self.play(profile, LaunchTarget::MainMenu, true);
        }
    }

    fn login_dialog(&self, ctx: &egui::Context, message: &str) -> Action {
        let mut log_in = false;
        let ((_, ok), close) = dialog(ctx, "login", "Mod Portal", 440.0, |ui| {
            dialog_body(ui, |ui| {
                ui.label(message);
                ui.add_space(4.0);
                log_in = self.login_button(ui);
            });
            dialog_buttons(ui, None, FButton::new("OK"))
        });
        if log_in {
            return Action::run(LauncherApp::play_to_log_in);
        }
        Action::close_or_keep(ok || close)
    }

    /// コピー先のプロファイルを選ぶ。選んだらすぐにコピーする。
    fn copy_dialog(&mut self, ctx: &egui::Context, entry: &PlayEntry, from: &str) -> Action {
        let title = format!("「{}」のコピー先", entry.name());
        match self.target_dialog(ctx, &title, from) {
            Ok(target) => {
                let entry = entry.clone();
                Action::run(move |app| app.copy_entry(&entry, target))
            }
            Err(closed) => Action::close_or_keep(closed),
        }
    }

    /// Mod 設定を写す先のプロファイルを選ぶ。選んだらすぐに写す（「元に戻す」で戻せる）。
    fn copy_mod_settings_dialog(&mut self, ctx: &egui::Context, from: &Profile) -> Action {
        match self.target_dialog(ctx, "Mod 設定のコピー先", &from.id) {
            Ok(target) => {
                let from = from.clone();
                Action::run(move |app| app.copy_mod_settings(&from, &target))
            }
            Err(closed) => Action::close_or_keep(closed),
        }
    }

    /// `from` のほかのプロファイルを並べ、選ばれたものを返す。選ばれなければ、閉じられたかを返す。
    fn target_dialog(
        &mut self,
        ctx: &egui::Context,
        title: &str,
        from: &str,
    ) -> Result<Profile, bool> {
        let mut target = None;
        let (back, close) = dialog(ctx, "copy", title, 400.0, |ui| {
            deep_panel(ui, Backdrop::Frame, 0, |ui| {
                ScrollArea::vertical()
                    .max_height(320.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for profile in self.profiles.iter().filter(|p| p.id != from) {
                            let row = widgets::profile_row(ui, profile.name(), |ui, rect| {
                                self.images.paint_profile_icon(ui, rect, profile);
                            });
                            if row.clicked() {
                                target = Some(profile.clone());
                            }
                        }
                    });
            });
            dialog_back(ui)
        });
        target.ok_or(back || close)
    }

    /// セーブのバックアップの一覧。選んだものを元に戻す。
    fn backups_dialog(&mut self, ctx: &egui::Context, selected: &mut Option<EntryKey>) -> Action {
        const HEIGHT: f32 = 300.0;
        let list = match &self.saves_view.backups {
            Ok(list) => list.clone(),
            Err(e) => return error_dialog(ctx, e),
        };
        let current = pick(&list, selected.as_ref()).cloned();
        let mut action = Action::Keep;
        let ((back, restore), close) = dialog(ctx, "backups", "バックアップ", 780.0, |ui| {
            dialog_body(ui, |ui| {
                let size = vec2(ui.available_width(), HEIGHT);
                let [mut left, mut right] = widgets::split(ui, size, size.x * 0.46, 12.0);
                let picked = deep_panel(&mut left, Backdrop::Shallow, 0, |ui| {
                    entry_list(ui, &list, current.as_ref(), HEIGHT, |ui, entry| {
                        if let PlayEntry::Save(save) = entry
                            && menu_item(ui, true, "削除")
                        {
                            let save = save.clone();
                            action = Action::keep_and(move |app| app.delete_save(save));
                        }
                    })
                })
                .inner;
                if let Some(picked) = picked {
                    *selected = Some(EntryKey::of(&picked.entry));
                }
                if let Some(entry) = &current {
                    self.entry_preview(&mut right, entry);
                }
            });
            let restore = FButton::confirm("復元").enabled(current.is_some());
            dialog_buttons(ui, Some(FButton::new("戻る")), restore)
        });
        match current {
            Some(PlayEntry::Save(save)) if restore => {
                Action::run(move |app| app.restore_backup(&save))
            }
            _ if back || close => Action::Close,
            _ => action,
        }
    }
}

/// 設定で選ばれた Factorio。
enum InstallChoice {
    /// 見つかっていたもの。`None` なら自動で見つけたものを使う
    Found(Option<PathBuf>),
    /// ほかの場所にあるものを選ぶ
    Browse,
}

/// factorio.exe を選んでもらう。使えないものなら、その理由を返す。
fn browse_factorio() -> Option<Result<PathBuf, String>> {
    let path = rfd::FileDialog::new()
        .set_title("factorio.exe")
        .add_filter("factorio.exe", &["exe"])
        .pick_file()?;
    let install = FactorioInstall::from_exe(&path, InstallSource::Manual);
    Some(install.map(|i| i.exe).map_err(|e| e.to_string()))
}

/// 決定するボタンのないダイアログの、下の行の「戻る」。押されたら `true`。
fn dialog_back(ui: &mut Ui) -> bool {
    ui.add_space(8.0);
    ui.add(FButton::new("戻る").back()).clicked()
}

/// 名前を入力するダイアログ。決定されたら `on_submit` で結果を作る。
fn name_dialog(
    ctx: &egui::Context,
    (title, confirm): (&str, &str),
    form: &mut NameForm,
    on_submit: impl FnOnce(String) -> Action,
) -> Action {
    let ((cancelled, submitted), close) = dialog(ctx, "name", title, 420.0, |ui| {
        let enter = dialog_body(ui, |ui| form.ui(ui));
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
        Some(_) => "標準の Factorio から取り込む",
        None => "プロファイルの複製",
    };
    let anything = form.mods || form.saves.iter().any(|(_, checked)| *checked);
    let ((cancelled, submitted), close) = dialog(ctx, "import", title, 480.0, |ui| {
        dialog_body(ui, |ui| {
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
                            let time = save.modified.map(format::relative_time);
                            let size = format::file_size(save.size);
                            let time = time.unwrap_or_default();
                            checkbox(ui, checked, &format!("{}　（{time}、{size}）", save.name));
                        }
                    });
            });
        });
        let confirm = if form.target.is_some() {
            "取り込む"
        } else {
            "複製"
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

fn plan_dialog(
    ctx: &egui::Context,
    target: &PlanTarget,
    plan: &Plan,
    enable: &[String],
    disable: &[String],
) -> Action {
    let ((cancelled, confirmed), close) = dialog(ctx, "plan", "Mod の変更", 520.0, |ui| {
        dialog_body(ui, |ui| {
            ScrollArea::vertical()
                .max_height(360.0)
                .auto_shrink([false, true])
                .show(ui, |ui| plan_contents(ui, plan, enable, disable));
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

/// 計画の中身。解決できなかったこと、入れる Mod、有効/無効だけが変わる Mod の順に並べる。
fn plan_contents(ui: &mut Ui, plan: &Plan, enable: &[String], disable: &[String]) {
    for problem in &plan.problems {
        ui.colored_label(color::WARNING, format!("・{problem}"));
    }
    if !plan.problems.is_empty() {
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
    for (label, names) in [
        ("有効にする Mod", enable),
        ("無効にする Mod", disable),
        ("おすすめの Mod", &plan.recommended),
    ] {
        if !names.is_empty() {
            ui.add_space(4.0);
            heading(ui, label);
            ui.label(names.join("、"));
        }
    }
}

fn delete_dialog(ctx: &egui::Context, profile: &Profile) -> Action {
    let question = format!("「{}」をごみ箱に移しますか？", profile.name());
    let confirmed = confirm_dialog(ctx, ("プロファイルの削除", "削除する"), (&question, None));
    let profile = profile.clone();
    confirmed.unwrap_or_else(|| Action::run(move |app| app.delete_profile(profile)))
}

fn delete_forever_dialog(ctx: &egui::Context, profile: &Profile, reason: &str) -> Action {
    let question = format!(
        "「{}」をごみ箱に移せません。完全に削除しますか？",
        profile.name()
    );
    let confirmed = confirm_dialog(ctx, ("完全に削除", "削除する"), (&question, Some(reason)));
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

fn server_dialog(ctx: &egui::Context, form: &mut ServerForm) -> Action {
    let (title, confirm) = if form.editing.is_some() {
        ("サーバーの編集", "保存")
    } else {
        ("サーバーの追加", "追加")
    };
    let ((cancelled, submitted), close) = dialog(ctx, "server", title, 460.0, |ui| {
        let enter = dialog_body(ui, |ui| {
            ui.label("アドレス");
            let hint = "example.com:34197";
            let address = text_field(ui, &mut form.address, hint, f32::INFINITY);
            if !form.focused {
                address.request_focus();
                form.focused = true;
            }
            if let Some(error) = &form.error {
                ui.colored_label(color::ERROR, error);
            }
            // Factorio で最近つないだサーバーから選べる
            ui.horizontal_wrapped(|ui| {
                for recent in &form.recent {
                    if ui.add(FButton::new(recent.as_str()).small()).clicked() {
                        form.address.clone_from(recent);
                    }
                }
            });
            ui.add_space(6.0);
            ui.label("名前");
            // 空ならアドレスが名前になるので、それを薄く見せておく
            let hint = form.address.trim();
            let name = text_field(ui, &mut form.name, hint, f32::INFINITY);
            ui.add_space(6.0);
            ui.label("パスワード");
            let password = password_field(ui, &mut form.password, "なし", f32::INFINITY);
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
    (question, note): (&str, Option<&str>),
) -> Option<Action> {
    let ((cancelled, confirmed), close) = dialog(ctx, "confirm", title, 440.0, |ui| {
        dialog_body(ui, |ui| {
            ui.label(question);
            if let Some(note) = note {
                ui.label(weak(note).small());
            }
        });
        dialog_buttons(
            ui,
            Some(FButton::new("キャンセル")),
            FButton::danger(confirm),
        )
    });
    (!confirmed).then(|| Action::close_or_keep(cancelled || close))
}

fn play_anyway_dialog(
    ctx: &egui::Context,
    profile: &Profile,
    target: &LaunchTarget,
    problems: &[String],
) -> Action {
    let ((cancelled, confirmed), close) = dialog(ctx, "play_anyway", "Mod の問題", 520.0, |ui| {
        dialog_body(ui, |ui| {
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

/// 異常終了したことと、ログから読み取った理由。
fn game_failed_dialog(ctx: &egui::Context, code: i32, log: &Path, reason: Option<&str>) -> Action {
    let mut open_log = false;
    let ((_, ok), close) = dialog(ctx, "game_failed", "Factorio の異常終了", 520.0, |ui| {
        dialog_body(ui, |ui| {
            match reason {
                Some(reason) => ui.colored_label(color::ERROR, reason),
                None => ui.label(format!("終了コード {code}")),
            };
            ui.add_space(4.0);
            let button = FButton::new("ログを開く");
            open_log = ui.add_enabled(log.is_file(), button).clicked();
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
