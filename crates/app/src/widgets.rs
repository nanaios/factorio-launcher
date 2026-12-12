//! Factorio 2.x 風の部品（ウィンドウの地・くぼんだパネル・ボタン・タブ・リスト項目・入力欄・ダイアログ）。
//!
//! 質感は `skin.rs` の面で描く。egui の標準部品の見た目は使わない。

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Frame, Id, InnerResponse, Layout, Margin, Pos2, Rect,
    Response, RichText, Role, Sense, Shape, Stroke, TextEdit, TextStyle, TextWrapMode, Ui, Vec2,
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

/// 場所を左右に分ける。返した 2 つの `Ui` は、それぞれ上から下に並べる。
pub fn split(ui: &mut Ui, size: Vec2, right_width: f32, gap: f32) -> [Ui; 2] {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let middle = rect.right() - right_width;
    let left = rect.with_max_x(middle - gap);
    let right = rect.with_min_x(middle);
    [("left", left), ("right", right)].map(|(id, rect)| {
        ui.new_child(
            egui::UiBuilder::new()
                .id_salt(id)
                .max_rect(rect)
                .layout(Layout::top_down(Align::Min)),
        )
    })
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
    selected: bool,
}

/// [`FButton::small`] の高さ。
pub const SMALL_BUTTON_HEIGHT: f32 = 24.0;

impl FButton {
    pub fn new(text: impl Into<WidgetText>) -> Self {
        Self {
            text: text.into(),
            skin: &skin::GRAY_BUTTON,
            shape: ButtonShape::Rect,
            min_size: vec2(80.0, 28.0),
            text_style: TextStyle::Button,
            selected: false,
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

    /// リストの行の中に置く、小さなボタンにする。
    pub fn small(self) -> Self {
        Self {
            min_size: vec2(0.0, SMALL_BUTTON_HEIGHT),
            text_style: TextStyle::Small,
            ..self
        }
    }

    /// 切り替えボタンの選ばれているほう。押されたままの見た目にする。
    pub fn selected(self, selected: bool) -> Self {
        Self { selected, ..self }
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
        let height = self.min_size.y;
        // 矢印の先の幅。Factorio では高さ 32 に対して 6
        let tip = if is_dialog { height * 6.0 / 32.0 } else { 0.0 };
        let padding = if height < 28.0 {
            8.0
        } else {
            ui.spacing().button_padding.x
        };
        let width = (galley.size().x + 2.0 * padding + tip).max(self.min_size.x);
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), galley.text()));

        if ui.is_rect_visible(rect) {
            let ppp = ui.pixels_per_point();
            let rect = rect.round_to_pixels(ppp);
            let enabled = ui.is_enabled();
            let pressed = enabled && (self.selected || response.is_pointer_button_down_on());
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
// チェックボックスと進み具合の棒

/// チェックボックスの四角の大きさ。
pub const CHECKBOX_SIZE: f32 = 20.0;

/// チェックボックスの四角だけを描く。
pub fn paint_checkbox(ui: &Ui, rect: Rect, checked: bool, hovered: bool, enabled: bool) {
    let rect = rect.round_to_pixels(ui.pixels_per_point());
    let (face, mark) = if !enabled {
        (&skin::GRAY_BUTTON.disabled, color::BUTTON_TEXT_DISABLED)
    } else if hovered {
        (&skin::GRAY_BUTTON.hovered, color::TEXT_ON_LIGHT)
    } else {
        (&skin::GRAY_BUTTON.normal, color::TEXT_ON_LIGHT)
    };
    let painter = ui.painter();
    painter.add(skin::glow(rect, skin::DIRT, skin::GLOW_WIDTH));
    painter.add(skin::face(rect, face));
    if checked {
        let at = |x: f32, y: f32| rect.min + vec2(rect.width() * x, rect.height() * y);
        painter.line(
            vec![at(0.22, 0.50), at(0.42, 0.72), at(0.78, 0.26)],
            Stroke::new(2.5, mark),
        );
    }
}

/// 説明の付いたチェックボックス。押すと切り替わる。
pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: &str) -> Response {
    let galley = WidgetText::from(label).into_galley(
        ui,
        Some(TextWrapMode::Truncate),
        ui.available_width() - CHECKBOX_SIZE - 8.0,
        TextStyle::Body,
    );
    let size = vec2(
        CHECKBOX_SIZE + 8.0 + galley.size().x,
        galley.size().y.max(CHECKBOX_SIZE + 4.0),
    );
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *checked, label));
    if ui.is_rect_visible(rect) {
        let enabled = ui.is_enabled();
        let hovered = enabled && (response.hovered() || response.has_focus());
        let square = Rect::from_center_size(
            pos2(rect.left() + CHECKBOX_SIZE / 2.0, rect.center().y),
            Vec2::splat(CHECKBOX_SIZE),
        );
        paint_checkbox(ui, square, *checked, hovered, enabled);
        let text_color = if enabled {
            color::TEXT
        } else {
            color::TEXT_WEAK
        };
        let pos = pos2(
            square.right() + 8.0,
            rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(
            pos.round_to_pixels(ui.pixels_per_point()),
            galley,
            text_color,
        );
    }
    response
}

