//! ランチャーの画面と状態。
//!
//! プロファイルのタイルが並ぶ最初の画面（`home`）、開いたプロファイルの画面（`profile_view`）、
//! Mod を探す画面（`portal_view`）を切り替える。1 つの画面にはその場で要るものだけを置き、
//! ほかの操作は右クリックと「⋯」のメニュー、たまにしか使わないものはダイアログに分ける。
//!
//! 使い方や仕組みの説明は画面に書かず、README に書く（DESIGN.md の 9 章）。
//!
//! このファイルは状態と画面の骨組みだけを持ち、中身は下のモジュールに分ける。

mod actions;
mod dialogs;
mod home;
mod mods_tab;
mod portal_view;
mod profile_settings;
mod profile_view;
mod resident;
mod saves_tab;
mod tray_menu;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use eframe::egui::{
    self, Align, CentralPanel, Event, Key, Label, LayerId, Layout, Margin, OpenUrl, Panel,
    PointerButton, Popup, RawInput, Rect, Sense, Ui, vec2,
};
use factorio_launcher_core::{
    APP_NAME, DataDir, FactorioInstall, GameProcess, InstallSource, MainData, PlayEntry, Profile,
    ProfileStore, Settings, Version, factorio,
    mods::{ModCache, ProfileMods},
    os,
    portal::{Catalog, Portal},
    update::{self, AppUpdate},
};

use crate::{
    desktop::{About, Desktop, Notice, NoticeButton},
    icons::{self, Icon},
    images::Images,
    jobs::Job,
    theme::{self, color},
    widgets::{self, FButton},
};

use dialogs::Dialog;
use portal_view::PortalView;
use profile_settings::Rename;
use saves_tab::SavesView;
use tray_menu::TrayMenu;

/// ランチャーの更新を裏で調べる処理の名前。
const CHECK_APP: &str = "更新の確認";

/// 下の行のボタンの高さ。
const BOTTOM_BUTTON_HEIGHT: f32 = 40.0;

