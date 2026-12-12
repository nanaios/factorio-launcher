//! プロファイルの「設定」タブ。

use eframe::egui::{Key, Ui};
use factorio_launcher_core::Profile;

use super::LauncherApp;
use crate::widgets::{FButton, checkbox, heading, text_field, weak};

impl LauncherApp {
    pub(super) fn profile_settings_tab(&mut self, ui: &mut Ui, profile: &Profile) {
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

        let mut share = profile.meta.share_blueprints;
        let mut toggled = false;
        // 標準プロファイルは共有の元になる側で、切り替えるものがない
        if !profile.is_standard() {
            ui.add_space(12.0);
            heading(ui, "ブループリント");
            toggled = checkbox(
                ui,
                &mut share,
                "「マイブループリント」をほかのプロファイルと共有する",
            )
            .changed();
            ui.label(weak("次に起動したときから変わります。").small());
        }

        ui.add_space(12.0);
        heading(ui, "フォルダ");
        ui.label(weak(profile.dir.display().to_string()));
        let mut open = None;
        ui.horizontal(|ui| {
            if ui.add(FButton::new("フォルダを開く")).clicked() {
                let _ = std::fs::create_dir_all(&profile.dir);
                open = Some(profile.dir.clone());
            }
            let log = profile.log_file();
            if ui
                .add_enabled(log.is_file(), FButton::new("Factorio のログ"))
                .clicked()
            {
                open = Some(log);
            }
        });
        ui.add_space(4.0);
        let note = if profile.is_standard() {
            "ランチャーを使わずに起動した Factorio と同じフォルダです。ここで Mod やセーブを変えると、いつもの Factorio でも変わります。"
        } else {
            "プロファイルのセーブは Steam Cloud には同期されません。大事なセーブはバックアップしてください。"
        };
        ui.label(weak(note).small());

        if let Some(new_name) = rename_to {
            let mut renamed = profile.clone();
            match self.store.rename(&mut renamed, &new_name) {
                Ok(()) => self.reload_profiles(),
                Err(e) => self.show_error(e.to_string()),
            }
            self.rename = None;
        }
        if toggled {
            let mut changed = profile.clone();
            match self.store.set_share_blueprints(&mut changed, share) {
                Ok(()) => self.reload_profiles(),
                Err(e) => self.show_error(e.to_string()),
            }
        }
        if let Some(path) = open {
            self.open(&path);
        }
    }
}
