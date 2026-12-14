//! トレイのアイコンを右クリックしたときに開く、Factorio 風のメニュー。
//!
//! Windows のメニューは色も絵も変えられないので、枠のない小さなウィンドウを開き、画面と同じ部品で描く。
//! 中身は、最後に遊んだ順のプロファイル（アイコン付き。押すと遊ぶ）と、「終了」「開く」のボタン。
//!
//! メニューは egui の immediate viewport で、ランチャーのウィンドウの `App::ui` の中から描く。
//! ランチャーのウィンドウが隠れていると `App::ui` は呼ばれないので、開くときに
//! `RequestPaintWhileHidden` で 1 回呼ばせる。開いた後は、子のウィンドウが見えている間、
//! eframe が隠れている親の `App::ui` も呼び続ける。
//!
//! Windows で何も描いていない白い窓が見えないよう、見せるまでに段階（[`Stage`]）を踏む。
//! - 隠して作る。winit（0.30）は、見えるウィンドウを作ると、大きさと位置を当てる前に
//!   既定の場所で見せてしまう（v0.4.0 では画面の左上に白い窓が出た）
//! - 画面の外で見せて描き、描けてから正しい場所へ動かす。隠れている間に描いたものは、
//!   見せたときに残っておらず、その場で見せると次に描くまで白く見える（v0.4.0 の後に分かった）。
//!   見えているウィンドウは、動かしても描いたものが残る
//!
//! Vulkan で描くと、それでも動かした後に白くなる。Windows では DirectX 12 で描く（`main.rs` の `wgpu_options`）。
//!
//! eframe は、ウィンドウの大きさ・位置・見せる/隠すの変更を、描いた後で当てる。
//! そのため段階は、描くたびに 1 つずつ進める。

use std::{cmp::Reverse, time::Duration};

use eframe::egui::{
    self, Align, Color32, Key, Layout, Pos2, Rect, RichText, Stroke, StrokeKind, TextStyle, Ui,
    UiBuilder, Vec2, ViewportBuilder, ViewportCommand, ViewportId, WindowLevel, pos2, vec2,
};
use factorio_launcher_core::{APP_NAME, Profile, format};

use super::LauncherApp;
use crate::{
    skin::{self, Backdrop},
    theme::color,
    widgets::{self, FButton},
};

/// 並べるプロファイルの数。
const PROFILES: usize = 5;
/// メニューの幅。
const WIDTH: f32 = 320.0;
/// プロファイルの行の高さ。
const ROW_HEIGHT: f32 = 44.0;
/// プロファイルのアイコンの大きさ。
const ICON_SIZE: f32 = 32.0;
/// 外枠と中身の間（左右・上・下）。ダイアログの外枠と同じ。
const MARGIN_X: f32 = 8.0;
const MARGIN_TOP: f32 = 6.0;
const MARGIN_BOTTOM: f32 = 8.0;
/// タイトルバー・一覧・ボタンの間。
const GAP: f32 = 8.0;
/// くぼんだ一覧の、縁の幅。
const LIST_INSET: i8 = 4;
/// フォーカスを得られなかったとき、マウスが離れてから閉じるまでの秒数。
const IDLE_SECONDS: f64 = 3.0;

/// 開いているメニュー。
pub(super) struct TrayMenu {
    /// 右クリックした場所（画面の画素）
    at: Pos2,
    /// 描いて分かった高さ。まだ描いていなければ `None`（見積もりを使う）
    height: Option<f32>,
    /// 一度でもフォーカスを得た
    focused: bool,
    /// 最後にマウスが乗っていた時刻（egui の時計）。まだ描いていなければ `None`
    touched_at: Option<f64>,
    /// どこまで見せたか
    stage: Stage,
}

/// メニューのウィンドウを見せるまでの段階。描くたびに 1 つ進む。モジュールの説明を参照。
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    /// 1 回目: 画面の外に隠したまま作り、中身の高さを測る
    Hidden,
    /// 2 回目: 測った高さにして、画面の外で見せる
    Offscreen,
    /// 3 回目: 画面の外で、見えた状態で描く
    Painted,
    /// 4 回目から: 正しい場所で見せる
    Shown,
}

