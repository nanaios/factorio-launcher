//! プロファイルの設定のダイアログ。変えたらすぐに保存する。

use std::path::PathBuf;

use eframe::egui::{self, Id, Key, Ui};
use factorio_launcher_core::Profile;

use super::{LauncherApp, dialogs::Action};
use crate::widgets::{
    FButton, checkbox, dialog, dialog_body, dialog_buttons, form_row, text_field,
};

/// 打ち込んでいる途中の、プロファイルの新しい名前。
pub(super) struct Rename {
    profile_id: String,
    name: String,
    /// 入力欄の ID
    field: Id,
}

impl LauncherApp {
    pub(super) fn profile_settings_dialog(
        &mut self,
        ctx: &egui::Context,
        profile_id: &str,
    ) -> Action {
        let profile = self.profiles.iter().find(|p| p.id == profile_id);
        let Some(profile) = profile.cloned() else {
            return Action::Close;
        };
        let mut action = Action::Keep;
        let title = "プロファイルの設定";
        let ((_, closed), close) = dialog(ctx, "profile_settings", title, 460.0, |ui| {
            dialog_body(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                form_row(ui, "名前", |ui| self.name_field(ui, &profile));
                // 標準プロファイルは共有の元になる側で、切り替えるものがない
                if !profile.is_standard() {
                    form_row(ui, "ブループリント", |ui| {
                        let mut share = profile.meta.share_blueprints;
                        if checkbox(ui, &mut share, "ほかのプロファイルと共有").changed()
                        {
                            let profile = profile.clone();
                            action = Action::keep_and(move |app| {
                                app.set_share_blueprints(profile, share);
                            });
                        }
                    });
                }
                form_row(ui, "ファイル", |ui| {
                    ui.horizontal(|ui| {
                        if ui.add(FButton::new("フォルダ")).clicked() {
                            let dir = profile.dir.clone();
                            // 標準プロファイルでは、一度も起動していないとまだない
                            let _ = std::fs::create_dir_all(&dir);
                            action = open_path(dir);
                        }
                        let log = profile.log_file();
                        let button = FButton::new("ログ");
                        if ui.add_enabled(log.is_file(), button).clicked() {
                            action = open_path(log);
                        }
                    });
                });
            });
            dialog_buttons(ui, None, FButton::new("閉じる"))
        });
        match action {
            Action::Keep => Action::close_or_keep(closed || close),
            action => action,
        }
    }

    fn set_share_blueprints(&mut self, mut profile: Profile, share: bool) {
        match self.store.set_share_blueprints(&mut profile, share) {
            Ok(()) => self.reload_profiles(),
            Err(e) => self.show_error(e.to_string()),
        }
    }

    /// 名前の入力欄。確定は [`LauncherApp::finish_rename`] で行う。
    fn name_field(&mut self, ui: &mut Ui, profile: &Profile) {
        let editing = self.rename.as_ref().filter(|r| r.profile_id == profile.id);
        let mut name = editing
            .map_or(profile.name(), |r| r.name.as_str())
            .to_owned();
        let edit = text_field(ui, &mut name, "", f32::INFINITY);
        if edit.has_focus() || edit.lost_focus() {
            self.rename = Some(Rename {
                profile_id: profile.id.clone(),
                name,
                field: edit.id,
            });
        }
    }

    /// 名前の欄から離れていたら（Enter・ほかの場所を押した・ダイアログを閉じた）、打ち込んだ名前に変える。
    /// Esc で離れたときと、空の名前のときは元のままにする。画面を描く前に毎回呼ぶ。
    pub(super) fn finish_rename(&mut self) {
        let focused = self.ctx.memory(|m| m.focused());
        let Some(rename) = self.rename.take_if(|r| focused != Some(r.field)) else {
            return;
        };
        if self.ctx.input(|i| i.key_pressed(Key::Escape)) {
            return;
        }
        let profile = self.profiles.iter().find(|p| p.id == rename.profile_id);
        let Some(mut profile) = profile.cloned() else {
            return;
        };
        let name = rename.name.trim();
        if name.is_empty() || name == profile.name() {
            return;
        }
        match self.store.rename(&mut profile, name) {
            Ok(()) => self.reload_profiles(),
            Err(e) => self.show_error(e.to_string()),
        }
    }
}

fn open_path(path: PathBuf) -> Action {
    Action::keep_and(move |app| app.open(&path))
}
