//! Factorio 風の部品（面取りのパネル・ボタン・タブ・タイトルバー・リスト項目・ダイアログ）。
//!
//! egui の標準部品の見た目では寄せきれないものは、`Painter` で自前で描く。

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Frame, Galley, Id, InnerResponse, Layout, Margin,
    Painter, Rect, Response, RichText, Role, Sense, Shape, TextStyle, TextWrapMode, Ui, Vec2,
    Widget, WidgetInfo, WidgetText, emath::GuiRounding as _, pos2, vec2,
};
use std::sync::Arc;

use crate::theme::{bold_family, color};

/// 1 物理ピクセルぶんの太さ（論理ポイント単位）。拡大率が 125% などでも線がにじまないようにする。
fn pixel(painter: &Painter) -> f32 {
    let ppp = painter.pixels_per_point();
    ppp.round().max(1.0) / ppp
}

/// 色を白に寄せる。
fn lighten(c: Color32, t: f32) -> Color32 {
    c.lerp_to_gamma(Color32::WHITE, t)
}

/// 色を黒に寄せる。
fn darken(c: Color32, t: f32) -> Color32 {
    c.lerp_to_gamma(Color32::BLACK, t)
}

/// 面取りの線。左上を `light`、右下を `dark` で描く。
fn bevel_shapes(rect: Rect, light: Color32, dark: Color32, px: f32) -> [Shape; 4] {
    let Rect { min, max } = rect;
    [
        Shape::rect_filled(Rect::from_min_max(min, pos2(max.x, min.y + px)), 0.0, light),
        Shape::rect_filled(Rect::from_min_max(min, pos2(min.x + px, max.y)), 0.0, light),
        Shape::rect_filled(Rect::from_min_max(pos2(min.x, max.y - px), max), 0.0, dark),
        Shape::rect_filled(Rect::from_min_max(pos2(max.x - px, min.y), max), 0.0, dark),
    ]
}

fn paint_bevel(painter: &Painter, rect: Rect, light: Color32, dark: Color32) {
    let px = pixel(painter);
    painter.extend(bevel_shapes(rect, light, dark, px));
}

// ---------------------------------------------------------------------------
// パネル

/// パネルの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelKind {
    /// 外側のウィンドウ。出っ張った面取り
    Outer,
    /// 一段くぼんだ暗いパネル（リストの背景など）
    Deep,
    /// 浅くくぼんだパネル
    Shallow,
}

impl PanelKind {
    fn fill(self) -> Color32 {
        match self {
            PanelKind::Outer => color::FRAME,
            PanelKind::Deep => color::DEEP,
            PanelKind::Shallow => color::SHALLOW,
        }
    }

    fn edges(self) -> (Color32, Color32) {
        match self {
            PanelKind::Outer => (color::FRAME_LIGHT, color::FRAME_DARK),
            PanelKind::Deep | PanelKind::Shallow => (color::INSET_SHADOW, color::INSET_LIGHT),
        }
    }

    fn margin(self) -> Margin {
        match self {
            PanelKind::Outer => Margin::same(12),
            PanelKind::Deep => Margin::same(4),
            PanelKind::Shallow => Margin::same(12),
        }
    }
}

/// 面取りのあるパネルの中に部品を並べる。
pub fn panel<R>(ui: &mut Ui, kind: PanelKind, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    // 背景は中身より先に描く必要があるので、先に場所だけ取っておく
    let background = ui.painter().add(Shape::Noop);
    let inner = Frame::NONE.inner_margin(kind.margin()).show(ui, add);
    let rect = inner.response.rect;
    let (light, dark) = kind.edges();
    let px = pixel(ui.painter());
    let mut shapes = vec![Shape::rect_filled(rect, 0.0, kind.fill())];
    shapes.extend(bevel_shapes(rect, light, dark, px));
    ui.painter().set(background, Shape::Vec(shapes));
    inner
}

