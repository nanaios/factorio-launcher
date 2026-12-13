//! ランチャーの画面と状態。
//!
//! 左にプロファイル一覧、右に選んだプロファイルの詳細（Mod / セーブ / 設定のタブ）、
//! 右下にプレイボタンを置く（CurseForge のインスタンス画面に相当）。
//!
//! 使い方や仕組みの説明は画面に書かず、README に書く（DESIGN.md の 9 章）。
//!
//! このファイルは状態と画面の骨組みだけを持ち、中身は下のモジュールに分ける。

mod actions;
mod dialogs;
mod mods_tab;
mod portal_view;
mod profile_tab;
mod saves_tab;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use eframe::egui::{
    self, Align, CentralPanel, Frame, Label, LayerId, Layout, Margin, OpenUrl, Panel, Rect,
    RichText, ScrollArea, Sense, Ui, vec2,
};
use factorio_launcher_core::{
    APP_NAME, DataDir, FactorioInstall, GameProcess, InstallSource, LaunchTarget, MainData,
    PlayEntry, Profile, ProfileStore, Settings, Version, factorio, format,
    mods::{ModCache, ProfileMods},
    os,
    portal::{Catalog, Portal},
    update::{self, AppUpdate},
};

use crate::{
    icons::{self, Icon},
    images::Images,
    jobs::Job,
    skin::Backdrop,
    theme::{self, color},
    widgets::{self, FButton, ProfileItem, TabbedPane, deep_panel, weak},
};

use dialogs::Dialog;
use portal_view::PortalView;
use profile_tab::Rename;
use saves_tab::SavesView;

/// ランチャーの更新を裏で調べる処理の名前。
const CHECK_APP: &str = "更新の確認";

/// 詳細のタブ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Mods,
    Saves,
    Settings,
}

/// 動いている Factorio。終了は裏で待つ。
struct RunningGame {
    profile_id: String,
    profile_name: String,
}

/// 少しの間だけ出す、操作の結果の知らせ。
struct Toast {
    icon: Icon,
    text: String,
    /// 「元に戻す」を押したときにすること
    undo: Option<Undo>,
    /// 消える時刻（egui の時計）
    until: f64,
}

type Undo = Box<dyn FnOnce(&mut LauncherApp)>;

pub struct LauncherApp {
    ctx: egui::Context,
    data_dir: DataDir,
    store: ProfileStore,
    cache: ModCache,
    portal: Portal,
    settings: Settings,
    /// 設定で手動指定した Factorio（指定がないか、その場所にないときは `None`）
    manual_install: Option<FactorioInstall>,
    /// 自動で見つけた Factorio（手動指定とは別に持ち、設定ダイアログに並べる）
    detected: Vec<FactorioInstall>,
    /// ランチャーを使わずに遊ぶときのデータ（標準プロファイルの中身）。フォルダはまだないことがある
    main: Option<MainData>,

    profiles: Vec<Profile>,
    selected: Option<String>,
    /// 選択中のプロファイルのセーブとサーバー・Mod（選択を変えたときに読み直す）
    entries: Result<Vec<PlayEntry>, String>,
    mods: Result<ProfileMods, String>,
    /// 選択中のプロファイルの Mod の、Mod Portal にある新しいバージョン
    mod_updates: HashMap<String, Version>,
    mod_filter: String,
    saves_view: SavesView,
    tab: Tab,
    rename: Option<Rename>,

