// リリースビルドではコンソールウィンドウを出さない
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod icons;
mod images;
mod jobs;
mod skin;
mod theme;
mod widgets;

use eframe::egui;
use factorio_launcher_core::APP_NAME;

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default();
    // タイトルバーとタスクバーのアイコン。実行ファイルのアイコンは build.rs で埋め込む
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport: viewport
            .with_title(APP_NAME)
            .with_inner_size([1100.0, 680.0])
            .with_min_inner_size([940.0, 600.0]),
        // 拡大率の高いノート PC でも画面からはみ出しにくいよう、中央に出す
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| Ok(Box::new(app::LauncherApp::new(cc)))),
    )
}
