//! Factorio 2.x 風の部品（ウィンドウの地・くぼんだパネル・ボタン・タブ・リスト項目・入力欄・ダイアログ）。
//!
//! 質感は `skin.rs` の面で、絵は `icons.rs` で描く。egui の標準部品の見た目は使わない。

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Frame, Id, InnerResponse, Layout, Margin, Painter, Pos2,
    Rect, Response, RichText, Role, Sense, Shape, Stroke, TextEdit, TextStyle, TextWrapMode, Ui,
    Vec2, ViewportCommand, Widget, WidgetInfo, WidgetText, emath::GuiRounding as _,
    layers::ShapeIdx, pos2, text::LayoutJob, vec2,
};
use factorio_launcher_core::profile::STANDARD_ID;

use crate::icons::{self, Icon};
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
pub fn title(ui: &mut Ui, text: impl Into<String>) {
    let text = RichText::new(text)
        .text_style(TextStyle::Heading)
        .color(color::HEADING);
    ui.add(egui::Label::new(text).truncate());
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
    /// 文字の代わりの絵
    icon: Option<Icon>,
    /// 押すと一覧が開くことを表す、文字の右の ▼
    opens_menu: bool,
    /// 絵だけのボタンの名前。ホバーしたときと読み上げに使う
    name: Option<String>,
    skin: &'static ButtonSkin,
    shape: ButtonShape,
    min_size: Vec2,
    text_style: TextStyle,
    enabled: bool,
}

/// [`FButton::small`] の高さ。
const SMALL_BUTTON_HEIGHT: f32 = 24.0;
/// ボタンの文字と ▼ の間。
const ICON_GAP: f32 = 6.0;

impl FButton {
    pub fn new(text: impl Into<WidgetText>) -> Self {
        Self {
            text: text.into(),
            icon: None,
            opens_menu: false,
            name: None,
            skin: &skin::GRAY_BUTTON,
            shape: ButtonShape::Rect,
            min_size: vec2(80.0, 28.0),
            text_style: TextStyle::Button,
            enabled: true,
        }
    }

