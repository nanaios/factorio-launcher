//! Factorio 2.x 風の部品（ウィンドウの地・くぼんだパネル・ボタン・タブ・リスト項目・入力欄・ダイアログ）。
//!
//! 質感は `skin.rs` の面で描く。egui の標準部品の見た目は使わない。

use std::sync::Arc;

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Frame, Galley, Id, InnerResponse, Layout, Margin, Pos2,
    Rect, Response, RichText, Role, Sense, Shape, TextEdit, TextStyle, TextWrapMode, Ui, Vec2,
    ViewportCommand, Widget, WidgetInfo, WidgetText, emath::GuiRounding as _, layers::ShapeIdx,
    pos2, vec2,
};

use crate::skin::{self, Backdrop, ButtonSkin, Face};
use crate::theme::{self, bold_family, color};

// ---------------------------------------------------------------------------
// ウィンドウとパネル

/// ウィンドウ全体の地。ほかの部品より先に描く。
pub fn paint_window(ui: &Ui, rect: Rect) {
    ui.painter().add(skin::face(rect, &skin::FRAME));
}

/// 何も描かない `Frame`（パネルの余白だけ指定する）。地は [`paint_window`] で描いておく。
pub fn plain_frame(margin: impl Into<Margin>) -> Frame {
    Frame::NONE.inner_margin(margin)
}

/// くぼんだ暗いパネル（リスト・タブの背景）。
///
/// くぼみの縁は中身の外側 4 ポイントに描くので、周りにそれだけの余白を取っておく。
pub fn deep_panel<R>(
    ui: &mut Ui,
    backdrop: Backdrop,
    margin: impl Into<Margin>,
    add: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    inset_panel(ui, color::DEEP, backdrop, margin.into(), add)
}

/// 浅くくぼんだパネル（ダイアログの本文）。
pub fn shallow_panel<R>(
    ui: &mut Ui,
    margin: impl Into<Margin>,
    add: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    inset_panel(ui, color::SHALLOW, Backdrop::Frame, margin.into(), add)
}

fn inset_panel<R>(
    ui: &mut Ui,
    fill: Color32,
    backdrop: Backdrop,
    margin: Margin,
    add: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    // 地は中身より先に描く必要があるので、先に場所だけ取っておく
    let background = ui.painter().add(Shape::Noop);
    let inner = Frame::NONE.inner_margin(margin).show(ui, add);
    let rect = inner.response.rect.round_to_pixels(ui.pixels_per_point());
    ui.painter()
        .set(background, skin::inset(rect, fill, backdrop));
    // 内側の縁の影は中身の上に重ねる（端まで並んだリストの項目もくぼみの中に見える）
    ui.painter().add(skin::inset_shadow(rect));
    inner
}

/// ダイアログの外枠（出っ張った面と影）。
fn frame_panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let background = ui.painter().add(Shape::Noop);
    let margin = Margin {
        left: 8,
        right: 8,
        top: 6,
        bottom: 8,
    };
    let inner = Frame::NONE.inner_margin(margin).show(ui, add);
    let rect = inner.response.rect.round_to_pixels(ui.pixels_per_point());
    ui.painter().set(
        background,
        Shape::Vec(vec![
            skin::glow(rect, skin::FRAME_SHADOW, skin::GLOW_WIDTH),
            skin::face(rect, &skin::FRAME),
        ]),
    );
    inner
}

// ---------------------------------------------------------------------------
// 文字

/// クリーム色の太字の小見出し（Factorio の heading-2）。
pub fn heading(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.label(
        RichText::new(text)
            .text_style(theme::heading2_style())
            .color(color::HEADING),
    )
}

/// クリーム色の太字の大見出し（Factorio の heading-1。ウィンドウの題名など）。
pub fn title(ui: &mut Ui, text: impl Into<String>) -> Response {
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

/// ボタンの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ButtonShape {
    /// 長方形
    Rect,
    /// 左がとがった矢印（ダイアログの戻る・キャンセル）
    Back,
    /// 右がとがった矢印（ダイアログの決定・プレイ）
    Forward,
}

