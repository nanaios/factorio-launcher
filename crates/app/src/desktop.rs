//! ウィンドウの外とのやり取り。常駐のトレイ、Windows の通知、2 つ目に起動されたランチャーからの合図。
//!
//! どれもウィンドウが隠れている間も届く。届いたものは [`Signal`] にして送り、画面のスレッドで処理する。
//! トレイと通知は Windows にだけある。

use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui;
use factorio_launcher_core::{DataDir, instance::Request};

use platform::{Notifier, Tray};

/// ウィンドウの外から届く合図。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signal {
    /// ウィンドウを出す
    Show,
    /// ランチャーを終わらせる
    Quit,
    /// この ID のプロファイルの、Factorio のログを開く
    OpenLog(String),
    /// この ID のプロファイルで遊ぶ（最後に遊んだものから始める）
    Play(String),
    /// ランチャーの更新のダイアログを出す
    Update,
}

/// 通知に付ける文字列の、[`Signal::OpenLog`] の頭
#[cfg_attr(not(windows), allow(dead_code))]
const LOG_PREFIX: &str = "log:";

/// [`Signal::Play`] の頭
#[cfg_attr(not(windows), allow(dead_code))]
const PLAY_PREFIX: &str = "play:";

#[cfg_attr(not(windows), allow(dead_code))]
impl Signal {
    /// 通知やトレイのメニューに付けて、押されたときに返ってくる文字列。
    fn to_action(&self) -> String {
        match self {
            Self::Show => "show".to_owned(),
            Self::Quit => "quit".to_owned(),
            Self::Update => "update".to_owned(),
            Self::OpenLog(id) => format!("{LOG_PREFIX}{id}"),
            Self::Play(id) => format!("{PLAY_PREFIX}{id}"),
        }
    }

    /// 前のバージョンが出した通知から来ることもあるので、分からないものはウィンドウを出すだけにする。
    fn from_action(action: &str) -> Self {
        if let Some(id) = action.strip_prefix(LOG_PREFIX) {
            Self::OpenLog(id.to_owned())
        } else if let Some(id) = action.strip_prefix(PLAY_PREFIX) {
            Self::Play(id.to_owned())
        } else if action == "quit" {
            Self::Quit
        } else if action == "update" {
            Self::Update
        } else {
            Self::Show
        }
    }
}

impl From<Request> for Signal {
    fn from(request: Request) -> Self {
        match request {
            Request::Show => Self::Show,
            Request::Quit => Self::Quit,
        }
    }
}

/// 合図の送り手。ウィンドウが隠れていても、画面のスレッドを起こす。
#[derive(Clone)]
pub struct SignalSender {
    ctx: egui::Context,
    sender: Sender<Signal>,
}

impl SignalSender {
    pub fn send(&self, signal: impl Into<Signal>) {
        let _ = self.sender.send(signal.into());
        self.ctx.request_repaint();
    }
}

/// 通知 1 件。
pub struct Notice {
    /// 何についての通知か。同じものの前の通知とは置き換わる
    pub about: About,
    pub title: String,
    pub body: String,
    pub button: Option<NoticeButton>,
}

#[derive(Clone, Copy, Debug)]
pub enum About {
    /// 常駐していること
    Resident,
    /// 遊んでいた Factorio
    Game,
    /// 裏で行っていた処理
    Job,
    /// ランチャーの更新
    AppUpdate,
}

/// 通知のボタン。本体を押すと、いつもウィンドウが出る。
pub enum NoticeButton {
    Signal(&'static str, Signal),
    /// ブラウザで開く
    Url(&'static str, String),
}

/// トレイのメニューに並べるプロファイル。押すと、そのプロファイルで遊ぶ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayProfile {
    pub id: String,
    pub name: String,
    /// 今すぐ起動できる
    pub enabled: bool,
    /// このプロファイルで遊んでいる
    pub playing: bool,
}

/// ウィンドウの外にあるもの。
pub struct Desktop {
    sender: SignalSender,
    receiver: Receiver<Signal>,
    tray: Option<Tray>,
    /// トレイのメニューに並べているプロファイル
    tray_profiles: Vec<TrayProfile>,
    notifier: Option<Notifier>,
    /// 通知を出してから、まだ片付けていない
    has_notices: bool,
}

impl Desktop {
    pub fn new(ctx: &egui::Context, data_dir: &DataDir) -> Self {
        let (sender, receiver) = mpsc::channel();
        let sender = SignalSender {
            ctx: ctx.clone(),
            sender,
        };
        Self {
            notifier: Notifier::register(data_dir, &sender),
            tray: None,
            tray_profiles: Vec::new(),
            sender,
            receiver,
            has_notices: false,
        }
    }

