// リリースビルドではコンソールウィンドウを出さない
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod skin;
mod theme;
mod widgets;

use eframe::egui;
use factorio_launcher_core::APP_NAME;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_inner_size([1100.0, 680.0])
            .with_min_inner_size([860.0, 540.0]),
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
