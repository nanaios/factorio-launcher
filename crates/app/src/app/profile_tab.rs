//! プロファイルの「設定」タブ。

use eframe::egui::{Id, Key, Label, Ui};
use factorio_launcher_core::Profile;

use super::LauncherApp;
use crate::{
    icons::Icon,
    widgets::{FButton, checkbox, form_row, text_field, weak},
};

/// 打ち込んでいる途中の、プロファイルの新しい名前。
pub(super) struct Rename {
    profile_id: String,
    name: String,
    /// 入力欄の ID
    field: Id,
}

impl LauncherApp {
    pub(super) fn profile_settings_tab(&mut self, ui: &mut Ui, profile: &Profile) {
        ui.spacing_mut().item_spacing.y = 10.0;
        form_row(ui, "名前", |ui| self.name_field(ui, profile));

        // 標準プロファイルは共有の元になる側で、切り替えるものがない
        if !profile.is_standard() {
            form_row(ui, "ブループリント", |ui| {
                let mut share = profile.meta.share_blueprints;
                if checkbox(ui, &mut share, "ほかのプロファイルと共有").changed() {
                    let mut changed = profile.clone();
                    match self.store.set_share_blueprints(&mut changed, share) {
                        Ok(()) => self.reload_profiles(),
                        Err(e) => self.show_error(e.to_string()),
                    }
                }
            });
        }

        form_row(ui, "フォルダ", |ui| {
            ui.horizontal(|ui| {
                if ui.add(FButton::icon(Icon::Folder, "開く")).clicked() {
                    // 標準プロファイルでは、一度も起動していないとまだない
                    let _ = std::fs::create_dir_all(&profile.dir);
                    self.open(&profile.dir);
                }
                let path = profile.dir.display().to_string();
                ui.add(Label::new(weak(path)).truncate());
            });
        });

        form_row(ui, "Factorio のログ", |ui| {
            let log = profile.log_file();
            let button = FButton::icon(Icon::Log, "開く");
            if ui.add_enabled(log.is_file(), button).clicked() {
                self.open(&log);
            }
        });
    }

    /// 名前の入力欄。確定は [`LauncherApp::finish_rename`] で行う。
    fn name_field(&mut self, ui: &mut Ui, profile: &Profile) {
        let editing = self.rename.as_ref().filter(|r| r.profile_id == profile.id);
        let mut name = editing
            .map_or(profile.name(), |r| r.name.as_str())
            .to_owned();
        let edit = text_field(ui, &mut name, "", 320.0);
        if edit.has_focus() || edit.lost_focus() {
            self.rename = Some(Rename {
                profile_id: profile.id.clone(),
                name,
                field: edit.id,
            });
        }
    }

    /// 名前の欄から離れていたら（Enter・ほかの場所を押した・タブを変えた）、打ち込んだ名前に変える。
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