/// パネルに使う、何も描かない `Frame`（外側の余白だけ指定する）。
pub fn plain_frame(margin: impl Into<Margin>) -> Frame {
    Frame::NONE.fill(color::FRAME).inner_margin(margin)
}

// ---------------------------------------------------------------------------
// 文字

/// クリーム色の太字の見出し。
pub fn heading(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.label(
        RichText::new(text)
            .text_style(TextStyle::Heading)
            .color(color::HEADING),
    )
}

/// 灰色の補足の文字。
pub fn weak(text: impl Into<String>) -> RichText {
    RichText::new(text).color(color::TEXT_WEAK)
}

// ---------------------------------------------------------------------------
// ボタン

/// ボタンの色の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// 灰色の通常のボタン
    Normal,
    /// 緑の決定ボタン（プレイ・作成）
    Confirm,
    /// 赤の戻る・削除ボタン
    Danger,
}

impl ButtonKind {
    fn face(self, hovered: bool, pressed: bool) -> Color32 {
        use color::*;
        match (self, pressed, hovered) {
            (ButtonKind::Normal, true, _) => PRESSED,
            (ButtonKind::Normal, false, true) => HOVER,
            (ButtonKind::Normal, false, false) => BUTTON,
            (ButtonKind::Confirm, true, _) => GREEN_PRESSED,
            (ButtonKind::Confirm, false, true) => GREEN_HOVER,
            (ButtonKind::Confirm, false, false) => GREEN,
            (ButtonKind::Danger, true, _) => RED_PRESSED,
            (ButtonKind::Danger, false, true) => RED_HOVER,
            (ButtonKind::Danger, false, false) => RED,
        }
    }
}

/// Factorio 風のボタン。明るい地に黒い太字。押すと面取りが反転して文字が沈む。
#[must_use = "ui.add(...) で配置する"]
pub struct FButton {
    text: WidgetText,
    kind: ButtonKind,
    min_size: Vec2,
    text_style: TextStyle,
}

impl FButton {
    pub fn new(text: impl Into<WidgetText>) -> Self {
        Self {
            text: text.into(),
            kind: ButtonKind::Normal,
            min_size: Vec2::ZERO,
            text_style: TextStyle::Button,
        }
    }

    /// 緑の決定ボタン。
    pub fn confirm(text: impl Into<WidgetText>) -> Self {
        Self {
            kind: ButtonKind::Confirm,
            ..Self::new(text)
        }
    }

    /// 赤の戻る・削除ボタン。
    pub fn danger(text: impl Into<WidgetText>) -> Self {
        Self {
            kind: ButtonKind::Danger,
            ..Self::new(text)
        }
    }

    pub fn min_size(mut self, min_size: Vec2) -> Self {
        self.min_size = min_size;
        self
    }

    /// 文字を大きくする（プレイボタン用）。
    pub fn large(mut self) -> Self {
        self.text_style = egui::TextStyle::Name("title".into());
        self
    }
}

impl Widget for FButton {
    fn ui(self, ui: &mut Ui) -> Response {
        let padding = ui.spacing().button_padding + vec2(4.0, 1.0);
        let galley = self.text.into_galley(
            ui,
            Some(TextWrapMode::Extend),
            f32::INFINITY,
            self.text_style,
        );
        let desired = (galley.size() + 2.0 * padding)
            .max(self.min_size)
            .max(vec2(0.0, ui.spacing().interact_size.y));
        let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), galley.text()));

        if ui.is_rect_visible(rect) {
            let enabled = ui.is_enabled();
            let pressed = enabled && response.is_pointer_button_down_on();
            // キーボード（Tab キー）でフォーカスしたときもホバーと同じ色にして、場所が分かるようにする
            let hovered = enabled && (response.hovered() || response.has_focus());
            let face = if enabled {
                self.kind.face(hovered, pressed)
            } else {
                color::BUTTON_DISABLED
            };
            paint_button_face(ui.painter(), rect, face, pressed);
            let text_color = if enabled {
                color::TEXT_ON_LIGHT
            } else {
                color::TEXT_DISABLED
            };
            let mut pos = rect.center() - galley.size() / 2.0;
            if pressed {
                pos.y += 1.0;
            }
            ui.painter().galley(
                pos.round_to_pixels(ui.pixels_per_point()),
                galley,
                text_color,
            );
        }
        response
    }
}

