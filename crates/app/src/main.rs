// リリースビルドではコンソールウィンドウを出さない
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod desktop;
mod icons;
mod images;
mod jobs;
mod skin;
mod theme;
mod widgets;

use eframe::{WgpuConfiguration, egui, egui_wgpu::WgpuSetup, wgpu::Backends};
use factorio_launcher_core::{
    APP_NAME, DataDir,
    instance::{self, FirstInstance},
};

/// アプリのアイコン（256×256）。
const ICON: &[u8] = include_bytes!("../assets/icon.png");
/// 実行ファイルに埋め込んだアイコン（build.rs）の番号。winresource の既定。
#[cfg(windows)]
const ICON_RESOURCE: u16 = 1;

/// 動いているランチャーを終わらせて、自分も終わる。インストーラーが、更新の前に使う。
const QUIT_OPTION: &str = "--quit";
/// [`QUIT_OPTION`] に加えて、Windows に登録したものを消す。アンインストーラーが使う。
const UNINSTALL_OPTION: &str = "--uninstall";

fn main() -> eframe::Result {
    // 通知が押されて Windows に起動されたときは、ほかの引数（`-Embedding`）が付く。知らないものは無視する
    let has_option = |option: &str| std::env::args_os().any(|arg| arg == option);
    let uninstalling = has_option(UNINSTALL_OPTION);
    if uninstalling || has_option(QUIT_OPTION) {
        if let Ok(data_dir) = DataDir::resolve() {
            let _ = instance::quit_running(&data_dir);
        }
        if uninstalling {
            desktop::unregister_notifier();
        }
        return Ok(());
    }
    let Some(first) = claim_instance() else {
        return Ok(());
    };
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
            let mut app = app::LauncherApp::new(cc);
            app.connect_desktop(first);
            Ok(Box::new(app))
        }),
    )
}

/// 同じデータを使うランチャーがもう動いていれば、そちらのウィンドウを出してもらい、`None` を返す。
///
/// 確かめられないときは、`Some(None)` を返してふつうに起動する。
fn claim_instance() -> Option<Option<FirstInstance>> {
    let Ok(data_dir) = DataDir::resolve() else {
        return Some(None);
    };
    // 場所の書き方をそろえられるよう、先にフォルダを作る。作れないことは、起動してから画面で知らせる
    let _ = data_dir.ensure();
    match instance::claim_or_show(&data_dir) {
        Ok(Some(first)) => Some(Some(first)),
        Ok(None) => None,
        Err(_) => Some(None),
    }
}

/// 描画の設定。Windows では DirectX 12 で描く。
///
/// - Vulkan で描くと、ウィンドウを見せた直後に、次に描くまで中身が真っ白になる。トレイのメニューを開くたびに
///   白く光って見えた（Intel Iris Xe で確認。既定では Vulkan が選ばれていた）。DirectX 12 では出ない
/// - OpenGL が候補にあると、使わなくても wgpu が準備用の隠しウィンドウを作る。このウィンドウはメッセージに答えないので、
///   終わってよいかを聞いてから閉じるもの（インストーラーでの更新など）が、ランチャーを閉じられなくなる
///   （wgpu 31 で直っている。gfx-rs/wgpu#10505）
///
/// DirectX 12 は Windows 10 以降に必ずあり、対応する GPU がなくてもソフトウェアで描ける。
fn wgpu_options() -> WgpuConfiguration {
    let mut options = WgpuConfiguration::default();
    if cfg!(windows)
        && let WgpuSetup::CreateNew(setup) = &mut options.wgpu_setup
    {
        // 環境変数 `WGPU_BACKEND` で選ばれていれば、それに従う
        setup.instance_descriptor.backends = Backends::from_env().unwrap_or(Backends::DX12);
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

    let icon = |points: f64| {
        let side = (points * window.scale_factor()).round() as u32;
        let embedded = Icon::from_resource(ICON_RESOURCE, Some(PhysicalSize::new(side, side)));
        // リソースコンパイラのない環境でビルドすると、埋め込まれていない
        embedded.ok().or_else(|| {
            let icon = eframe::icon_data::from_png_bytes(ICON).ok()?;
            Icon::from_rgba(icon.rgba, icon.width, icon.height).ok()
        })
    };
    window.set_window_icon(icon(16.0));
    window.set_taskbar_icon(icon(24.0));
}