/// 進み具合の棒。`fraction` が分からないときは、光の帯を左右に動かす。
pub fn progress_bar(ui: &mut Ui, fraction: Option<f32>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
    let rect = rect.round_to_pixels(ui.pixels_per_point());
    let painter = ui.painter();
    painter.add(skin::inset(rect, color::DEEP, Backdrop::Shallow));
    let filled = match fraction {
        Some(f) => Rect::from_min_size(
            rect.min,
            vec2(rect.width() * f.clamp(0.0, 1.0), rect.height()),
        ),
        None => {
            ui.ctx().request_repaint();
            let t = ui.input(|i| i.time);
            let width = rect.width() * 0.25;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "表示の位置なので丸めてよい"
            )]
            let phase = ((t * 1.5).sin() * 0.5 + 0.5) as f32;
            let left = rect.left() + (rect.width() - width) * phase;
            Rect::from_min_size(pos2(left, rect.top()), vec2(width, rect.height()))
        }
    };
    if filled.width() >= 1.0 {
        painter.rect_filled(filled, 0.0, color::SUCCESS.gamma_multiply(0.8));
    }
    painter.add(skin::inset_shadow(rect));
}

/// 選択肢を 1 つ選ぶボタン。押すと下に一覧が開く。選び直したら `true` を返す。
pub fn dropdown<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, options: &[(T, &str)]) -> bool {
    let label = options
        .iter()
        .find(|(value, _)| value == current)
        .map_or("", |(_, label)| label);
    let button = ui.add(FButton::new(format!("{label}  ▼")));
    let mut changed = false;
    egui::Popup::menu(&button)
        .frame(Frame::NONE.fill(color::FRAME).inner_margin(4))
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.set_width(button.rect.width().max(160.0));
            for &(value, label) in options {
                let row = list_row(ui, 28.0, value == *current, label);
                row.text(ui, label, TextStyle::Body, vec2(8.0, 4.0), 0.0);
                if row.response.clicked() {
                    *current = value;
                    changed = true;
                }
            }
        });
    changed
}

// ---------------------------------------------------------------------------
// 入力欄

/// Factorio の入力欄。灰色の地で、入力中は明るいクリーム色になる。
pub fn text_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    text_edit(ui, TextEdit::singleline(text), hint, width)
}

/// 中身を伏せ字で出す入力欄。
pub fn password_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    text_edit(ui, TextEdit::singleline(text).password(true), hint, width)
}

fn text_edit(ui: &mut Ui, edit: TextEdit<'_>, hint: &str, width: f32) -> Response {
    let background = ui.painter().add(Shape::Noop);
    let response = ui.add(
        edit.frame(Frame::NONE.inner_margin(Margin::symmetric(6, 4)))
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

/// リストの 1 行。地だけを描き、中身は呼び出した側で重ねる。
pub struct ListRow {
    pub rect: Rect,
    pub response: Response,
    /// オレンジの地になっている（上の文字は黒にする）
    pub highlighted: bool,
}

/// リストの 1 行の場所を取って地を描く。`label` は読み上げ用。
pub fn list_row(ui: &mut Ui, height: f32, selected: bool, label: &str) -> ListRow {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::ListItem, ui.is_enabled(), selected, label));
    let rect = rect.round_to_pixels(ui.pixels_per_point());
    // 行の中のボタンに乗っている間も、行をホバーの見た目にしておく
    let hovered = ui.is_enabled() && (response.contains_pointer() || response.has_focus());
    let face: &Face = match (selected, hovered) {
        (true, true) => &skin::LIST_ITEM_SELECTED_HOVERED,
        (true, false) => &skin::LIST_ITEM_SELECTED,
        (false, true) => &skin::LIST_ITEM_HOVERED,
        (false, false) => &skin::LIST_ITEM,
    };
    if ui.is_rect_visible(rect) {
        ui.painter().add(skin::face(rect, face));
    }
    ListRow {
        rect,
        response,
        highlighted: selected || hovered,
    }
}