/// ボタンの地。暗い外枠 + 面取り。
fn paint_button_face(painter: &Painter, rect: Rect, face: Color32, pressed: bool) {
    let px = pixel(painter);
    painter.rect_filled(rect, 0.0, color::INSET_SHADOW);
    let inner = rect.shrink(px);
    painter.rect_filled(inner, 0.0, face);
    let (light, dark) = (lighten(face, 0.35), darken(face, 0.35));
    if pressed {
        paint_bevel(painter, inner, dark, light);
    } else {
        paint_bevel(painter, inner, light, dark);
    }
}

// ---------------------------------------------------------------------------
// タブ

/// タブを横に並べる。押されたら `current` を書き換えて `true` を返す。
pub fn tab_bar<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, tabs: &[(T, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for &(tab, label) in tabs {
            let selected = *current == tab;
            if tab_button(ui, label, selected).clicked() && !selected {
                *current = tab;
                changed = true;
            }
        }
    });
    changed
}

fn tab_button(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let galley = WidgetText::from(label).into_galley(
        ui,
        Some(TextWrapMode::Extend),
        f32::INFINITY,
        TextStyle::Button,
    );
    let size = vec2((galley.size().x + 32.0).max(96.0), 30.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, label));

    if ui.is_rect_visible(rect) {
        let hovered = (response.hovered() || response.has_focus()) && !selected;
        let (face, text_color) = if selected {
            (lighten(color::BUTTON, 0.25), color::TEXT_ON_LIGHT)
        } else if hovered {
            (color::HOVER, color::TEXT_ON_LIGHT)
        } else {
            (darken(color::FRAME, 0.15), color::TEXT)
        };
        paint_button_face(ui.painter(), rect, face, false);
        let pos = rect.center() - galley.size() / 2.0;
        ui.painter().galley(
            pos.round_to_pixels(ui.pixels_per_point()),
            galley,
            text_color,
        );
    }
    response
}

// ---------------------------------------------------------------------------
// タイトルバー

/// 見出し + ドラッグハンドル風の縞模様 + 右端の部品。
pub fn title_bar(ui: &mut Ui, title: &str, add_right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        heading(ui, title);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            add_right(ui);
            let width = ui.available_width();
            if width > 8.0 {
                let (rect, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
                paint_drag_handle(ui.painter(), rect);
            }
        });
    });
}

/// Factorio のタイトルバーにある、つまむ場所を表す溝の模様。
fn paint_drag_handle(painter: &Painter, rect: Rect) {
    let px = pixel(painter);
    let rect = rect.round_to_pixels(painter.pixels_per_point());
    painter.rect_filled(rect, 0.0, darken(color::FRAME, 0.12));
    paint_bevel(painter, rect, color::INSET_SHADOW, color::FRAME_LIGHT);
    let mut y = rect.top() + 4.0;
    while y + 2.0 * px < rect.bottom() - 3.0 {
        let x = rect.x_range().shrink(4.0);
        painter.rect_filled(
            Rect::from_x_y_ranges(x, y..=y + px),
            0.0,
            color::INSET_SHADOW,
        );
        painter.rect_filled(
            Rect::from_x_y_ranges(x, y + px..=y + 2.0 * px),
            0.0,
            lighten(color::FRAME, 0.12),
        );
        y += 4.0;
    }
}

// ---------------------------------------------------------------------------
// プロファイルのアイコンとリスト項目

/// ID から決まるアイコンの色。
pub fn icon_color(id: &str) -> Color32 {
    // FNV-1a。起動ごとに変わらない簡単なハッシュで十分
    let hash = id.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    color::ICON_PALETTE[hash as usize % color::ICON_PALETTE.len()]
}