/// Factorio 風のボタン。灰色の地に黒い文字で、ホバーでオレンジに光り、押すと沈む。
#[must_use = "ui.add(...) で配置する"]
pub struct FButton {
    text: WidgetText,
    skin: &'static ButtonSkin,
    shape: ButtonShape,
    min_size: Vec2,
    text_style: TextStyle,
}

impl FButton {
    pub fn new(text: impl Into<WidgetText>) -> Self {
        Self {
            text: text.into(),
            skin: &skin::GRAY_BUTTON,
            shape: ButtonShape::Rect,
            min_size: vec2(80.0, 28.0),
            text_style: TextStyle::Button,
        }
    }

    /// 緑の決定ボタン。
    pub fn confirm(text: impl Into<WidgetText>) -> Self {
        Self {
            skin: &skin::GREEN_BUTTON,
            ..Self::new(text)
        }
    }

    /// 赤の戻る・削除ボタン。
    pub fn danger(text: impl Into<WidgetText>) -> Self {
        Self {
            skin: &skin::RED_BUTTON,
            ..Self::new(text)
        }
    }

    /// ダイアログの左下に置く、左向きの矢印の大きなボタンにする。
    pub fn back(self) -> Self {
        self.dialog_shape(ButtonShape::Back)
    }

    /// ダイアログの右下に置く、右向きの矢印の大きなボタンにする。
    pub fn forward(self) -> Self {
        self.dialog_shape(ButtonShape::Forward)
    }

    fn dialog_shape(self, shape: ButtonShape) -> Self {
        Self {
            shape,
            min_size: self.min_size.max(vec2(112.0, 32.0)),
            text_style: if self.text_style == TextStyle::Button {
                theme::dialog_button_style()
            } else {
                self.text_style
            },
            ..self
        }
    }

    pub fn min_size(mut self, min_size: Vec2) -> Self {
        self.min_size = min_size;
        self
    }

    /// 文字を大きくする（プレイボタン用）。
    pub fn large(mut self) -> Self {
        self.text_style = theme::large_button_style();
        self
    }
}

impl Widget for FButton {
    fn ui(self, ui: &mut Ui) -> Response {
        let is_dialog = self.shape != ButtonShape::Rect;
        let galley = self.text.into_galley(
            ui,
            Some(TextWrapMode::Extend),
            f32::INFINITY,
            self.text_style,
        );
        let height = self.min_size.y.max(ui.spacing().interact_size.y);
        // 矢印の先の幅。Factorio では高さ 32 に対して 6
        let tip = if is_dialog { height * 6.0 / 32.0 } else { 0.0 };
        let padding = ui.spacing().button_padding.x;
        let width = (galley.size().x + 2.0 * padding + tip).max(self.min_size.x);
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), galley.text()));

        if ui.is_rect_visible(rect) {
            let ppp = ui.pixels_per_point();
            let rect = rect.round_to_pixels(ppp);
            let enabled = ui.is_enabled();
            let pressed = enabled && response.is_pointer_button_down_on();
            // キーボード（Tab キー）でフォーカスしたときもホバーと同じ見た目にして、場所が分かるようにする
            let hovered = enabled && (response.hovered() || response.has_focus());
            let face = if !enabled {
                &self.skin.disabled
            } else if pressed {
                &self.skin.pressed
            } else if hovered {
                &self.skin.hovered
            } else {
                &self.skin.normal
            };

            let points = button_points(rect, self.shape, tip);
            let mut shapes = Vec::with_capacity(3);
            if self.shape == ButtonShape::Rect {
                shapes.push(skin::glow(rect, skin::DIRT, skin::GLOW_WIDTH));
                if hovered && !pressed {
                    shapes.push(skin::glow(rect, self.skin.glow, skin::GLOW_WIDTH));
                }
            } else {
                shapes.push(skin::glow_polygon(&points, skin::DIRT, skin::GLOW_WIDTH));
                if hovered && !pressed {
                    shapes.push(skin::glow_polygon(
                        &points,
                        self.skin.glow,
                        skin::GLOW_WIDTH,
                    ));
                }
            }
            shapes.push(skin::face_polygon(&points, face));
            ui.painter().extend(shapes);

            let text_color = match (enabled, is_dialog) {
                (true, true) => color::DIALOG_BUTTON_TEXT,
                (true, false) => color::TEXT_ON_LIGHT,
                (false, true) => color::DIALOG_BUTTON_TEXT_DISABLED,
                (false, false) => color::BUTTON_TEXT_DISABLED,
            };
            // 文字は矢印の先を除いた部分の中央に置く。押すと 1 ポイント沈む
            let body_center = match self.shape {
                ButtonShape::Rect => rect.center(),
                ButtonShape::Back => rect.center() + vec2(tip / 2.0, 0.0),
                ButtonShape::Forward => rect.center() - vec2(tip / 2.0, 0.0),
            };
            let mut pos = body_center - galley.size() / 2.0;
            if pressed {
                pos.y += 1.0;
            }
            ui.painter()
                .galley(pos.round_to_pixels(ppp), galley, text_color);
        }
        response
    }
}