impl Stage {
    fn next(self) -> Self {
        match self {
            Self::Hidden => Self::Offscreen,
            Self::Offscreen => Self::Painted,
            Self::Painted | Self::Shown => Self::Shown,
        }
    }
}

/// メニューで選ばれたこと。
enum Choice {
    /// この ID のプロファイルで遊ぶ
    Play(String),
    Open,
    Quit,
    /// 何も選ばずに閉じる
    Close,
}

fn menu_id() -> ViewportId {
    ViewportId::from_hash_of("tray_menu")
}

impl LauncherApp {
    /// トレイのアイコンが右クリックされた場所（画面の画素）に、メニューを開く。
    pub(super) fn open_tray_menu(&mut self, x: i32, y: i32) {
        let at = pos2(x as f32, y as f32);
        if let Some(menu) = &mut self.tray_menu {
            // 開いたまま右クリックし直されたら、そのウィンドウを動かす
            menu.at = at;
            menu.focused = false;
            menu.touched_at = None;
            if menu.stage == Stage::Shown {
                self.ctx
                    .send_viewport_cmd_to(menu_id(), ViewportCommand::Focus);
            }
        } else {
            self.tray_menu = Some(TrayMenu {
                at,
                height: None,
                focused: false,
                touched_at: None,
                stage: Stage::Hidden,
            });
        }
        // ウィンドウが隠れていても、次は `App::ui` を呼んでもらう
        self.ctx
            .send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::RequestPaintWhileHidden);
    }

    /// 開いているメニューを描き、選ばれたことを行う。`App::ui` の最後に呼ぶ。
    pub(super) fn show_tray_menu(&mut self, ctx: &egui::Context) {
        let Some(menu) = &self.tray_menu else {
            return;
        };
        let profiles = self.recent_profiles();
        let size = vec2(
            WIDTH,
            menu.height
                .unwrap_or_else(|| estimated_height(profiles.len())),
        );
        let stage = menu.stage;
        let position = if stage == Stage::Shown {
            place(ctx, menu.at, size)
        } else {
            offscreen(ctx, menu.at)
        };
        let builder = ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_active(true)
            .with_visible(stage != Stage::Hidden)
            .with_inner_size(size)
            .with_position(position);
        let choice = ctx
            .show_viewport_immediate(menu_id(), builder, |ui, _| self.tray_menu_ui(ui, &profiles));
        let Some(choice) = choice else {
            if let Some(menu) = &mut self.tray_menu {
                advance(ctx, menu);
            }
            return;
        };
        self.tray_menu = None;
        // 次に描くときにメニューのウィンドウを片付ける
        ctx.request_repaint();
        match choice {
            Choice::Play(id) => self.play_from_tray(&id),
            Choice::Open => self.show_window(),
            Choice::Quit => self.quit(),
            Choice::Close => {}
        }
    }

    /// 最後に遊んだものから並べたプロファイル。遊んだことのないものは後ろに、最初の画面と同じ順で並ぶ。
    fn recent_profiles(&self) -> Vec<Profile> {
        let mut recent: Vec<&Profile> = self.profiles.iter().collect();
        recent.sort_by_key(|p| Reverse(p.meta.last_played_at));
        recent.into_iter().take(PROFILES).cloned().collect()
    }

    /// メニューの中身。選ばれたか、閉じることになったら `Some`。
    fn tray_menu_ui(&mut self, ui: &mut Ui, profiles: &[Profile]) -> Option<Choice> {
        let rect = ui.max_rect();
        ui.painter().add(skin::face(rect, &skin::FRAME));
        // 外枠がデスクトップに溶けないよう、黒い線で縁取る（画面の中のメニューと同じ）
        let edge = Stroke::new(1.0, Color32::BLACK);
        ui.painter()
            .rect_stroke(rect, 0.0, edge, StrokeKind::Inside);

        // 処理の途中で起動すると、書き換えている途中の Mod やセーブを Factorio が読んでしまう
        let can_play = self.can_play() && self.foreground.is_none();
        let mut choice = None;
        let content = Rect::from_min_max(
            rect.min + vec2(MARGIN_X, MARGIN_TOP),
            rect.max - vec2(MARGIN_X, MARGIN_BOTTOM),
        );
        let builder = UiBuilder::new()
            .max_rect(content)
            .layout(Layout::top_down(Align::Min));
        let used = ui.scope_builder(builder, |ui| {
            // 高さを見積もれるよう、間は自分で空ける
            ui.spacing_mut().item_spacing.y = 0.0;
            widgets::title_bar(ui, false, |ui| widgets::title(ui, APP_NAME), |_| {});
            ui.add_space(GAP);
            if !profiles.is_empty() {
                widgets::deep_panel(ui, Backdrop::Frame, LIST_INSET, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.set_width(ui.available_width());
                    for profile in profiles {
                        if self.tray_menu_row(ui, profile, can_play) {
                            choice = Some(Choice::Play(profile.id.clone()));
                        }
                    }
                });
                ui.add_space(GAP);
            }
            let (quit, open) = menu_buttons(ui);
            if quit {
                choice = Some(Choice::Quit);
            } else if open {
                choice = Some(Choice::Open);
            }
        });

        let menu = self.tray_menu.as_mut()?;
        // 中身に合わせて、次から高さを変える
        let height = MARGIN_TOP + used.response.rect.height() + MARGIN_BOTTOM;
        if menu.height.is_none_or(|h| (h - height).abs() > 0.5) {
            menu.height = Some(height);
        }
        choice.or_else(|| should_close(ui, menu).then_some(Choice::Close))
    }

    /// プロファイルの行。押されたら `true`。
    fn tray_menu_row(&mut self, ui: &mut Ui, profile: &Profile, can_play: bool) -> bool {
        let playing = self.is_running(&profile.id);
        ui.add_enabled_ui(can_play, |ui| {
            let row = widgets::list_row(ui, ROW_HEIGHT, false, profile.name());
            if !ui.is_rect_visible(row.rect) {
                return row.response.clicked();
            }
            let inset = (ROW_HEIGHT - ICON_SIZE) / 2.0;
            let icon =
                Rect::from_min_size(row.rect.min + Vec2::splat(inset), Vec2::splat(ICON_SIZE));
            self.images.paint_profile_icon(ui, icon, profile);

            // 右端に、遊んでいることか、最後に遊んだ時期を出す
            let note = if playing {
                Some(RichText::new("プレイ中").color(color::SUCCESS))
            } else {
                let played = profile.meta.last_played_at.map(format::relative_time);
                played.map(|text| RichText::new(text).color(row.weak_color()))
            };
            let right = note.map_or(0.0, |note| row.text_right(ui, note, TextStyle::Small, 13.0));
            let name = if can_play {
                RichText::new(profile.name()).color(row.text_color())
            } else {
                RichText::new(profile.name()).color(color::DIALOG_BUTTON_TEXT_DISABLED)
            };
            let left = vec2(ICON_SIZE + inset * 2.0, 11.0);
            row.text(ui, name, TextStyle::Body, left, right);
            row.response.clicked()
        })
        .inner
    }

    /// トレイのメニューで選ばれたプロファイルで、最初の画面の「プレイ」と同じように遊ぶ。
    fn play_from_tray(&mut self, id: &str) {
        // メニューを開いている間に、消されたか、ほかの処理が始まった
        let profile = self.profiles.iter().find(|p| p.id == id).cloned();
        let Some(profile) = profile.filter(|_| self.foreground.is_none()) else {
            return self.show_window();
        };
        // 確かめることやエラーがあれば、隠れていても見えるようにウィンドウを出す
        let open = self.dialog.take();
        self.play_latest(profile);
        if self.dialog.is_some() {
            self.show_window();
        } else {
            self.dialog = open;
        }
    }
}