    /// 文字の代わりに絵だけを置く、正方形のボタン。`name` はホバーしたときに出す。
    pub fn icon(icon: Icon, name: &str) -> Self {
        Self {
            icon: Some(icon),
            name: Some(name.to_owned()),
            min_size: vec2(28.0, 28.0),
            ..Self::new("")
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

    /// 緑にする（絵だけのプレイ・更新のボタン）。
    pub fn green(self) -> Self {
        Self {
            skin: &skin::GREEN_BUTTON,
            ..self
        }
    }

    /// 押すと一覧が開くことを表す ▼ を付ける。
    pub fn opens_menu(self) -> Self {
        Self {
            opens_menu: true,
            ..self
        }
    }

    /// リストの行の中に置く、小さなボタンにする。
    pub fn small(self) -> Self {
        let width = if self.name.is_some() {
            SMALL_BUTTON_HEIGHT
        } else {
            0.0
        };
        Self {
            min_size: vec2(width, SMALL_BUTTON_HEIGHT),
            text_style: TextStyle::Small,
            ..self
        }
    }

    /// 偽なら押せなくする（[`dialog_buttons`] に渡すときなど、`add_enabled` を使えない場所用）。
    pub fn enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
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
    fn ui(mut self, ui: &mut Ui) -> Response {
        if !std::mem::replace(&mut self.enabled, true) {
            return ui.add_enabled(false, self);
        }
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
        let padding = if self.name.is_some() {
            0.0
        } else if height < 28.0 {
            8.0
        } else {
            ui.spacing().button_padding.x
        };
        let icon_size = (height * 0.57).round();
        let arrow_size = (height * 0.4).round();
        let text_width = galley.size().x;
        let icon_width = self.icon.map_or(0.0, |_| icon_size);
        let arrow_width = if self.opens_menu {
            arrow_size + ICON_GAP
        } else {
            0.0
        };
        let content_width = icon_width + text_width + arrow_width;
        let width = (content_width + 2.0 * padding + tip).max(self.min_size.x);
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        let name = self.name.as_deref();
        response.widget_info(|| {
            WidgetInfo::labeled(Role::Button, ui.is_enabled(), name.unwrap_or(galley.text()))
        });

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
            // 中身は矢印の先を除いた部分の中央に置く。押すと 1 ポイント沈む
            let mut center = match self.shape {
                ButtonShape::Rect => rect.center(),
                ButtonShape::Back => rect.center() + vec2(tip / 2.0, 0.0),
                ButtonShape::Forward => rect.center() - vec2(tip / 2.0, 0.0),
            };
            if pressed {
                center.y += 1.0;
            }
            let left = center.x - content_width / 2.0;
            let paint_icon = |icon: Icon, left: f32, size: f32| {
                let min = pos2(left, center.y - size / 2.0).round_to_pixels(ppp);
                let square = Rect::from_min_size(min, Vec2::splat(size));
                icons::paint(ui.painter(), square, icon, text_color);
            };
            if let Some(icon) = self.icon {
                paint_icon(icon, left, icon_size);
            }
            if self.opens_menu {
                paint_icon(
                    Icon::Dropdown,
                    left + content_width - arrow_size,
                    arrow_size,
                );
            }
            let pos = pos2(left + icon_width, center.y - galley.size().y / 2.0);
            ui.painter()
                .galley(pos.round_to_pixels(ppp), galley, text_color);
        }
        match name {
            Some(name) => response.on_hover_text(name).on_disabled_hover_text(name),
            None => response,
        }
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
/// `moves_window` が真なら、ドラッグでウィンドウを動かせる。描いた場所を返す。
pub fn drag_filler(ui: &mut Ui, size: Vec2, moves_window: bool) -> Rect {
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
    rect
}

// ---------------------------------------------------------------------------
// タイトルバー

/// 題名 + つまみの縦縞 + 右端の部品。`moves_window` が真なら、縦縞でウィンドウを動かせる。
pub fn title_bar(
    ui: &mut Ui,
    moves_window: bool,
    add_title: impl FnOnce(&mut Ui),
    add_right: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        add_title(ui);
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

    /// タブを横に並べ、同じ行の右端に `add_right` の部品を置く。
    /// タブが押されたら `current` を書き換えて `true` を返す。
    pub fn tabs<T: PartialEq + Copy>(
        &mut self,
        ui: &mut Ui,
        current: &mut T,
        tabs: &[(T, &str)],
        add_right: impl FnOnce(&mut Ui),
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
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                add_right(ui);
            });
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
    let button = ui.add(FButton::new(label).opens_menu());
    let mut changed = false;
    menu(&button, |ui| {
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
// メニュー

/// メニューの幅。いちばん長い項目が収まるようにする。
const MENU_WIDTH: f32 = 236.0;

/// ボタンを押すと開くメニュー。[`menu_item`] や [`list_row`] を並べる。
pub fn menu(button: &Response, add: impl FnOnce(&mut Ui)) {
    show_menu(egui::Popup::menu(button), add);
}

/// 右クリックした場所に開くメニュー。[`menu_item`] を並べる。
pub fn context_menu(response: &Response, add: impl FnOnce(&mut Ui)) {
    show_menu(egui::Popup::context_menu(response), add);
}

fn show_menu(popup: egui::Popup<'_>, add: impl FnOnce(&mut Ui)) {
    let frame = Frame::NONE
        .fill(color::FRAME)
        .stroke(Stroke::new(1.0, Color32::BLACK))
        .shadow(popup.ctx().global_style().visuals.popup_shadow)
        .inner_margin(4);
    popup.frame(frame).show(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.set_width(MENU_WIDTH);
        add(ui);
    });
}

/// メニューの項目。選ばれたら `true`。`enabled` が偽なら、薄く出して選べなくする。
pub fn menu_item(ui: &mut Ui, enabled: bool, label: &str) -> bool {
    ui.add_enabled_ui(enabled, |ui| {
        let row = list_row(ui, 30.0, false, label);
        let text = if enabled {
            row.text_color()
        } else {
            color::DIALOG_BUTTON_TEXT_DISABLED
        };
        let label = RichText::new(label).color(text);
        row.text(ui, label, TextStyle::Body, vec2(10.0, 5.0), 0.0);
        row.response.clicked()
    })
    .inner
}

/// メニューの項目のまとまりの間を空ける。
pub fn menu_gap(ui: &mut Ui) {
    ui.add_space(6.0);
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

/// 虫めがねの付いた、絞り込みや検索の入力欄。`name` は読み上げ用。
pub fn search_field(ui: &mut Ui, text: &mut String, name: &str, width: f32) -> Response {
    let margin = Margin {
        left: 28,
        ..Margin::symmetric(6, 4)
    };
    let edit = TextEdit::singleline(text);
    let response = text_edit_with_margin(ui, edit, "", width, margin);
    response.widget_info(|| WidgetInfo::labeled(Role::SearchInput, ui.is_enabled(), name));
    let center = response.rect.left_center() + vec2(15.0, 0.0);
    let glass = Rect::from_center_size(center, Vec2::splat(16.0));
    icons::paint(ui.painter(), glass, Icon::Search, color::HINT_ON_LIGHT);
    response
}

fn text_edit(ui: &mut Ui, edit: TextEdit<'_>, hint: &str, width: f32) -> Response {
    text_edit_with_margin(ui, edit, hint, width, Margin::symmetric(6, 4))
}

/// `width` は余白も含めた幅。
fn text_edit_with_margin(
    ui: &mut Ui,
    edit: TextEdit<'_>,
    hint: &str,
    width: f32,
    margin: Margin,
) -> Response {
    let background = ui.painter().add(Shape::Noop);
    let response = ui.add(
        edit.frame(Frame::NONE.inner_margin(margin))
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
// プロファイルのアイコンと、リストの項目・タイル

/// ID から決まるアイコンの色。
fn icon_color(id: &str) -> Color32 {
    // FNV-1a。起動ごとに変わらない簡単なハッシュで十分
    let hash = id.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    color::ICON_PALETTE[hash as usize % color::ICON_PALETTE.len()]
}

/// 画像を選んでいないプロファイルのアイコン。名前の頭文字を、ID から決まる色の四角に描く。
/// 標準プロファイルはランチャーで作ったものではないので、頭文字ではなく歯車にして見分ける。
pub fn paint_profile_icon(ui: &Ui, rect: Rect, id: &str, name: &str) {
    let rect = rect.round_to_pixels(ui.pixels_per_point());
    let painter = ui.painter();
    painter.add(skin::glow(rect, skin::DIRT, skin::GLOW_WIDTH));
    if id == STANDARD_ID {
        painter.add(skin::tinted_face_shape(rect, color::STANDARD_ICON));
        let gear = rect.shrink(rect.height() * 0.16);
        icons::paint(painter, gear, Icon::Gear, color::HEADING);
        return;
    }
    painter.add(skin::tinted_face_shape(rect, icon_color(id)));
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

/// プロファイルのアイコンに選んだ画像。
pub enum IconImage<'a> {
    /// 読み込んでいる
    Loading,
    /// 四角いっぱいの画像。頭文字のアイコンと並ぶよう、縁に同じ陰影を付ける
    Opaque(&'a egui::TextureHandle),
    /// 透明なところのある画像。形を生かして、そのまま置く
    Transparent(&'a egui::TextureHandle),
}

/// 画像を選んだプロファイルのアイコン。
pub fn paint_icon_image(ui: &Ui, rect: Rect, image: IconImage<'_>) {
    let rect = rect.round_to_pixels(ui.pixels_per_point());
    match image {
        IconImage::Loading => {}
        IconImage::Opaque(texture) => {
            let shadow = skin::glow(rect, skin::DIRT, skin::GLOW_WIDTH);
            ui.painter().add(shadow);
            paint_image_cover(ui, texture, rect);
            ui.painter().add(skin::raised_edges(rect));
        }
        IconImage::Transparent(texture) => paint_image_cover(ui, texture, rect),
    }
}

/// 一覧の空いたところの右クリックを受ける場所。一覧のくぼみいっぱいに、行より先に置く。
pub fn list_background(ui: &mut Ui, height: f32) -> Response {
    let rect = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height));
    ui.interact(rect, ui.scope_id().with("background"), Sense::click())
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
    list_item(ui, vec2(ui.available_width(), height), selected, label)
}

fn list_item(ui: &mut Ui, size: Vec2, selected: bool, label: &str) -> ListRow {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::ListItem, ui.is_enabled(), selected, label));
    let rect = rect.round_to_pixels(ui.pixels_per_point());
    // 行の中のボタンに乗っている間と、右クリックのメニューを開いている間も、行をホバーの見た目にしておく
    let hovered = ui.is_enabled()
        && (response.contains_pointer() || response.has_focus() || response.context_menu_opened());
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

    /// 行の右端にそろえて、上から `top` の位置に 1 行の文字を描く。文字の左端までの、右端からの幅を返す。
    pub fn text_right(
        &self,
        ui: &Ui,
        text: impl Into<RichText>,
        style: TextStyle,
        top: f32,
    ) -> f32 {
        let galley = WidgetText::from(text.into()).into_galley(
            ui,
            Some(TextWrapMode::Extend),
            f32::INFINITY,
            style,
        );
        let width = galley.size().x;
        if width > 0.0 && ui.is_rect_visible(self.rect) {
            let pos = self.rect.right_top() + vec2(-width - 10.0, top);
            ui.painter().galley(pos, galley, self.text_color());
        }
        width + 10.0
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

/// 画像のない場所に描く、くぼんだ暗い面。`loading` なら、読み込み中の印を回す。
pub fn paint_image_placeholder(ui: &Ui, rect: Rect, loading: bool) {
    let rect = rect.round_to_pixels(ui.pixels_per_point());
    ui.painter().rect_filled(rect, 0.0, color::DEEP);
    if loading {
        paint_spinner(ui, rect);
    } else {
        paint_empty(ui, rect, Icon::Image);
    }
}

/// 何もないことを表す、薄い絵。`rect` の中央に描く。
pub fn paint_empty(ui: &Ui, rect: Rect, icon: Icon) {
    let size = (rect.width().min(rect.height()) * 0.5).min(64.0);
    let square = Rect::from_center_size(rect.center(), Vec2::splat(size));
    icons::paint(ui.painter(), square, icon, color::FAINT);
}

/// 読み込み中の、回る印。`rect` の中央に描く。
pub fn paint_spinner(ui: &Ui, rect: Rect) {
    let size = (rect.width().min(rect.height()) * 0.5).min(32.0);
    let square = Rect::from_center_size(rect.center(), Vec2::splat(size));
    egui::Spinner::new()
        .color(color::TEXT_WEAK)
        .paint_at(ui, square);
}

/// ファイルを持ってきている間に出す、落とせる場所の枠。
pub fn paint_drop_target(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, 0.0, Color32::from_black_alpha(160));
    let mut corners = skin::rect_points(rect.shrink(8.0)).to_vec();
    corners.push(corners[0]);
    let stroke = Stroke::new(2.0, color::HOVER);
    painter.extend(Shape::dashed_line(&corners, stroke, 10.0, 6.0));
    let square = Rect::from_center_size(rect.center(), Vec2::splat(64.0));
    icons::paint(painter, square, Icon::Add, color::HOVER);
}

/// タイルの大きさと、その中のアイコンの大きさ。
const TILE_SIZE: Vec2 = vec2(168.0, 176.0);
const TILE_ICON: f32 = 96.0;

/// プロファイルのタイル。大きなアイコンと名前だけを見せる。
#[must_use = "show で配置する"]
pub struct ProfileTile<'a> {
    pub name: &'a str,
    /// Factorio が動いている
    pub playing: bool,
    /// 乗っている間に、プレイボタンを出す
    pub can_play: bool,
}

impl ProfileTile<'_> {
    /// タイルを描く。アイコンは `paint_icon` で描く。戻り値の 2 つ目は、プレイボタンが押されたかどうか。
    pub fn show(self, ui: &mut Ui, paint_icon: impl FnOnce(&Ui, Rect)) -> (Response, bool) {
        let tile = list_item(ui, TILE_SIZE, false, self.name);
        if !ui.is_rect_visible(tile.rect) {
            return (tile.response, false);
        }
        let icon = tile_icon_rect(tile.rect);
        paint_icon(ui, icon);
        if self.playing {
            let band = icon.with_min_y(icon.bottom() - 26.0);
            ui.painter()
                .rect_filled(band, 0.0, Color32::from_black_alpha(200));
            ui.painter().text(
                band.center(),
                Align2::CENTER_CENTER,
                "プレイ中",
                TextStyle::Small.resolve(ui.style()),
                color::SUCCESS,
            );
        }

        // 長い名前は 2 行まで
        let mut name = LayoutJob::simple(
            self.name.to_owned(),
            theme::heading2_style().resolve(ui.style()),
            tile.text_color(),
            tile.rect.width() - 16.0,
        );
        name.wrap.max_rows = 2;
        name.halign = Align::Center;
        let galley = ui.painter().layout_job(name);
        let top = pos2(tile.rect.center().x, icon.bottom() + 8.0);
        ui.painter().galley(top, galley, tile.text_color());

        let mut play = false;
        if tile.highlighted && self.can_play {
            let size = Vec2::splat(36.0);
            let button = Rect::from_min_size(icon.max - size + vec2(8.0, 8.0), size);
            let play_button = FButton::icon(Icon::Play, "プレイ").green().min_size(size);
            // タイルの並びに影響しないよう、別の `Ui` に置く
            let mut corner = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(tile.response.id)
                    .max_rect(button),
            );
            play = corner.add(play_button).clicked();
        }
        (tile.response, play)
    }
}

fn tile_icon_rect(tile: Rect) -> Rect {
    let center = pos2(tile.center().x, tile.top() + 18.0 + TILE_ICON / 2.0);
    Rect::from_center_size(center, Vec2::splat(TILE_ICON))
}

/// 新しく作るタイル。プロファイルのアイコンと同じ大きさの枠に「＋」を描く。`name` はホバーしたときに出す。
pub fn add_tile(ui: &mut Ui, name: &str) -> Response {
    let tile = list_item(ui, TILE_SIZE, false, name);
    if ui.is_rect_visible(tile.rect) {
        let icon = tile_icon_rect(tile.rect).round_to_pixels(ui.pixels_per_point());
        let color = if tile.highlighted {
            color::TEXT_ON_LIGHT
        } else {
            color::TEXT_WEAK
        };
        let mut corners = skin::rect_points(icon.shrink(1.0)).to_vec();
        corners.push(corners[0]);
        let stroke = Stroke::new(2.0, color);
        ui.painter()
            .extend(Shape::dashed_line(&corners, stroke, 8.0, 6.0));
        icons::paint(ui.painter(), icon.shrink(30.0), Icon::Add, color);
    }
    tile.response.on_hover_text(name)
}

/// 選ぶ一覧に並べる、プロファイルの 1 行。アイコンは `paint_icon` で描く。
pub fn profile_row(ui: &mut Ui, name: &str, paint_icon: impl FnOnce(&Ui, Rect)) -> Response {
    const HEIGHT: f32 = 36.0;
    let row = list_row(ui, HEIGHT, false, name);
    if ui.is_rect_visible(row.rect) {
        let icon = Rect::from_min_size(row.rect.min + vec2(8.0, 6.0), Vec2::splat(HEIGHT - 12.0));
        paint_icon(ui, icon);
        row.text(ui, name, TextStyle::Body, vec2(HEIGHT + 6.0, 8.0), 0.0);
    }
    row.response
}

// ---------------------------------------------------------------------------
// 項目の名前と中身を並べる行

/// [`form_row`] の、項目の名前の幅。
const FORM_LABEL_WIDTH: f32 = 128.0;

/// 左に項目の名前、右に中身を置く行。設定や入力欄を表のようにそろえて並べる。
pub fn form_row<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal_top(|ui| {
        let size = vec2(FORM_LABEL_WIDTH, ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_size(size);
            heading(ui, label);
        });
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
    })
    .inner
}

// ---------------------------------------------------------------------------
// 操作の結果の知らせ

/// 少しの間だけ出す知らせ。`place` に重ね、狭ければ右に広げる。
/// 中身は右から左へ並べる（ボタンを先に置き、残りの幅に文字を収める）。
pub fn toast<R>(
    ctx: &egui::Context,
    place: Rect,
    add: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    const MIN_WIDTH: f32 = 340.0;
    let size = vec2(place.width().max(MIN_WIDTH), place.height());
    egui::Area::new(Id::unique("toast"))
        .fixed_pos(place.min)
        // ダイアログを開いたままでも「元に戻す」を押せるよう、その手前に出す
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let rect = rect.round_to_pixels(ui.pixels_per_point());
            ui.painter().extend([
                skin::glow(rect, skin::FRAME_SHADOW, skin::GLOW_WIDTH),
                skin::face(rect, &skin::FRAME),
            ]);
            let mut row = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink2(vec2(10.0, 0.0)))
                    .layout(Layout::right_to_left(Align::Center)),
            );
            add(&mut row)
        })
}

// ---------------------------------------------------------------------------
// ダイアログ

/// 見た目を変えずに、画面の操作だけを止める。
pub fn block_input(ctx: &egui::Context) {
    egui::Modal::new(Id::unique("block_input"))
        .frame(Frame::NONE)
        .backdrop_color(Color32::TRANSPARENT)
        .show(ctx, |_| {});
}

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
                title_bar(ui, false, |ui| self::title(ui, title), |_| {});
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
