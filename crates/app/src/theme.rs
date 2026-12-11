//! Factorio 風のテーマ（色・余白・フォント）。
//!
//! Factorio 本体の画像は使わず、色と面取り（ベベル）の描き方で見た目を寄せる。
//! 部品ごとの描画は `widgets.rs` にある。

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, TextStyle, Visuals, style::WidgetVisuals, vec2,
};

/// 色の定義。
pub mod color {
    use eframe::egui::Color32;

    /// ウィンドウ（外側のパネル）の地の色
    pub const FRAME: Color32 = Color32::from_rgb(0x3d, 0x3c, 0x3d);
    /// 外側のパネルの面取りの明るい側（左上）
    pub const FRAME_LIGHT: Color32 = Color32::from_rgb(0x5e, 0x5d, 0x5e);
    /// 外側のパネルの面取りの暗い側（右下）
    pub const FRAME_DARK: Color32 = Color32::from_rgb(0x1a, 0x19, 0x1a);

    /// 一段くぼんだ深いパネル（リストの背景など）
    pub const DEEP: Color32 = Color32::from_rgb(0x24, 0x23, 0x24);
    /// 浅くくぼんだパネル（詳細の背景など）
    pub const SHALLOW: Color32 = Color32::from_rgb(0x31, 0x30, 0x31);
    /// くぼみの影（左上）
    pub const INSET_SHADOW: Color32 = Color32::from_rgb(0x0f, 0x0e, 0x0f);
    /// くぼみの照り返し（右下）
    pub const INSET_LIGHT: Color32 = Color32::from_rgb(0x52, 0x51, 0x52);

    /// 通常の文字
    pub const TEXT: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
    /// 補足の文字
    pub const TEXT_WEAK: Color32 = Color32::from_rgb(0xa8, 0xa7, 0xa8);
    /// 見出しのクリーム色
    pub const HEADING: Color32 = Color32::from_rgb(0xff, 0xe6, 0xc0);
    /// 明るい部品（ボタン・入力欄）の上の文字
    pub const TEXT_ON_LIGHT: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
    /// 入力欄のヒントなど、明暗どちらの地でも読める弱い文字
    pub const HINT: Color32 = Color32::from_rgb(0x80, 0x7f, 0x80);

    /// 通常のボタン
    pub const BUTTON: Color32 = Color32::from_rgb(0x8e, 0x8d, 0x8e);
    /// 使えないボタン
    pub const BUTTON_DISABLED: Color32 = Color32::from_rgb(0x55, 0x54, 0x55);
    pub const TEXT_DISABLED: Color32 = Color32::from_rgb(0x8a, 0x89, 0x8a);
    /// ホバーのオレンジ
    pub const HOVER: Color32 = Color32::from_rgb(0xf7, 0xb3, 0x42);
    /// 押している間
    pub const PRESSED: Color32 = Color32::from_rgb(0xe3, 0x8d, 0x1d);

    /// 決定（プレイ・作成）の緑
    pub const GREEN: Color32 = Color32::from_rgb(0x5e, 0xb6, 0x5d);
    pub const GREEN_HOVER: Color32 = Color32::from_rgb(0x7f, 0xd1, 0x79);
    pub const GREEN_PRESSED: Color32 = Color32::from_rgb(0x44, 0x96, 0x44);

    /// 戻る・削除の赤
    pub const RED: Color32 = Color32::from_rgb(0xe0, 0x4b, 0x45);
    pub const RED_HOVER: Color32 = Color32::from_rgb(0xf3, 0x70, 0x68);
    pub const RED_PRESSED: Color32 = Color32::from_rgb(0xbe, 0x33, 0x2e);

    /// 入力欄の地
    pub const TEXT_EDIT_BG: Color32 = Color32::from_rgb(0xd9, 0xd8, 0xd9);

    /// 警告・エラーの文字
    pub const WARNING: Color32 = Color32::from_rgb(0xff, 0xc8, 0x3c);
    pub const ERROR: Color32 = Color32::from_rgb(0xff, 0x6e, 0x60);

    /// プロファイルのアイコンに使う色（Factorio の信号の色に寄せる）
    pub const ICON_PALETTE: [Color32; 8] = [
        Color32::from_rgb(0xd3, 0x3f, 0x3a),
        Color32::from_rgb(0x4c, 0xae, 0x4f),
        Color32::from_rgb(0x3b, 0x7d, 0xd8),
        Color32::from_rgb(0xe6, 0xb8, 0x2e),
        Color32::from_rgb(0xd0, 0x5b, 0xb8),
        Color32::from_rgb(0x36, 0xb5, 0xbd),
        Color32::from_rgb(0xe8, 0x7b, 0x25),
        Color32::from_rgb(0x8c, 0x62, 0xd4),
    ];
}

/// 太字のフォントファミリー名。
const BOLD_FAMILY: &str = "bold";

/// プロファイル名など、大きな見出しの文字スタイル名。
const TITLE_STYLE: &str = "title";

/// 太字のフォントファミリー。
pub fn bold_family() -> FontFamily {
    FontFamily::Name(BOLD_FAMILY.into())
}

/// 大きな見出しの文字スタイル。
pub fn title_style() -> TextStyle {
    TextStyle::Name(TITLE_STYLE.into())
}

