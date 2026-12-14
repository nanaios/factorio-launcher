//! ランチャー自身の更新。新しいバージョンを裏で調べ、インストーラーで入れたものなら、その場で入れ替える。

use std::time::Instant;

use eframe::egui;
use factorio_launcher_core::{
    APP_NAME, Version, format,
    update::{self, AppUpdate, Installer},
};

use super::{
    CHECK_APP, LauncherApp, actions,
    dialogs::{Action, Dialog},
};
use crate::{
    desktop::{About, Notice, NoticeButton, Signal},
    jobs::Job,
    widgets::{FButton, dialog, dialog_body, dialog_buttons, form_row},
};

impl LauncherApp {
    /// ランチャーの新しいバージョンを裏で調べる。`asked` は、利用者がボタンを押したとき。
    pub(super) fn check_app_update(&mut self, asked: bool) {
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
            let button = if installer_to_use(&update).is_some() {
                NoticeButton::Signal("更新", Signal::Update)
            } else {
                NoticeButton::Url("入手", update.url.clone())
            };
            self.tell(Notice {
                about: About::AppUpdate,
                title: format!("{APP_NAME} {} が公開されました", update.version),
                body: String::new(),
                button: Some(button),
            });
        }
        self.app_update = Some(update);
    }

    /// 新しいバージョンのダイアログを開く。ほかのダイアログや処理の途中なら、邪魔をしない。
    pub(super) fn open_app_update(&mut self) {
        if self.app_update.is_some() && self.dialog.is_none() && self.foreground.is_none() {
            self.dialog = Some(Dialog::AppUpdate);
        }
    }

    /// 新しいバージョンと今のバージョン。インストーラーで入れたものなら「更新する」、zip 版なら「入手する」
    /// （リリースのページを開く）。何が起きるかは README に書き、ここには書かない（DESIGN.md の 9 章）。
    pub(super) fn app_update_dialog(&self, ctx: &egui::Context) -> Action {
        let Some(update) = &self.app_update else {
            return Action::Close;
        };
        let installer = installer_to_use(update);
        // ランチャーが終わると、遊び終わった後の片付け（`launch::after_exit`）が飛ぶので、遊んでいる間は押せなくする
        let playing = self.game.is_some();
        let mut open_page = false;
        let title = "ランチャーの更新";
        let ((cancelled, confirmed), close) = dialog(ctx, "app_update", title, 440.0, |ui| {
            dialog_body(ui, |ui| {
                form_row(ui, "新しいバージョン", |ui| {
                    ui.horizontal(|ui| {
                        ui.label(update.version.to_string());
                        open_page = ui.add(FButton::new("変更点").small()).clicked();
                    });
                });
                form_row(ui, "今のバージョン", |ui| {
                    ui.label(update::current_version().to_string());
                });
            });
            let confirm = if installer.is_some() {
                FButton::confirm("更新する").enabled(!playing)
            } else {
                FButton::confirm("入手する")
            };
            dialog_buttons(ui, Some(FButton::danger("キャンセル")), confirm)
        });
        if open_page {
            let url = update.url.clone();
            return Action::keep_and(move |app| app.open_url(url));
        }
        if confirmed {
            let url = update.url.clone();
            return match installer.cloned() {
                Some(installer) => {
                    let version = update.version;
                    Action::run(move |app| app.install_app_update(installer, version))
                }
                None => Action::run(move |app| app.open_url(url)),
            };
        }
        Action::close_or_keep(cancelled || close)
    }

    /// インストーラーを落として動かし、ランチャーを終わらせる。インストーラーが入れ替えて、起動し直す。
    fn install_app_update(&mut self, installer: Installer, version: Version) {
        if self.game.is_some() {
            return;
        }
        self.run_foreground(format!("{APP_NAME} {version} に更新"), move |job| {
            let result = update::download(
                &installer,
                &|received, total| {
                    let (size, fraction) = match total {
                        Some(total) => (
                            format!(
                                "（{} / {}）",
                                format::file_size(received),
                                format::file_size(total)
                            ),
                            actions::fraction(received, total),
                        ),
                        None => (String::new(), None),
                    };
                    job.report(format!("{}{size}", installer.name), fraction);
                },
                job.cancel_flag(),
            );
            Box::new(
                move |app| match result.and_then(|path| update::run_installer(&path)) {
                    Ok(()) => app.quit(),
                    Err(e) => app.report(e),
                },
            )
        });
    }
}

/// このランチャーを入れ替えるのに使うインストーラー。zip から出して使っているときや、リリースに見当たらないときは `None`。
fn installer_to_use(update: &AppUpdate) -> Option<&Installer> {
    update
        .installer
        .as_ref()
        .filter(|_| update::installed_with_setup())
}