    pub fn sender(&self) -> SignalSender {
        self.sender.clone()
    }

    /// 届いた合図を、順に 1 つ取り出す。
    pub fn next_signal(&self) -> Option<Signal> {
        self.receiver.try_recv().ok()
    }

    /// トレイのアイコンを出すか、片付ける。`scale` は画面の拡大率。
    pub fn set_tray(&mut self, shown: bool, scale: f32) {
        if !shown {
            self.tray = None;
        } else if self.tray.is_none() {
            self.tray = Tray::new(&self.sender, scale, &self.tray_profiles);
        }
    }

    /// トレイのメニューのプロファイルを並べ替える。変わっていなければ何もしない。
    pub fn set_tray_profiles(&mut self, profiles: Vec<TrayProfile>) {
        if profiles == self.tray_profiles {
            return;
        }
        if let Some(tray) = &mut self.tray {
            tray.set_profiles(&profiles);
        }
        self.tray_profiles = profiles;
    }

    /// トレイにアイコンがあり、ウィンドウを隠しても戻せるか。
    pub fn has_tray(&self) -> bool {
        self.tray.is_some()
    }

    pub fn notify(&mut self, notice: &Notice) {
        if let Some(notifier) = &self.notifier {
            notifier.show(notice);
            self.has_notices = true;
        }
    }

    /// 出した通知を、通知センターからも消す。
    pub fn clear_notices(&mut self) {
        if std::mem::take(&mut self.has_notices)
            && let Some(notifier) = &self.notifier
        {
            notifier.clear();
        }
    }
}

/// 通知の送り主の登録を消す。アンインストールするときに呼ぶ。
pub fn unregister_notifier() {
    Notifier::unregister();
}

#[cfg(windows)]
mod platform {
    use std::{fs, sync::Arc, time::Duration};

    use factorio_launcher_core::{APP_NAME, DataDir};
    use oshirase::{Button, Event, Toast};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
        menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    };

    use super::{About, Notice, NoticeButton, Signal, SignalSender, TrayProfile};

    /// 通知の送り主の ID。変えると、Windows からは別のアプリに見える。
    const APP_ID: &str = "nanaios.FactorioLauncher";

    /// トレイのアイコン。左クリックでウィンドウが出て、右クリックでメニューが出る。
    pub struct Tray {
        icon: TrayIcon,
        /// 付けているメニュー
        menu: Option<Menu>,
        /// 1 つ前に付けたメニュー。開いている間に作り直しても、Windows が使っているものを消さないよう、
        /// 次に作り直すまで持っておく
        previous: Option<Menu>,
    }