/// 描いた後で、見せるまでの段階を 1 つ進める。
fn advance(ctx: &egui::Context, menu: &mut TrayMenu) {
    if menu.stage == Stage::Shown {
        return;
    }
    if menu.stage == Stage::Painted {
        // 見えた後で渡す。winit は、見えないウィンドウにはフォーカスを渡さない
        ctx.send_viewport_cmd_to(menu_id(), ViewportCommand::Focus);
    }
    menu.stage = menu.stage.next();
    // 待たずに次を描く。1 回目の後は子のウィンドウも隠れているので、頼まないと `App::ui` は呼ばれない
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::RequestPaintWhileHidden);
    ctx.request_repaint();
}

/// 下のボタンの行。Factorio のダイアログと同じく、左右に置いて間をつまみの縦縞で埋める。
/// 戻り値は（終了, 開く）が押されたか。
fn menu_buttons(ui: &mut Ui) -> (bool, bool) {
    let mut clicked = (false, false);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            clicked.1 = ui.add(FButton::new("開く")).clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                clicked.0 = ui.add(FButton::danger("終了")).clicked();
                let width = ui.available_width();
                if width > 8.0 {
                    widgets::drag_filler(ui, vec2(width, 28.0), false);
                }
            });
        });
    });
    clicked
}