/// ボタンの輪郭（時計回り）。
fn button_points(rect: Rect, shape: ButtonShape, tip: f32) -> Vec<Pos2> {
    let Rect { min, max } = rect;
    let middle = rect.center().y;
    match shape {
        ButtonShape::Rect => skin::rect_points(rect).to_vec(),
        ButtonShape::Back => vec![
            pos2(min.x + tip, min.y),
            pos2(max.x, min.y),
            pos2(max.x, max.y),
            pos2(min.x + tip, max.y),
            pos2(min.x, middle),
        ],
        ButtonShape::Forward => vec![
            pos2(min.x, min.y),
            pos2(max.x - tip, min.y),
            pos2(max.x, middle),
            pos2(max.x - tip, max.y),
            pos2(min.x, max.y),
        ],
    }
}

// ---------------------------------------------------------------------------
// つまみ（縦縞）

/// Factorio のタイトルバーやダイアログのボタンの間にある、つまんで動かせる場所の縦縞。
/// `moves_window` が真なら、ドラッグでウィンドウを動かせる。
pub fn drag_filler(ui: &mut Ui, size: Vec2, moves_window: bool) {
    let sense = if moves_window {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if moves_window && response.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    let ppp = ui.pixels_per_point();
    ui.painter()
        .add(skin::drag_filler(rect.round_to_pixels(ppp), ppp));
}

// ---------------------------------------------------------------------------
// タイトルバー

/// 題名 + つまみの縦縞 + 右端の部品。`moves_window` が真なら、縦縞でウィンドウを動かせる。
pub fn title_bar(ui: &mut Ui, text: &str, moves_window: bool, add_right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        title(ui, text);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            add_right(ui);
            let width = ui.available_width();
            if width > 8.0 {
                drag_filler(ui, vec2(width, 24.0), moves_window);
            }
        });
    });
}

// ---------------------------------------------------------------------------
// タブ

/// タブ付きの面。[`deep_panel`]（余白なし）の中で使い、タブはくぼみの上に並べ、
/// 選んだタブが下の面とつながる。
///
/// 下の面の地はタブより先に描く必要があるので、[`TabbedPane::begin`] で場所を取り、
/// [`TabbedPane::tabs`] でタブを並べ、[`TabbedPane::content`] で中身を描く。
pub struct TabbedPane {
    background: ShapeIdx,
    tabs_bottom: f32,
    /// 呼び出し元の部品の間隔（タブと面の間は詰めるので、中身を描くときに戻す）
    item_spacing: Vec2,
}

/// 選んだタブが下の面に食い込む長さ（面の上の明るい縁を隠してつなげる）。
const TAB_MERGE: f32 = 4.0;
/// 選んでいないタブの上端を、選んだタブより下げる長さ。
const TAB_LOWER: f32 = 4.0;