    impl Tray {
        /// アイコンを出せなければ `None`。
        pub fn new(signals: &SignalSender, scale: f32, profiles: &[TrayProfile]) -> Option<Self> {
            let sender = signals.clone();
            TrayIconEvent::set_event_handler(Some(move |event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    sender.send(Signal::Show);
                }
            }));
            // メニューの項目の ID は、押されたときにする合図の文字列にしてある
            let sender = signals.clone();
            MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
                sender.send(Signal::from_action(event.id().as_ref()));
            })));

            let icon = TrayIconBuilder::new()
                .with_tooltip(APP_NAME)
                .with_icon(icon(scale)?)
                .with_menu_on_left_click(false)
                .build()
                .ok()?;
            let mut tray = Self {
                icon,
                menu: None,
                previous: None,
            };
            tray.set_profiles(profiles);
            Some(tray)
        }

        /// 右クリックのメニューを作り直す。
        pub fn set_profiles(&mut self, profiles: &[TrayProfile]) {
            let Some(menu) = menu(profiles) else {
                return;
            };
            self.icon.set_menu(Some(Box::new(menu.clone())));
            self.previous = self.menu.replace(menu);
        }
    }

    /// プロファイルを並べ、その下に「開く」と「終了」を置いたメニュー。
    fn menu(profiles: &[TrayProfile]) -> Option<Menu> {
        let menu = Menu::new();
        for profile in profiles {
            // `&` は、次の文字をアクセスキーにする印になる
            let mut text = profile.name.replace('&', "&&");
            if profile.playing {
                text.push_str("（プレイ中）");
            }
            let id = Signal::Play(profile.id.clone()).to_action();
            menu.append(&MenuItem::with_id(id, text, profile.enabled, None))
                .ok()?;
        }
        if !profiles.is_empty() {
            menu.append(&PredefinedMenuItem::separator()).ok()?;
        }
        menu.append_items(&[
            &MenuItem::with_id(Signal::Show.to_action(), "開く", true, None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id(Signal::Quit.to_action(), "終了", true, None),
        ])
        .ok()?;
        Some(menu)
    }

    /// アプリのアイコンのうち、画面の拡大率に合わせて描いた絵。
    fn icon(scale: f32) -> Option<Icon> {
        let side = (16.0 * scale).round() as u32;
        let embedded = Icon::from_resource(crate::ICON_RESOURCE, Some((side, side)));
        // リソースコンパイラのない環境でビルドすると、埋め込まれていない
        embedded.ok().or_else(|| {
            let icon = eframe::icon_data::from_png_bytes(crate::ICON).ok()?;
            Icon::from_rgba(icon.rgba, icon.width, icon.height).ok()
        })
    }

    /// 通知の送り主。失敗しても、ランチャーはそのまま使えるので何も言わない。
    pub struct Notifier(oshirase::Notifier);

    impl Notifier {
        pub fn register(data_dir: &DataDir, signals: &SignalSender) -> Option<Self> {
            // 通知のアイコンは、ファイルからしか読まれない
            let icon = data_dir.notice_icon_file();
            if fs::read(&icon).is_ok_and(|old| old == crate::ICON) {
                // 前に書いたものと同じ
            } else if let Some(dir) = icon.parent() {
                let _ = fs::create_dir_all(dir).and_then(|()| fs::write(&icon, crate::ICON));
            }

            let sender = signals.clone();
            let on_event = move |event| {
                if let Event::Clicked(click) = event {
                    sender.send(Signal::from_action(&click.action));
                }
            };
            let notifier = if data_dir.is_overridden() {
                // 開発用のデータで動かしているもの。インストールしたものの登録を書き換えないよう、分けておく。
                // 終わった後に押されても起動させない（環境変数がないので、本物のデータで動いてしまう）
                let app_id = format!("{APP_ID}.Dev");
                oshirase::Notifier::builder(app_id, format!("{APP_NAME}（開発用）"))
            } else {
                oshirase::Notifier::builder(APP_ID, APP_NAME).launch_on_click()
            };
            let icon = std::path::absolute(icon).ok()?;
            let notifier = notifier.icon(icon).on_event(on_event).register();
            notifier.ok().map(Self)
        }

        pub fn show(&self, notice: &Notice) {
            let mut toast = Toast::new(&notice.title)
                .on_click(Signal::Show.to_action())
                .tag(format!("{:?}", notice.about));
            if !notice.body.is_empty() {
                toast = toast.body(&notice.body);
            }
            toast = match &notice.button {
                Some(NoticeButton::Signal(label, signal)) => {
                    toast.button(Button::new(*label, signal.to_action()))
                }
                Some(NoticeButton::Url(label, url)) => toast.button(Button::open(*label, url)),
                None => toast,
            };
            if matches!(notice.about, About::Resident) {
                // ランチャーが終わった後まで残っていると、うそになる
                toast = toast.expires_in(Duration::from_secs(10 * 60));
            }
            let _ = self.0.show(&toast);
        }

        pub fn clear(&self) {
            let _ = self.0.clear();
        }

        pub fn unregister() {
            let _ = oshirase::Notifier::unregister(APP_ID);
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use factorio_launcher_core::DataDir;

    use super::{Notice, SignalSender, TrayProfile};

    pub struct Tray;

    impl Tray {
        pub fn new(
            _signals: &SignalSender,
            _scale: f32,
            _profiles: &[TrayProfile],
        ) -> Option<Self> {
            None
        }

        pub fn set_profiles(&mut self, _profiles: &[TrayProfile]) {}
    }

    pub struct Notifier;

    impl Notifier {
        pub fn register(_data_dir: &DataDir, _signals: &SignalSender) -> Option<Self> {
            None
        }

        pub fn show(&self, _notice: &Notice) {}

        pub fn clear(&self) {}

        pub fn unregister() {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_round_trip() {
        for signal in [
            Signal::Show,
            Signal::Quit,
            Signal::OpenLog("krastorio-2".to_owned()),
            Signal::OpenLog("_standard".to_owned()),
            Signal::Play("krastorio-2".to_owned()),
            Signal::Play("_standard".to_owned()),
        ] {
            assert_eq!(Signal::from_action(&signal.to_action()), signal);
        }
        assert_eq!(Signal::from_action(""), Signal::Show);
        assert_eq!(Signal::from_action("from-the-future"), Signal::Show);
    }
}