/// テーマを適用する。ダーク・ライトどちらの指定でも同じ見た目にする。
pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(12.5)),
            (TextStyle::Body, FontId::proportional(15.0)),
            (TextStyle::Button, FontId::new(15.0, bold_family())),
            (TextStyle::Heading, FontId::new(18.0, bold_family())),
            (TextStyle::Monospace, FontId::monospace(13.0)),
            (title_style(), FontId::new(24.0, bold_family())),
        ]
        .into();

        let spacing = &mut style.spacing;
        spacing.item_spacing = vec2(8.0, 6.0);
        spacing.button_padding = vec2(10.0, 4.0);
        spacing.interact_size.y = 28.0;
        spacing.window_margin = Margin::same(12);
        spacing.scroll.bar_width = 10.0;
        spacing.scroll.floating = false;

        style.visuals = visuals();
    });
}

fn visuals() -> Visuals {
    use color::*;

    let mut v = Visuals::dark();
    v.weak_text_color = Some(HINT);
    v.hyperlink_color = HOVER;
    v.faint_bg_color = Color32::from_rgb(0x2b, 0x2a, 0x2b);
    v.extreme_bg_color = DEEP;
    v.text_edit_bg_color = Some(TEXT_EDIT_BG);
    v.warn_fg_color = WARNING;
    v.error_fg_color = ERROR;
    v.panel_fill = FRAME;
    v.window_fill = FRAME;
    v.window_stroke = Stroke::new(1.0, FRAME_DARK);
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.window_shadow = Shadow {
        offset: [4, 6],
        blur: 14,
        spread: 0,
        color: Color32::from_black_alpha(140),
    };
    v.popup_shadow = v.window_shadow;
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(0xf7, 0xb3, 0x42, 110);
    v.selection.stroke = Stroke::new(1.5, HOVER);
    v.text_cursor.stroke = Stroke::new(2.0, TEXT_ON_LIGHT);
    // 無効な部品を半透明にしない。無効時の色は部品ごとに決める（半透明だと暗い地に溶けて読めない）
    v.disabled_alpha = 1.0;

    let widget = |fill: Color32, stroke: Color32, text: Color32| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(1.0, stroke),
        corner_radius: CornerRadius::ZERO,
        fg_stroke: Stroke::new(1.5, text),
        expansion: 0.0,
    };
    // 文字を載せない部品（区切り線・ラベル）
    v.widgets.noninteractive = widget(FRAME, FRAME_DARK, TEXT);
    // 明るい地に黒文字（ボタン・チェックボックス・入力欄の文字）
    v.widgets.inactive = widget(BUTTON, FRAME_DARK, TEXT_ON_LIGHT);
    v.widgets.hovered = widget(HOVER, PRESSED, TEXT_ON_LIGHT);
    v.widgets.active = widget(PRESSED, PRESSED, TEXT_ON_LIGHT);
    v.widgets.open = widget(HOVER, PRESSED, TEXT_ON_LIGHT);
    v
}

/// 同梱の Titillium Web（SIL Open Font License。`assets/fonts/OFL.txt`）。Factorio の UI と同じ書体。
const TITILLIUM_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/TitilliumWeb-SemiBold.ttf");
const TITILLIUM_BOLD: &[u8] = include_bytes!("../assets/fonts/TitilliumWeb-Bold.ttf");

/// フォントを登録する。
///
/// 英数字は同梱の Titillium Web（本文は SemiBold、太字は Bold。Factorio と同じ使い分け）。
/// Titillium Web には日本語がないので、OS の游ゴシック（なければメイリオ）を後ろに続ける。
/// 日本語のフォントが見つからない環境では、eframe のシステムフォントへのフォールバックに任せる。
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let defaults = fonts.families[&FontFamily::Proportional].clone();

    for (name, bytes) in [
        ("titillium-semibold", TITILLIUM_SEMIBOLD),
        ("titillium-bold", TITILLIUM_BOLD),
    ] {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    let japanese = load_first(
        &mut fonts,
        &[("yu-gothic", "YuGothM.ttc", 0), ("meiryo", "meiryo.ttc", 0)],
    );
    let japanese_bold = load_first(
        &mut fonts,
        &[
            ("yu-gothic-bold", "YuGothB.ttc", 0),
            ("meiryo-bold", "meiryob.ttc", 0),
        ],
    )
    .or(japanese.clone());

    let family = |latin: &str, japanese: Option<String>| -> Vec<String> {
        std::iter::once(latin.to_owned())
            .chain(japanese)
            .chain(defaults.iter().cloned())
            .collect()
    };
    fonts.families.insert(
        FontFamily::Proportional,
        family("titillium-semibold", japanese),
    );
    fonts
        .families
        .insert(bold_family(), family("titillium-bold", japanese_bold));
    ctx.set_fonts(fonts);
}

/// 候補を順に探し、最初に読めたフォントを登録してその名前を返す。
fn load_first(fonts: &mut FontDefinitions, candidates: &[(&str, &str, u32)]) -> Option<String> {
    candidates.iter().find_map(|&(name, file, index)| {
        let bytes = read_system_font(file)?;
        fonts.font_data.insert(
            name.to_owned(),
            Arc::new(FontData::from_blob(Arc::new(bytes), index)),
        );
        Some(name.to_owned())
    })
}

#[cfg(windows)]
fn read_system_font(file: &str) -> Option<Vec<u8>> {
    let windir = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
    std::fs::read(std::path::Path::new(&windir).join("Fonts").join(file)).ok()
}

#[cfg(not(windows))]
fn read_system_font(_file: &str) -> Option<Vec<u8>> {
    None
}