impl TabbedPane {
    pub fn begin(ui: &mut Ui) -> Self {
        let item_spacing = ui.spacing().item_spacing;
        ui.spacing_mut().item_spacing.y = 0.0;
        Self {
            background: ui.painter().add(Shape::Noop),
            tabs_bottom: ui.cursor().top(),
            item_spacing,
        }
    }

    /// タブを横に並べる。押されたら `current` を書き換えて `true` を返す。
    pub fn tabs<T: PartialEq + Copy>(
        &mut self,
        ui: &mut Ui,
        current: &mut T,
        tabs: &[(T, &str)],
    ) -> bool {
        let mut changed = false;
        let row = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(12.0);
            for &(tab, label) in tabs {
                let selected = *current == tab;
                if tab_button(ui, label, selected).clicked() && !selected {
                    *current = tab;
                    changed = true;
                }
            }
        });
        self.tabs_bottom = row.response.rect.bottom();
        changed
    }

    /// タブの下の面に中身を描く。面はくぼみの残りの高さいっぱいに広げる。
    pub fn content<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
        let inner = Frame::NONE.inner_margin(12).show(ui, |ui| {
            ui.spacing_mut().item_spacing = self.item_spacing;
            ui.set_min_size(ui.available_size());
            add(ui)
        });
        ui.spacing_mut().item_spacing = self.item_spacing;
        let rect = Rect::from_min_max(
            pos2(ui.max_rect().left(), self.tabs_bottom),
            pos2(ui.max_rect().right(), inner.response.rect.bottom()),
        )
        .round_to_pixels(ui.pixels_per_point());
        ui.painter().set(self.background, skin::tab_pane(rect));
        inner.inner
    }
}

fn tab_button(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let galley = WidgetText::from(label).into_galley(
        ui,
        Some(TextWrapMode::Extend),
        f32::INFINITY,
        theme::heading2_style(),
    );
    let size = vec2((galley.size().x + 24.0).max(84.0), 32.0 + TAB_LOWER);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, label));

    if ui.is_rect_visible(rect) {
        let ppp = ui.pixels_per_point();
        let rect = rect.round_to_pixels(ppp);
        let pressed = response.is_pointer_button_down_on() && !selected;
        let hovered = (response.hovered() || response.has_focus()) && !selected;
        let (face, text_color) = if selected {
            (&skin::TAB_SELECTED, color::HEADING)
        } else if pressed {
            (&skin::TAB_PRESSED, color::TEXT_ON_LIGHT)
        } else if hovered {
            (&skin::TAB_HOVERED, color::TEXT_ON_LIGHT)
        } else {
            (&skin::TAB, color::TEXT_ON_LIGHT)
        };
        let face_rect = if selected {
            Rect::from_min_max(rect.min, rect.max + vec2(0.0, TAB_MERGE))
        } else {
            Rect::from_min_max(rect.min + vec2(0.0, TAB_LOWER), rect.max)
        };
        // タブの影と光は上と左右だけに出す（下は面とつながっている）
        let above = Rect::from_min_max(
            pos2(
                rect.left() - skin::GLOW_WIDTH,
                rect.top() - skin::GLOW_WIDTH,
            ),
            pos2(rect.right() + skin::GLOW_WIDTH, rect.bottom()),
        );
        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(above));
        painter.add(skin::glow(face_rect, skin::FRAME_SHADOW, skin::GLOW_WIDTH));
        if hovered && !pressed {
            painter.add(skin::glow(
                face_rect,
                skin::GRAY_BUTTON.glow,
                skin::GLOW_WIDTH,
            ));
        }
        ui.painter().add(skin::face(face_rect, face));
        let text_rect = Rect::from_min_max(face_rect.min, pos2(rect.right(), rect.bottom()));
        let mut pos = text_rect.center() - galley.size() / 2.0;
        if pressed {
            pos.y += 1.0;
        }
        ui.painter()
            .galley(pos.round_to_pixels(ppp), galley, text_color);
    }
    response
}