impl ListRow {
    /// 主な文字の色。
    pub fn text_color(&self) -> Color32 {
        if self.highlighted {
            color::TEXT_ON_LIGHT
        } else {
            color::TEXT
        }
    }

    /// 補足の文字の色。
    pub fn weak_color(&self) -> Color32 {
        if self.highlighted {
            color::TEXT_ON_ORANGE_WEAK
        } else {
            color::TEXT_WEAK
        }
    }

    /// 行の左上から `offset` の位置に 1 行の文字を描く。右に `right` だけ空ける。文字の右端を返す。
    pub fn text(
        &self,
        ui: &Ui,
        text: impl Into<RichText>,
        style: TextStyle,
        offset: Vec2,
        right: f32,
    ) -> f32 {
        let pos = self.rect.min + offset;
        let width = (self.rect.right() - right - pos.x - 6.0).max(10.0);
        let galley = WidgetText::from(text.into()).into_galley(
            ui,
            Some(TextWrapMode::Truncate),
            width,
            style,
        );
        let end = pos.x + galley.size().x;
        if ui.is_rect_visible(self.rect) {
            ui.painter().galley(pos, galley, self.text_color());
        }
        end
    }

    /// 行の右端から、縦の中央にそろえて部品を並べる。
    pub fn right<R>(&self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(self.response.id)
                .max_rect(self.rect.shrink2(vec2(8.0, 0.0)))
                .layout(Layout::right_to_left(Align::Center)),
        );
        row.spacing_mut().item_spacing.x = 6.0;
        add(&mut row)
    }
}

/// 画像を、縦横比を保って `rect` いっぱいに描く（はみ出す部分は切る）。
pub fn paint_image_cover(ui: &Ui, texture: &egui::TextureHandle, rect: Rect) {
    let rect = rect.round_to_pixels(ui.pixels_per_point());
    let size = texture.resolution_vec2();
    let scale = (rect.width() / size.x).max(rect.height() / size.y);
    let visible = rect.size() / (size * scale);
    let uv = Rect::from_center_size(pos2(0.5, 0.5), visible);
    ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
}

/// サーバーの目印。くぼんだ暗い面に、ランプの付いた機器を 3 段重ねて描く。
pub fn paint_server_icon(ui: &Ui, rect: Rect) {
    let rect = rect.round_to_pixels(ui.pixels_per_point());
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, color::DEEP);
    let height = (rect.height() * 0.62).min(96.0);
    let rack = Rect::from_center_size(rect.center(), vec2(height * 1.25, height));
    let unit = height / 3.0;
    for i in 0..3_u8 {
        let top = rack.top() + unit * f32::from(i);
        let bar = Rect::from_min_size(pos2(rack.left(), top), vec2(rack.width(), unit * 0.78))
            .round_to_pixels(ui.pixels_per_point());
        painter.add(skin::face(bar, &skin::TAB));
        let lamp = pos2(bar.left() + bar.height() * 0.55, bar.center().y);
        painter.circle_filled(lamp, bar.height() * 0.18, color::SUCCESS);
        let slot = Rect::from_min_max(
            pos2(bar.center().x, bar.center().y - bar.height() * 0.08),
            pos2(
                bar.right() - bar.height() * 0.4,
                bar.center().y + bar.height() * 0.08,
            ),
        );
        painter.rect_filled(slot, 0.0, color::DEEP);
    }
}

/// 画像のない場所に描く、くぼんだ暗い面。
pub fn paint_image_placeholder(ui: &Ui, rect: Rect, text: &str) {
    let rect = rect.round_to_pixels(ui.pixels_per_point());
    ui.painter().rect_filled(rect, 0.0, color::DEEP);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        TextStyle::Small.resolve(ui.style()),
        color::TEXT_WEAK,
    );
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
        let row = list_row(ui, height, self.selected, self.name);
        if ui.is_rect_visible(row.rect) {
            let icon =
                Rect::from_min_size(row.rect.min + vec2(10.0, 10.0), Vec2::splat(height - 20.0));
            paint_profile_icon(ui, icon, self.name, icon_color(self.id));
            let left = height;
            row.text(ui, self.name, theme::heading2_style(), vec2(left, 7.0), 0.0);
            let detail = RichText::new(&self.detail).color(row.weak_color());
            row.text(ui, detail, TextStyle::Small, vec2(left, 28.0), 0.0);
        }
        row.response
    }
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
