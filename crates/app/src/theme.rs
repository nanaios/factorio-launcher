//! Factorio 2.x 風のテーマ（色・余白・フォント）。
//!
//! Factorio 本体の画像は使わず、色と陰影の描き方で見た目を寄せる。
//! 部品の質感は `skin.rs`、部品そのものは `widgets.rs` にある。

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, TextStyle, Visuals, style::WidgetVisuals, vec2,
};

/// 色の定義。
pub mod color {
    use eframe::egui::Color32;

    /// ウィンドウ・ダイアログの地
    pub const FRAME: Color32 = Color32::from_rgb(0x2d, 0x2c, 0x2d);
    /// くぼんだ深いパネル（リスト・タブの背景）
    pub const DEEP: Color32 = Color32::from_rgb(0x1f, 0x1e, 0x1f);
    /// 浅いパネル（タブの面・ダイアログの本文）
    pub const SHALLOW: Color32 = Color32::from_rgb(0x3e, 0x3d, 0x3e);

    /// 通常の文字
    pub const TEXT: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
    /// 補足の文字
    pub const TEXT_WEAK: Color32 = Color32::from_rgb(0xa8, 0xa7, 0xa8);
    /// 何もない場所の、薄い大きな絵
    pub const FAINT: Color32 = Color32::from_rgb(0x4a, 0x49, 0x4a);
    /// 見出しのクリーム色
    pub const HEADING: Color32 = Color32::from_rgb(0xff, 0xe6, 0xc0);
    /// 明るい部品（ボタン・入力欄・ホバーした項目）の上の文字
    pub const TEXT_ON_LIGHT: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
    /// オレンジの項目の上の補足の文字
    pub const TEXT_ON_ORANGE_WEAK: Color32 = Color32::from_rgb(0x5a, 0x3a, 0x0c);
    /// 入力欄のヒント（灰色とクリーム色のどちらの地でも読める）
    pub const HINT_ON_LIGHT: Color32 = Color32::from_rgb(0x4d, 0x4d, 0x4d);

    /// ダイアログの大きなボタンの文字（真っ黒より少し明るい）
    pub const DIALOG_BUTTON_TEXT: Color32 = Color32::from_rgb(0x1c, 0x1c, 0x1c);
    /// 使えないボタンの文字
    pub const BUTTON_TEXT_DISABLED: Color32 = Color32::from_rgb(0xb3, 0xb3, 0xb3);
    /// 使えないダイアログのボタンの文字
    pub const DIALOG_BUTTON_TEXT_DISABLED: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);

    /// スクロールバーのつまみ
    pub const SCROLL_HANDLE: Color32 = Color32::from_rgb(0x8e, 0x8e, 0x8e);
    /// ホバーのオレンジ
    pub const HOVER: Color32 = Color32::from_rgb(0xe7, 0x9c, 0x26);
    /// 押している間・選択の明るいオレンジ
    pub const PRESSED: Color32 = Color32::from_rgb(0xf1, 0xbf, 0x64);

    /// 警告・エラー・成功の文字
    pub const WARNING: Color32 = Color32::from_rgb(0xfa, 0xa8, 0x38);
    pub const ERROR: Color32 = Color32::from_rgb(0xff, 0x88, 0x88);
    pub const SUCCESS: Color32 = Color32::from_rgb(0x93, 0xe9, 0x98);

    /// 標準プロファイルのアイコンの地
    pub const STANDARD_ICON: Color32 = Color32::from_rgb(0x55, 0x55, 0x58);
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

/// 太字のフォントファミリー。
pub fn bold_family() -> FontFamily {
    FontFamily::Name(BOLD_FAMILY.into())
}

/// 小見出し（Factorio の heading-2）の文字スタイル。タブの文字にも使う。
pub fn heading2_style() -> TextStyle {
    TextStyle::Name("heading2".into())
}

/// ダイアログの下の大きなボタンの文字スタイル。
pub fn dialog_button_style() -> TextStyle {
    TextStyle::Name("dialog_button".into())
}

/// プレイボタンの文字スタイル。
pub fn large_button_style() -> TextStyle {
    TextStyle::Name("large_button".into())
}

/// テーマを適用する。ダーク・ライトどちらの指定でも同じ見た目にする。
///
/// 文字の大きさは Factorio に合わせる（本文 14・見出し 18 と 15・ダイアログのボタン 18）。
/// ただし日本語は Titillium Web より小さく見えるので、本文は 1 段大きくしている。
pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(12.5)),
            (TextStyle::Body, FontId::proportional(15.0)),
            (TextStyle::Button, FontId::proportional(15.0)),
            (TextStyle::Heading, FontId::new(18.0, bold_family())),
            (TextStyle::Monospace, FontId::monospace(13.0)),
            (heading2_style(), FontId::new(15.0, bold_family())),
            (dialog_button_style(), FontId::new(18.0, bold_family())),
            (large_button_style(), FontId::new(22.0, bold_family())),
        ]
        .into();

        let spacing = &mut style.spacing;
        spacing.item_spacing = vec2(8.0, 6.0);
        spacing.button_padding = vec2(12.0, 0.0);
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
    v.weak_text_color = Some(TEXT_WEAK);
    v.hyperlink_color = HOVER;
    // 表の縞（くぼんだパネルの中）
    v.faint_bg_color = Color32::from_rgb(0x29, 0x28, 0x29);
    v.extreme_bg_color = DEEP;
    v.warn_fg_color = WARNING;
    v.error_fg_color = ERROR;
    v.panel_fill = FRAME;
    v.window_fill = FRAME;
    v.window_stroke = Stroke::new(1.0, Color32::BLACK);
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.window_shadow = Shadow {
        offset: [0, 2],
        blur: 8,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    v.popup_shadow = v.window_shadow;
    // 入力欄で選んだ文字の地（Factorio の明るいオレンジ）
    v.selection.bg_fill = Color32::from_rgb(0xf1, 0xbe, 0x64);
    v.selection.stroke = Stroke::new(1.5, HOVER);
    v.text_cursor.stroke = Stroke::new(2.0, TEXT_ON_LIGHT);
    // 無効な部品を半透明にしない。無効時の色は部品ごとに決める（半透明だと暗い地に溶けて読めない）
    v.disabled_alpha = 1.0;

    // 自前で描かない egui の部品（スクロールバー・ツールチップ）の色
    let widget = |fill: Color32, text: Color32| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::NONE,
        corner_radius: CornerRadius::ZERO,
        fg_stroke: Stroke::new(1.5, text),
        expansion: 0.0,
    };
    v.widgets.noninteractive = widget(FRAME, TEXT);
    v.widgets.inactive = widget(SCROLL_HANDLE, TEXT_ON_LIGHT);
    v.widgets.hovered = widget(HOVER, TEXT_ON_LIGHT);
    v.widgets.active = widget(PRESSED, TEXT_ON_LIGHT);
    v.widgets.open = widget(HOVER, TEXT_ON_LIGHT);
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
