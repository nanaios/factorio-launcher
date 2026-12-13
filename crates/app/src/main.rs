// リリースビルドではコンソールウィンドウを出さない
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod icons;
mod images;
mod jobs;
mod skin;
mod theme;
mod widgets;

use eframe::{WgpuConfiguration, egui, egui_wgpu::WgpuSetup, wgpu::Backends};
use factorio_launcher_core::APP_NAME;

/// アプリのアイコン（256×256）。
const ICON: &[u8] = include_bytes!("../assets/icon.png");

fn main() -> eframe::Result {
    let icon = if cfg!(windows) {
        // Windows では、ウィンドウができてから [`set_window_icons`] で付ける
        egui::IconData::default()
    } else {
        eframe::icon_data::from_png_bytes(ICON).unwrap_or_default()
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_icon(icon)
            .with_inner_size([1100.0, 680.0])
            .with_min_inner_size([940.0, 600.0]),
        wgpu_options: wgpu_options(),
        // 拡大率の高いノート PC でも画面からはみ出しにくいよう、中央に出す
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| {
            #[cfg(windows)]
            if let Some(window) = cc.winit_window() {
                set_window_icons(window);
            }
            Ok(Box::new(app::LauncherApp::new(cc)))
        }),
    )
}

/// 描画の設定。Windows では候補から OpenGL を外し、DirectX 12 か Vulkan で描く。
///
/// OpenGL が候補にあると、使わなくても wgpu が準備用の隠しウィンドウを作る。このウィンドウはメッセージに答えないので、
/// 終わってよいかを聞いてから閉じるもの（インストーラーでの更新など）が、ランチャーを閉じられなくなる。
/// wgpu 31 では直っている（gfx-rs/wgpu#10505）ので、eframe がそれを使うようになったら、この関数ごと外せる。
///
/// DirectX 12 は Windows 10 以降に必ずあり、対応する GPU がなくてもソフトウェアで描ける。
fn wgpu_options() -> WgpuConfiguration {
    let mut options = WgpuConfiguration::default();
    if cfg!(windows)
        && let WgpuSetup::CreateNew(setup) = &mut options.wgpu_setup
    {
        // 環境変数 `WGPU_BACKEND` で選ばれていれば、それに従う
        setup.instance_descriptor.backends = Backends::from_env().unwrap_or(Backends::PRIMARY);
    }
    options
}

/// タイトルバーとタスクバーのアイコンを付ける。
///
/// eframe に任せると 1 枚の絵を縮めて使うので、細い線がにじむ。実行ファイルに埋め込んだアイコン（build.rs）には
/// 大きさごとに描いた絵が入っているので、画面の拡大率に合うものをそのまま使う。
#[cfg(windows)]
fn set_window_icons(window: &winit::window::Window) {
    use winit::{
        dpi::PhysicalSize,
        platform::windows::{IconExtWindows as _, WindowExtWindows as _},
        window::Icon,
    };

    /// 埋め込んだアイコンの番号（winresource の既定）
    const RESOURCE: u16 = 1;

    let icon = |points: f64| {
        let side = (points * window.scale_factor()).round() as u32;
        let embedded = Icon::from_resource(RESOURCE, Some(PhysicalSize::new(side, side)));
        // リソースコンパイラのない環境でビルドすると、埋め込まれていない
        embedded.ok().or_else(|| {
            let icon = eframe::icon_data::from_png_bytes(ICON).ok()?;
            Icon::from_rgba(icon.rgba, icon.width, icon.height).ok()
        })
    };
    window.set_window_icon(icon(16.0));
    window.set_taskbar_icon(icon(24.0));
}