    images: Images,
    /// Mod Portal の一覧。一度読んだら閉じても持っておく
    catalog: Option<Arc<Catalog>>,
    portal_view: Option<PortalView>,
    dialog: Option<Dialog>,
    /// 終わるまで操作を止めて、進み具合を見せる処理
    foreground: Option<Job>,
    background: Vec<Job>,
    game: Option<RunningGame>,
    toast: Option<Toast>,
    /// 下の行の縦縞の場所。知らせはここに重ねて、ボタンを隠さないようにする
    status_rect: Rect,
    app_update: Option<AppUpdate>,
    /// 確かめたら、ランチャーは最新だった
    app_is_latest: bool,
    /// 前のフレームで、ウィンドウが手前にあったか
    focused: bool,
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
        let portal = Portal::new(data_dir.portal_cache_dir());

        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            store: ProfileStore::new(data_dir.profiles_dir()),
            cache: ModCache::new(data_dir.mod_cache_dir()),
            images: Images::new(&cc.egui_ctx, portal.clone()),
            portal,
            data_dir,
            manual_install: None,
            detected: Vec::new(),
            main: None,
            profiles: Vec::new(),
            selected: settings.last_profile.clone(),
            settings,
            entries: Ok(Vec::new()),
            mods: Err(String::new()),
            mod_updates: HashMap::new(),
            mod_filter: String::new(),
            saves_view: SavesView::default(),
            tab: Tab::Mods,
            rename: None,
            catalog: None,
            portal_view: None,
            dialog: None,
            foreground: None,
            background: Vec::new(),
            game: None,
            toast: None,
            status_rect: Rect::ZERO,
            app_update: None,
            app_is_latest: false,
            focused: true,
        };
        app.detect_factorio();
        app.reload_profiles();
        app.attach_running_game();
        if app.settings.check_updates {
            app.check_app_update(false);
        }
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
        self.main = MainData::locate(self.active_install());
        self.store
            .set_standard_dir(self.main.as_ref().map(|m| m.dir().to_owned()));
    }

    /// 既存の Factorio のデータから、ほかのプロファイルに取り込めるか。
    fn can_import(&self) -> bool {
        self.main.as_ref().is_some_and(MainData::exists)
    }

    /// 使う Factorio。手動指定が有効ならそれ、なければ最初に見つかったもの。
    fn active_install(&self) -> Option<&FactorioInstall> {
        self.manual_install.as_ref().or(self.detected.first())
    }

    /// 使う Factorio のバージョン。Mod の対応を調べるのに使う。
    fn factorio_version(&self) -> Option<Version> {
        self.active_install()?.version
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
        self.reload_contents();
    }

    /// 選択中のプロファイルの Mod とセーブを読み直す。
    fn reload_contents(&mut self) {
        self.reload_saves();
        self.reload_mods();
    }

    fn reload_saves(&mut self) {
        self.entries = match self.selected_profile() {
            Some(profile) => profile.play_entries().map_err(|e| e.to_string()),
            None => Ok(Vec::new()),
        };
        let profile = self.selected_profile().cloned();
        self.saves_view.reload(profile.as_ref());
    }

    fn reload_mods(&mut self) {
        self.mods = match self.selected_profile() {
            Some(profile) => {
                ProfileMods::load(profile, self.active_install()).map_err(|e| e.to_string())
            }
            None => Err(String::new()),
        };
        if let Ok(mods) = &self.mods {
            // 更新したり消したりしたものは、新しいバージョンの知らせを消す
            self.mod_updates
                .retain(|name, latest| mods.version_of(name).is_some_and(|v| v < *latest));
        }
    }

    /// ほかのアプリから戻ってきたら読み直す。エクスプローラーや Factorio でファイルが変わっていることがある。
    fn reload_on_focus(&mut self) {
        let focused = self.ctx.input(|i| i.focused);
        if focused && !self.focused && self.foreground.is_none() {
            if self.game.is_none() {
                self.attach_running_game();
            }
            self.reload_contents();
        }
        self.focused = focused;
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
        self.mod_updates.clear();
        self.mod_filter.clear();
        self.saves_view = SavesView::default();
        self.toast = None;
        self.reload_contents();
        self.settings.last_profile = Some(id);
        self.save_settings();
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.settings.save(&self.data_dir.settings_file()) {
            self.show_error(e.to_string());
        }
    }

    pub fn show_error(&mut self, message: String) {
        self.dialog = Some(Dialog::Error(message));
    }

    /// 操作の結果を少しの間だけ出す。一覧の変化を見れば分かるときは出さない。
    fn notify(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            icon: Icon::Check,
            text: text.into(),
            undo: None,
            until: self.ctx.input(|i| i.time) + 5.0,
        });
    }

    /// 確認を出さずに消したものの名前を、「元に戻す」と一緒に出す。
    fn notify_removed(&mut self, name: impl Into<String>, undo: impl FnOnce(&mut Self) + 'static) {
        self.toast = Some(Toast {
            icon: Icon::Trash,
            text: name.into(),
            undo: Some(Box::new(undo)),
            until: self.ctx.input(|i| i.time) + 10.0,
        });
    }

    /// フォルダはエクスプローラーで、ファイルは関連付けられたアプリで開く。
    fn open(&mut self, path: &Path) {
        if let Err(e) = os::open(path) {
            self.show_error(e.to_string());
        }
    }

    fn open_url(&self, url: String) {
        self.ctx.open_url(OpenUrl::new_tab(url));
    }

    /// そのプロファイルで Factorio が動いているか。動いている間は Mod を変えられない
    /// （終了するときに Factorio が `mod-list.json` を書き直すため）。
    fn is_running(&self, profile_id: &str) -> bool {
        self.game
            .as_ref()
            .is_some_and(|game| game.profile_id == profile_id)
    }

    fn poll_jobs(&mut self) {
        if let Some(finish) = self.foreground.as_ref().and_then(Job::poll) {
            self.foreground = None;
            finish(self);
        }
        let mut finished = Vec::new();
        self.background.retain(|job| match job.poll() {
            Some(finish) => {
                finished.push(finish);
                false
            }
            None => true,
        });
        for finish in finished {
            finish(self);
        }
    }

    /// 「プレイ」で始める先。一覧で選んだもの、なければ最後に遊んだもの。
    fn play_entry(&self) -> Option<&PlayEntry> {
        self.saves_view.chosen(self.entries.as_ref().ok()?)
    }

    /// 落とされた zip を受け付けるか。ほかの処理やダイアログの途中では受け付けない。
    fn accepts_files(&self) -> bool {
        self.foreground.is_none()
            && self.dialog.is_none()
            && self.portal_view.is_none()
            && self
                .selected
                .as_ref()
                .is_some_and(|id| !self.is_running(id))
    }

    /// ウィンドウに落とされた zip を、選択中のプロファイルに追加する。
    fn accept_dropped_files(&mut self) {
        let dropped: Vec<PathBuf> = self.ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_owned())
                .collect()
        });
        if dropped.is_empty() || !self.accepts_files() {
            return;
        }
        if let Some(profile) = self.selected_profile().cloned() {
            self.tab = Tab::Mods;
            self.add_local_mods(&profile, dropped);
        }
    }

    // -----------------------------------------------------------------------
    // 画面

    fn title_bar(&mut self, ui: &mut Ui) {
        widgets::title_bar(ui, APP_NAME, true, |ui| {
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
                    for profile in &self.profiles {
                        let detail = if self.is_running(&profile.id) {
                            "プレイ中".to_owned()
                        } else {
                            let played = profile.meta.last_played_at;
                            played.map(format::relative_time).unwrap_or_default()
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
            let create = FButton::confirm("新規プロファイル").with_icon(Icon::Add);
            if ui.add(create).clicked() {
                self.dialog = Some(Dialog::create());
            }
            let selected = self.selected_profile().cloned();
            // 遊んでいる間は、書き込み途中のセーブをコピーしたり消したりしないようにする
            let idle = selected.as_ref().is_some_and(|p| !self.is_running(&p.id));
            let standard = selected.as_ref().is_some_and(Profile::is_standard);
            let can_duplicate = idle && (!standard || self.can_import());
            if ui
                .add_enabled(can_duplicate, FButton::icon(Icon::Copy, "複製"))
                .clicked()
                && let Some(source) = selected.clone()
            {
                if standard {
                    // いつもの Factorio のフォルダには関係のないものも入っているので、要るものを選んでもらう
                    self.open_import_dialog(None);
                } else {
                    self.dialog = Some(Dialog::duplicate(source));
                }
            }
            let delete = FButton::icon(Icon::Trash, "削除").red();
            if ui.add_enabled(idle && !standard, delete).clicked()
                && let Some(profile) = selected
            {
                self.dialog = Some(Dialog::Delete { profile });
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
                    widgets::paint_profile_icon(ui, rect, &profile.id, profile.name());
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let played = profile.meta.last_played_at;
                        // まだ遊んでいなければ、名前だけをアイコンの横の中央に置く
                        if played.is_none() {
                            ui.add_space(11.0);
                        }
                        widgets::title(ui, profile.name());
                        if let Some(ts) = played {
                            ui.label(weak(format::relative_time(ts)))
                                .on_hover_text(format::local_datetime(ts));
                        }
                    });
                });
            });

            let mut pane = TabbedPane::begin(ui);
            let tab_changed = pane.tabs(
                ui,
                &mut self.tab,
                &[
                    (Tab::Mods, "Mod"),
                    (Tab::Saves, "セーブとサーバー"),
                    (Tab::Settings, "設定"),
                ],
            );
            // 外でファイルが変わっていることがあるので、タブを開くたびに読み直す
            if tab_changed {
                match self.tab {
                    Tab::Mods => self.reload_mods(),
                    Tab::Saves => self.reload_saves(),
                    Tab::Settings => {}
                }
            }
            pane.content(ui, |ui| match self.tab {
                Tab::Mods => self.mods_tab(ui, &profile),
                Tab::Saves => self.saves_tab(ui, &profile),
                Tab::Settings => self.profile_settings_tab(ui, &profile),
            });
        });
    }

    /// プロファイルが 1 つもないとき（標準プロファイルの場所が決まらない環境だけ）。
    fn empty_state(&mut self, ui: &mut Ui) {
        deep_panel(ui, Backdrop::Frame, 12, |ui| {
            ui.set_min_size(ui.available_size());
            ui.add_space(ui.available_height() * 0.45);
            ui.vertical_centered(|ui| {
                let create = FButton::confirm("新規プロファイル").with_icon(Icon::Add);
                if ui.add(create).clicked() {
                    self.dialog = Some(Dialog::create());
                }
            });
        });
    }

    /// 下の行。Factorio のダイアログの下の行と同じく、つまみの縦縞の右に決定（プレイ）ボタンを置く。
    /// プレイボタンのすぐ左に、押すと始まるセーブやサーバーの名前を出す。
    fn bottom_bar(&mut self, ui: &mut Ui) {
        let height = 40.0;
        let profile = self.selected_profile().cloned();
        let entry = self.play_entry().cloned();
        let has_install = self.active_install().is_some();
        let ready = profile.is_some() && has_install && self.game.is_none();
        let mut target = None;

        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if self.game.is_some() {
                    "プレイ中"
                } else {
                    "プレイ"
                };
                let play = FButton::confirm(label)
                    .forward()
                    .large()
                    .min_size(vec2(220.0, height));
                if ui.add_enabled(ready, play).clicked() {
                    target = Some(
                        entry
                            .as_ref()
                            .map_or(LaunchTarget::MainMenu, PlayEntry::target),
                    );
                }
                ui.spacing_mut().item_spacing.x = 12.0;
                if !has_install {
                    let choose = FButton::new("場所を選ぶ").min_size(vec2(110.0, height));
                    if ui.add(choose).clicked() {
                        self.open_settings_dialog();
                    }
                    ui.colored_label(color::WARNING, "Factorio が見つかりません");
                } else if let Some(game) = &self.game {
                    ui.label(RichText::new(&game.profile_name).color(color::SUCCESS));
                } else if let Some(entry) = &entry {
                    // 長い名前でほかのボタンが押し出されないようにする
                    ui.scope(|ui| {
                        ui.set_max_width((ui.available_width() - 180.0).min(300.0));
                        ui.add(Label::new(entry.name()).truncate());
                    });
                    let menu = FButton::new("メインメニュー").min_size(vec2(140.0, height));
                    if ui.add_enabled(ready, menu).clicked() {
                        target = Some(LaunchTarget::MainMenu);
                    }
                }
                let width = ui.available_width().max(8.0);
                self.status_rect = widgets::drag_filler(ui, vec2(width, height), true);
            });
        });

        if let (Some(target), Some(profile)) = (target, profile) {
            self.play(profile, target, false);
        }
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let Some(toast) = self.toast.as_mut().filter(|toast| now < toast.until) else {
            self.toast = None;
            return;
        };
        let shown = widgets::toast(ctx, self.status_rect, |ui| {
            let undo = FButton::new("元に戻す").small();
            let clicked = toast.undo.is_some() && ui.add(undo).clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                icons::paint(ui.painter(), rect, toast.icon, color::SUCCESS);
                ui.add(Label::new(&toast.text).truncate());
            });
            clicked
        });
        // 読んでいる間や、押そうとしている間は消さない
        if shown.response.contains_pointer() {
            toast.until = toast.until.max(now + 2.0);
        }
        ctx.request_repaint_after(Duration::from_secs_f64(toast.until - now));
        if shown.inner
            && let Some(undo) = self.toast.take().and_then(|toast| toast.undo)
        {
            undo(self);
        }
    }

    /// zip を持ってきている間、落とせる場所を示す。
    fn show_drop_target(&self, ctx: &egui::Context, rect: Rect) {
        let has_zip = ctx.input(|i| {
            i.raw.hovered_files.iter().any(|f| {
                let extension = f.path.as_deref().and_then(Path::extension);
                extension.is_none_or(|e| e.eq_ignore_ascii_case("zip"))
            })
        });
        if has_zip && self.accepts_files() {
            let layer = LayerId::new(egui::Order::Foreground, egui::Id::unique("drop_target"));
            widgets::paint_drop_target(&ctx.layer_painter(layer), rect);
        }
    }

    /// ランチャーの新しいバージョンを裏で調べる。`asked` は、利用者がボタンを押したとき。
    fn check_app_update(&mut self, asked: bool) {
        let job = Job::spawn(&self.ctx, CHECK_APP, move |_| {
            let result = update::check();
            Box::new(move |app| match result {
                Ok(Some(update)) => app.app_update = Some(update),
                Ok(None) => app.app_is_latest = true,
                Err(e) if asked => app.show_error(e.to_string()),
                // 起動したときの確認は、オフラインでも邪魔をしない
                Err(_) => {}
            })
        });
        self.background.push(job);
    }

    /// その名前の処理が裏で動いているか。
    fn is_working(&self, title: &str) -> bool {
        self.background.iter().any(|job| job.title == title)
    }

    /// ランチャーだけを開き直したときや、ランチャーの外から起動されたときに、動いている Factorio を見つける。
    fn attach_running_game(&mut self) {
        let found = self
            .profiles
            .iter()
            .find_map(|p| Some((p.clone(), GameProcess::attach(p)?)));
        if let Some((profile, process)) = found {
            self.watch_game(&profile, process);
        }
    }
}

impl eframe::App for LauncherApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.poll_jobs();
        self.images.poll();
        self.finish_rename();
        self.reload_on_focus();
        self.accept_dropped_files();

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
        let details = CentralPanel::default()
            .frame(widgets::plain_frame(Margin {
                left: 6,
                right: 12,
                top: 8,
                bottom: 4,
            }))
            .show(ui, |ui| self.details(ui));

        // 後に出したものほど手前になる
        let ctx = ui.ctx().clone();
        self.show_drop_target(&ctx, details.response.rect);
        self.show_portal(&ctx);
        self.show_dialog(&ctx);
        self.show_progress(&ctx);
        self.show_toast(&ctx);
        // 進み具合の表示がないまま長く待つことはないが、念のためときどき見る
        if self.foreground.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
        } else {
            // 「3 分前」などの表示を進める
            ctx.request_repaint_after(Duration::from_secs(60));
        }
    }
}