// ---------------------------------------------------------------------------
// 入力欄

/// Factorio の入力欄。灰色の地で、入力中は明るいクリーム色になる。
pub fn text_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let background = ui.painter().add(Shape::Noop);
    let response = ui.add(
        TextEdit::singleline(text)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(6, 4)))
            .text_color(color::TEXT_ON_LIGHT)
            .hint_text(RichText::new(hint).color(color::HINT_ON_LIGHT))
            .desired_width(width),
    );
    let rect = response.rect.round_to_pixels(ui.pixels_per_point());
    let face = if response.has_focus() {
        &skin::TEXTBOX_ACTIVE
    } else {
        &skin::TEXTBOX
    };
    ui.painter().set(
        background,
        Shape::Vec(vec![
            skin::glow(rect, skin::DIRT, skin::GLOW_WIDTH),
            skin::face(rect, face),
        ]),
    );
    response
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
    let rect = rect.round_to_pixels(ui.pixels_per_point());
    let painter = ui.painter();
    painter.add(skin::glow(rect, skin::DIRT, skin::GLOW_WIDTH));
    painter.add(skin::tinted_face_shape(rect, fill));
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

/// プロファイル一覧の 1 行（Factorio のリストの項目）。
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

        let rect = rect.round_to_pixels(ui.pixels_per_point());
        let hovered = response.hovered() || response.has_focus();
        let face: &Face = match (self.selected, hovered) {
            (true, true) => &skin::LIST_ITEM_SELECTED_HOVERED,
            (true, false) => &skin::LIST_ITEM_SELECTED,
            (false, true) => &skin::LIST_ITEM_HOVERED,
            (false, false) => &skin::LIST_ITEM,
        };
        ui.painter().add(skin::face(rect, face));

        let icon = Rect::from_min_size(rect.min + vec2(10.0, 10.0), Vec2::splat(height - 20.0));
        paint_profile_icon(ui, icon, self.name, icon_color(self.id));

        let (title_color, detail_color) = if self.selected || hovered {
            (color::TEXT_ON_LIGHT, color::TEXT_ON_ORANGE_WEAK)
        } else {
            (color::TEXT, color::TEXT_WEAK)
        };
        let text_left = icon.right() + 10.0;
        let text_width = (rect.right() - text_left - 6.0).max(10.0);
        let title = one_line(ui, self.name, theme::heading2_style(), text_width);
        let detail = one_line(ui, &self.detail, TextStyle::Small, text_width);
        let painter = ui.painter();
        painter.galley(pos2(text_left, rect.top() + 7.0), title, title_color);
        painter.galley(pos2(text_left, rect.top() + 28.0), detail, detail_color);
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
/// 中身は [`dialog_body`] と [`dialog_buttons`] で組む。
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
        .backdrop_color(Color32::from_black_alpha(120))
        .show(ctx, |ui| {
            frame_panel(ui, |ui| {
                ui.set_width(width);
                title_bar(ui, title, false, |_| {});
                ui.add_space(6.0);
                add(ui)
            })
            .inner
        });
    let close = response.should_close();
    (response.inner, close)
}

/// ダイアログの本文。浅くくぼんだパネルの中に並べる。
pub fn dialog_body<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    shallow_panel(ui, 12, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    })
    .inner
}

/// ダイアログの下のボタンの行。Factorio と同じく、戻るボタンを左、決定ボタンを右に置き、
/// 間をつまみの縦縞で埋める。戻り値は（左のボタンが押されたか, 右のボタンが押されたか）。
pub fn dialog_buttons(ui: &mut Ui, left: Option<FButton>, right: FButton) -> (bool, bool) {
    ui.add_space(8.0);
    let mut clicked = (false, false);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            clicked.1 = ui.add(right.forward()).clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if let Some(left) = left {
                    clicked.0 = ui.add(left.back()).clicked();
                }
                let width = ui.available_width();
                if width > 8.0 {
                    drag_filler(ui, vec2(width, 32.0), false);
                }
            });
        });
    });
    clicked
}
