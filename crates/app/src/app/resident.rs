//! トレイへの常駐と、ウィンドウを見ていない間の知らせ。

use std::{
    cmp::Reverse,
    time::{Duration, Instant},
};

use eframe::egui::{self, ViewportCommand};
use factorio_launcher_core::{Profile, instance::FirstInstance, os};

use super::{CHECK_APP, LauncherApp, dialogs::Dialog};
use crate::desktop::{About, Desktop, Notice, Signal, TrayProfile};

/// 常駐している間に、ランチャーの更新を確かめる間隔。
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// トレイのメニューに並べるプロファイルの数。
const TRAY_PROFILES: usize = 5;

impl LauncherApp {
    /// トレイと通知を用意し、2 つ目に起動されたランチャーからの合図を受け取り始める。
    pub fn connect_desktop(&mut self, first: Option<FirstInstance>) {
        let desktop = Desktop::new(&self.ctx, &self.data_dir);
        if let Some(first) = first {
            let sender = desktop.sender();
            first.listen(move |request| sender.send(request));
        }
        self.desktop = Some(desktop);
        self.apply_resident();
    }

    /// 常駐の設定に合わせて、トレイのアイコンを出すか片付ける。
    pub(super) fn apply_resident(&mut self) {
        let scale = self
            .ctx
            .native_pixels_per_point()
            .unwrap_or_else(|| self.ctx.pixels_per_point());
        if let Some(desktop) = &mut self.desktop {
            desktop.set_tray(self.settings.resident, scale);
        }
    }

    /// トレイのメニューのプロファイルを、今の状態に合わせる。最後に遊んだものから並べる。
    pub(super) fn update_tray_menu(&mut self) {
        if self.desktop.is_none() {
            return;
        }
        // 処理の途中で起動すると、書き換えている途中の Mod やセーブを Factorio が読んでしまう
        let can_play = self.can_play() && self.foreground.is_none();
        let mut recent: Vec<&Profile> = self.profiles.iter().collect();
        // 遊んだことのないものは後ろに、最初の画面と同じ順で並ぶ
        recent.sort_by_key(|p| Reverse(p.meta.last_played_at));
        let items = recent
            .into_iter()
            .take(TRAY_PROFILES)
            .map(|p| TrayProfile {
                id: p.id.clone(),
                name: p.name().to_owned(),
                enabled: can_play,
                playing: self.is_running(&p.id),
            })
            .collect();
        if let Some(desktop) = &mut self.desktop {
            desktop.set_tray_profiles(items);
        }
    }

    /// 届いた合図に応える。
    pub(super) fn handle_signals(&mut self) {
        while let Some(signal) = self.desktop.as_ref().and_then(Desktop::next_signal) {
            match signal {
                Signal::Show => self.show_window(),
                Signal::Quit => self.quit(),
                Signal::Play(id) => self.play_from_tray(&id),
                Signal::Update => {
                    self.show_window();
                    self.open_app_update();
                }
                Signal::OpenLog(id) => {
                    let profile = self.profiles.iter().find(|p| p.id == id);
                    match profile.map(|p| os::open(&p.log_file())) {
                        Some(Ok(())) => {}
                        Some(Err(e)) => {
                            self.show_window();
                            self.dialog = Some(Dialog::Error(e.to_string()));
                        }
                        // 通知を出した後に、プロファイルが消されている
                        None => self.show_window(),
                    }
                }
            }
        }
    }

    /// トレイのメニューで選ばれたプロファイルで、最初の画面の「プレイ」と同じように遊ぶ。
    fn play_from_tray(&mut self, id: &str) {
        let profile = self.profiles.iter().find(|p| p.id == id).cloned();
        let Some(profile) = profile.filter(|_| self.foreground.is_none()) else {
            // メニューを開いている間に、消されたか、ほかの処理が始まった
            return self.show_window();
        };
        // 確かめることやエラーがあれば、隠れていても見えるようにウィンドウを出す
        let open = self.dialog.take();
        self.play_latest(profile);
        if self.dialog.is_some() {
            self.show_window();
        } else {
            self.dialog = open;
        }
    }

    /// ウィンドウを、隠れていても最小化されていても手前に出す。
    fn show_window(&mut self) {
        self.in_tray = false;
        for command in [
            ViewportCommand::Visible(true),
            ViewportCommand::Minimized(false),
            ViewportCommand::Focus,
        ] {
            self.ctx.send_viewport_cmd(command);
        }
        // 知らせたことは、ウィンドウを見れば分かる
        if let Some(desktop) = &mut self.desktop {
            desktop.clear_notices();
        }
    }

    /// 常駐していても、ランチャーを終わらせる。
    pub(super) fn quit(&mut self) {
        self.quitting = true;
        self.ctx.send_viewport_cmd(ViewportCommand::Close);
        // 閉じる命令は、次に動いたときに効く
        self.ctx.request_repaint();
    }

    /// ウィンドウを閉じられたら、終わる代わりにトレイに隠す。
    ///
    /// 隠れているウィンドウを閉じようとするのは、利用者ではなくほかのプログラム（インストーラーなど）なので、
    /// そのときは終わる。
    pub(super) fn hide_on_close(&mut self, ctx: &egui::Context) {
        let has_tray = self.desktop.as_ref().is_some_and(Desktop::has_tray);
        let closing = ctx.input(|i| i.viewport().close_requested());
        if !closing || !has_tray || self.quitting || self.in_tray {
            return;
        }
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        self.in_tray = true;
        if !self.settings.told_resident
            && let Some(desktop) = &mut self.desktop
        {
            // 終了のボタンは付けない。一度しか出ないので、次からも使えるトレイのメニューを教える
            desktop.notify(&Notice {
                about: About::Resident,
                title: "トレイで待機しています".to_owned(),
                body: "ウィンドウを閉じても終了しません。トレイのアイコンを右クリックすると、\
                       プロファイルの起動や終了ができます。"
                    .to_owned(),
                button: None,
            });
            self.settings.told_resident = true;
            self.save_settings();
        }
    }

    /// ウィンドウを見ていない間に起きたことを、Windows の通知で知らせる。
    pub(super) fn tell(&mut self, notice: Notice) {
        if !self.focused
            && let Some(desktop) = &mut self.desktop
        {
            desktop.notify(&notice);
        }
    }

    /// [`tell`](Self::tell) の、ボタンのないもの。
    pub(super) fn tell_result(&mut self, title: impl Into<String>, body: impl Into<String>) {
        self.tell(Notice {
            about: About::Job,
            title: title.into(),
            body: body.into(),
            button: None,
        });
    }

    /// 動かしたままでも新しいバージョンに気付けるよう、ときどき確かめ直す。
    pub(super) fn recheck_app_update(&mut self) {
        if !self.settings.check_updates || self.is_working(CHECK_APP) {
            return;
        }
        let since_last = self.checked_update_at.as_ref().map(Instant::elapsed);
        match since_last.and_then(|elapsed| CHECK_INTERVAL.checked_sub(elapsed)) {
            // 隠れている間は誰も描き直しを頼まないので、次に確かめる時刻に起こしてもらう
            Some(left) => self.ctx.request_repaint_after(left),
            None => self.check_app_update(false),
        }
    }
}