/// 名前の頭文字を色付きの四角に描いたアイコン。
pub fn paint_profile_icon(ui: &Ui, rect: Rect, name: &str, fill: Color32) {
    let painter = ui.painter();
    paint_button_face(painter, rect, fill, false);
    let letter: String = name
        .trim()
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    let font = FontId::new(rect.height() * 0.5, bold_family());
    let center = rect.center();
    painter.text(
        center + vec2(1.0, 1.0),
        Align2::CENTER_CENTER,
        &letter,
        font.clone(),
        Color32::from_black_alpha(160),
    );
    painter.text(center, Align2::CENTER_CENTER, &letter, font, color::TEXT);
}

/// プロファイル一覧の 1 行。
#[must_use = "ui.add(...) で配置する"]
pub struct ProfileItem<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub detail: String,
    pub selected: bool,
}

impl Widget for ProfileItem<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let height = 52.0;
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
        response.widget_info(|| {
            WidgetInfo::selected(Role::ListItem, ui.is_enabled(), self.selected, self.name)
        });
        if !ui.is_rect_visible(rect) {
            return response;
        }

        let hovered = response.hovered() || response.has_focus();
        let painter = ui.painter();
        if self.selected {
            painter.rect_filled(rect, 0.0, color::HOVER);
        } else if hovered {
            painter.rect_filled(rect, 0.0, lighten(color::DEEP, 0.12));
        }

        let icon = Rect::from_min_size(rect.min + vec2(8.0, 8.0), Vec2::splat(height - 16.0));
        paint_profile_icon(ui, icon, self.name, icon_color(self.id));

        let (title_color, detail_color) = if self.selected {
            (color::TEXT_ON_LIGHT, darken(color::HOVER, 0.6))
        } else {
            (color::TEXT, color::TEXT_WEAK)
        };
        let text_left = icon.right() + 10.0;
        let text_width = (rect.right() - text_left - 6.0).max(10.0);
        let title = one_line(ui, self.name, TextStyle::Button, text_width);
        let detail = one_line(ui, &self.detail, TextStyle::Small, text_width);
        let painter = ui.painter();
        painter.galley(pos2(text_left, rect.top() + 8.0), title, title_color);
        painter.galley(pos2(text_left, rect.top() + 29.0), detail, detail_color);
        response
    }
}

/// 1 行に収め、はみ出したら「…」で切る。
fn one_line(ui: &Ui, text: &str, style: TextStyle, width: f32) -> Arc<Galley> {
    WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Truncate), width, style)
}

// ---------------------------------------------------------------------------
// ダイアログ

/// 画面の中央に出す、背景を暗くするダイアログ。
///
/// 戻り値の 2 つ目は、Esc や外側のクリックで閉じるよう求められたかどうか。
pub fn dialog<R>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    width: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    let response = egui::Modal::new(Id::unique(("dialog", id)))
        .frame(Frame::NONE)
        .backdrop_color(Color32::from_black_alpha(150))
        .show(ctx, |ui| {
            panel(ui, PanelKind::Outer, |ui| {
                ui.set_width(width);
                title_bar(ui, title, |_| {});
                ui.add_space(8.0);
                add(ui)
            })
            .inner
        });
    let close = response.should_close();
    (response.inner, close)
}

/// ダイアログの下のボタンの行。Factorio と同じく、戻るボタンを左、決定ボタンを右に置く。
/// 戻り値は（左のボタンが押されたか, 右のボタンが押されたか）。
pub fn dialog_buttons(ui: &mut Ui, left: FButton, right: FButton) -> (bool, bool) {
    ui.add_space(10.0);
    egui::Sides::new().show(
        ui,
        |ui| ui.add(left).clicked(),
        |ui| ui.add(right).clicked(),
    )
}

/// ウィンドウ全体の外周に、出っ張ったパネルの面取りを描く。
pub fn paint_outer_bevel(ui: &Ui, rect: Rect) {
    paint_bevel(ui.painter(), rect, color::FRAME_LIGHT, color::FRAME_DARK);
}