/// 閉じるか。フォーカスが外れたとき（ほかの場所を押したとき）と、Esc で閉じる。
///
/// Windows がフォーカスを渡してくれなかったときは、外を押しても気付けないので、
/// マウスが離れてしばらくしたら閉じる。
fn should_close(ui: &Ui, menu: &mut TrayMenu) -> bool {
    let (now, focused, escape, close) = ui.input(|i| {
        let viewport = i.viewport();
        let escape = i.key_pressed(Key::Escape);
        (i.time, viewport.focused, escape, viewport.close_requested())
    });
    if focused == Some(true) {
        menu.focused = true;
    }
    if menu.touched_at.is_none() || ui.ui_contains_pointer() {
        menu.touched_at = Some(now);
    }
    let lost_focus = menu.focused && focused == Some(false);
    let idle = !menu.focused && menu.touched_at.is_some_and(|t| now - t > IDLE_SECONDS);
    if !menu.focused {
        // 時間で閉じるために、マウスが動かなくても見直す
        ui.ctx().request_repaint_after(Duration::from_millis(250));
    }
    escape || close || lost_focus || idle
}

/// 描く前の高さの見積もり。描いた後は、描いた高さに合わせる。
fn estimated_height(profiles: usize) -> f32 {
    const TITLE_BAR: f32 = 28.0;
    const BUTTONS: f32 = 28.0;
    let list = if profiles == 0 {
        0.0
    } else {
        profiles as f32 * ROW_HEIGHT + f32::from(LIST_INSET) * 2.0 + GAP
    };
    MARGIN_TOP + TITLE_BAR + GAP + list + BUTTONS + MARGIN_BOTTOM
}

/// 見せる前に置いておく、画面の外の位置（ポイント）。
///
/// 横はメニューを出す場所にそろえ、ずっと上に置く。ウィンドウの拡大率はいちばん近い画面のものになるので、
/// 画面を縦に並べていなければ、出す場所と同じ画面の拡大率で描ける。
fn offscreen(ctx: &egui::Context, at_pixels: Pos2) -> Pos2 {
    let at = at_pixels / ctx.pixels_per_point();
    pos2(at.x, -10_000.0)
}

/// メニューの左上の位置（ポイント）。Windows のメニューと同じく、マウスの位置を左下の角にして上に開く。
/// 上にはみ出すなら下に、右にはみ出すなら左に開く。
fn place(ctx: &egui::Context, at_pixels: Pos2, size: Vec2) -> Pos2 {
    let at = at_pixels / ctx.pixels_per_point();
    // ランチャーのウィンドウがある画面の大きさ。トレイはふつう同じ主画面にある
    let screen = ctx.input(|i| i.viewport().monitor_size);
    let screen = screen.unwrap_or(Vec2::splat(f32::INFINITY));
    let x = if at.x + size.x > screen.x {
        at.x - size.x
    } else {
        at.x
    };
    let y = if at.y - size.y < 0.0 {
        at.y
    } else {
        at.y - size.y
    };
    pos2(x, y)
}