/// プロファイルの画面のタブ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Saves,
    Mods,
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
    /// 開いているプロファイル。`None` なら最初の画面を出す
    selected: Option<String>,
    /// 開いているプロファイルのセーブとサーバー・Mod（開いたときに読み直す）
    entries: Result<Vec<PlayEntry>, String>,
    mods: Result<ProfileMods, String>,
    /// 開いているプロファイルの Mod の、Mod Portal にある新しいバージョン
    mod_updates: HashMap<String, Version>,
    mod_filter: String,
    saves_view: SavesView,
    tab: Tab,
    rename: Option<Rename>,

    images: Images,
    /// Mod Portal の一覧。一度読んだら閉じても持っておく
    catalog: Option<Arc<Catalog>>,
    /// Mod を探す画面。`None` なら開いていない
    portal_view: Option<PortalView>,
    dialog: Option<Dialog>,
    /// 終わるまで操作を止めて、進み具合を見せる処理
    foreground: Option<Job>,
    background: Vec<Job>,
    game: Option<RunningGame>,
    toast: Option<Toast>,
    /// 知らせを重ねる場所。ボタンを隠さないよう、下の行の縦縞に合わせる
    status_rect: Rect,
    app_update: Option<AppUpdate>,
    /// 確かめたら、ランチャーは最新だった
    app_is_latest: bool,
    /// ランチャーの更新を最後に確かめた時刻
    checked_update_at: Option<Instant>,
    /// トレイ・通知・ほかの起動からの合図。画面だけを動かすときは `None`
    desktop: Option<Desktop>,
    /// 閉じられて、トレイに隠れている
    in_tray: bool,
    /// トレイのアイコンの右クリックで開いたメニュー
    tray_menu: Option<TrayMenu>,
    /// 常駐していても、次に閉じるときに終わる
    quitting: bool,
    /// 前に動いたときに、ウィンドウが手前にあったか
    focused: bool,
    /// 前のフレームで、入力欄などを選んでいたか
    had_focus: bool,
    /// この時刻（egui の時計）まで、クリックを受け付けない
    ignore_clicks_until: f64,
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
            selected: None,
            settings,
            entries: Ok(Vec::new()),
            mods: Err(String::new()),
            mod_updates: HashMap::new(),
            mod_filter: String::new(),
            saves_view: SavesView::default(),
            tab: Tab::Saves,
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
            checked_update_at: None,
            desktop: None,
            in_tray: false,
            tray_menu: None,
            quitting: false,
            focused: true,
            had_focus: false,
            ignore_clicks_until: 0.0,
        };
        app.detect_factorio();
        app.reload_profiles();
        app.attach_running_game();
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
            self.selected = None;
            self.portal_view = None;
        }
        self.reload_contents();
    }

    /// 開いているプロファイルの Mod とセーブを読み直す。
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
        // 隠れている間も変わるのは `raw` のほうだけ
        let focused = self.ctx.input(|i| i.raw.focused);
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

    /// プロファイルの画面を開く。
    fn open_profile(&mut self, id: String) {
        self.show_contents_of(Some(id));
    }

    /// 最初の画面に戻る。
    fn close_profile(&mut self) {
        self.show_contents_of(None);
    }

    fn show_contents_of(&mut self, id: Option<String>) {
        if self.selected == id {
            return;
        }
        self.selected = id;
        self.mod_updates.clear();
        self.mod_filter.clear();
        self.saves_view = SavesView::default();
        self.toast = None;
        self.reload_contents();
    }

    /// Esc とマウスの戻るボタンで、1 つ前の画面に戻る。
    fn go_back_by_key(&mut self) {
        let (escape, mouse) = self.ctx.input(|i| {
            let mouse = i.pointer.button_pressed(PointerButton::Extra1);
            (i.key_pressed(Key::Escape), mouse)
        });
        let covered =
            self.dialog.is_some() || self.foreground.is_some() || Popup::is_any_open(&self.ctx);
        if covered {
            return;
        }
        if self.portal_view.is_some() {
            if escape || mouse {
                self.portal_view = None;
            }
        } else if mouse || (escape && !self.had_focus) {
            // 入力欄を選んでいるときの Esc は、欄から離れるだけにする
            self.close_profile();
        }
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.settings.save(&self.data_dir.settings_file()) {
            self.show_error(e.to_string());
        }
    }

    pub fn show_error(&mut self, message: String) {
        self.tell_result("エラーが起きました", &message);
        self.dialog = Some(Dialog::Error(message));
    }

    /// 操作の結果を少しの間だけ出す。一覧の変化を見れば分かるときは出さない。
    fn notify(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.tell_result(&text, "");
        self.toast = Some(Toast {
            icon: Icon::Check,
            text,
            undo: None,
            until: self.ctx.input(|i| i.time) + 5.0,
        });
    }

    /// 確認を出さずに消したものの名前を、「元に戻す」と一緒に出す。
    fn notify_removed(&mut self, name: impl Into<String>, undo: impl FnOnce(&mut Self) + 'static) {
        self.notify_undoable(Icon::Trash, name.into(), undo);
    }

    /// 確認を出さずに書き換えたことを、「元に戻す」と一緒に出す。
    fn notify_changed(&mut self, text: impl Into<String>, undo: impl FnOnce(&mut Self) + 'static) {
        self.notify_undoable(Icon::Check, text.into(), undo);
    }

    fn notify_undoable(
        &mut self,
        icon: Icon,
        text: String,
        undo: impl FnOnce(&mut Self) + 'static,
    ) {
        self.toast = Some(Toast {
            icon,
            text,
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

    /// 今すぐ Factorio を起動できるか。
    fn can_play(&self) -> bool {
        self.active_install().is_some() && self.game.is_none()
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

    /// ウィンドウに落とされた zip を、開いているプロファイルに追加する。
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

    /// Factorio が見つからないことと、場所を選ぶボタン。
    fn missing_factorio(&mut self, ui: &mut Ui) {
        let choose = FButton::new("場所を選ぶ").min_size(vec2(110.0, BOTTOM_BUTTON_HEIGHT));
        if ui.add(choose).clicked() {
            self.open_settings_dialog();
        }
        ui.colored_label(color::WARNING, "Factorio が見つかりません");
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let Some(toast) = self.toast.as_mut().filter(|toast| now < toast.until) else {
            self.toast = None;
            return;
        };
        // ほかの処理が終わるのを待っている間は、押せなくする
        let idle = self.foreground.is_none();
        let shown = widgets::toast(ctx, self.status_rect, |ui| {
            let undo = FButton::new("元に戻す").small().enabled(idle);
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
        self.checked_update_at = Some(Instant::now());
        let job = Job::spawn(&self.ctx, CHECK_APP, move |_| {
            let result = update::check();
            Box::new(move |app| match result {
                Ok(Some(update)) => app.found_app_update(update),
                Ok(None) => app.app_is_latest = true,
                Err(e) if asked => app.show_error(e.to_string()),
                // 起動したときの確認は、オフラインでも邪魔をしない
                Err(_) => {}
            })
        });
        self.background.push(job);
    }

    fn found_app_update(&mut self, update: AppUpdate) {
        if self.app_update.as_ref() != Some(&update) {
            self.tell(Notice {
                about: About::AppUpdate,
                title: format!("{APP_NAME} {} が公開されました", update.version),
                body: String::new(),
                button: Some(NoticeButton::Url("入手", update.url.clone())),
            });
        }
        self.app_update = Some(update);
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
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut RawInput) {
        if input.time.is_some_and(|now| now < self.ignore_clicks_until) {
            let is_press = |e: &Event| matches!(e, Event::PointerButton { pressed: true, .. });
            input.events.retain(|e| !is_press(e));
        }
    }

    /// ウィンドウが隠れている間も呼ばれる。画面を描くことのほかは、ここで行う。
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.reload_on_focus();
        self.poll_jobs();
        self.handle_signals();
        self.hide_on_close(ctx);
        self.recheck_app_update();
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.images.poll();
        self.finish_rename();
        self.accept_dropped_files();

        self.go_back_by_key();

        // ウィンドウ全体を Factorio のウィンドウの地にする。パネルは地を塗らずに上に重ねる
        widgets::paint_window(ui, ui.max_rect());
        let ctx = ui.ctx().clone();
        if self.portal_view.is_some() {
            self.portal_screen(ui);
        } else if let Some(profile) = self.selected_profile().cloned() {
            let pane = self.profile_screen(ui, &profile);
            self.show_drop_target(&ctx, pane);
        } else {
            self.home_screen(ui);
        }

        // 後に出したものほど手前になる
        self.show_dialog(&ctx);
        self.show_progress(&ctx);
        self.show_toast(&ctx);
        // 別のウィンドウなので、最後に描く
        self.show_tray_menu(&ctx);
        self.had_focus = ctx.memory(|m| m.focused().is_some());
        // 進み具合の表示がないまま長く待つことはないが、念のためときどき見る
        if self.foreground.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
        } else {
            // 「3 分前」などの表示を進める
            ctx.request_repaint_after(Duration::from_secs(60));
        }
    }
}

// ---------------------------------------------------------------------------
// どの画面にも共通の組み方。くぼんだパネルの縁は外側 4 ポイントに描くので、余白はどこも 4 以上にする

/// 題名の行。
fn top_panel(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let margin = Margin {
        top: 8,
        bottom: 4,
        ..Margin::symmetric(12, 0)
    };
    Panel::top("top")
        .frame(widgets::plain_frame(margin))
        .show_separator_line(false)
        .show(ui, add);
}

/// 下のボタンの行。
fn bottom_panel(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let margin = Margin {
        top: 4,
        bottom: 12,
        ..Margin::symmetric(12, 0)
    };
    Panel::bottom("bottom")
        .frame(widgets::plain_frame(margin))
        .show_separator_line(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            add(ui);
        });
}

/// 残りの場所いっぱいの中身。
fn center_panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let margin = Margin {
        top: 8,
        bottom: 12,
        ..Margin::symmetric(12, 0)
    };
    CentralPanel::default()
        .frame(widgets::plain_frame(margin))
        .show(ui, add)
        .inner
}

/// 下の行の左端の「戻る」。押されたら `true`。
fn back_button(ui: &mut Ui) -> bool {
    let back = FButton::new("戻る").back();
    let back = back.min_size(vec2(120.0, BOTTOM_BUTTON_HEIGHT));
    ui.add(back).clicked()
}

/// 下の行の残りをつまみの縦縞で埋め、その場所を返す。
fn fill_with_stripes(ui: &mut Ui) -> Rect {
    let width = ui.available_width().max(8.0);
    widgets::drag_filler(ui, vec2(width, BOTTOM_BUTTON_HEIGHT), true)
}
