//! ボタンや一覧に添える小さな絵（アイコン）。
//!
//! Factorio 本体の画像は使わず、16×16 の升目の上に線と面で描く。色は置く場所に合わせて 1 色で塗る。

use std::f32::consts::TAU;

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2, vec2};

/// 升目の一辺。
const GRID: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// 足す・新しく作る
    Add,
    /// バックアップ（ふたの付いた箱）
    Archive,
    Check,
    /// 複製・コピー
    Copy,
    /// 選択肢が開く
    Dropdown,
    /// ブラウザーで開く
    External,
    Folder,
    /// 設定と、標準プロファイル
    Gear,
    /// 画像がない
    Image,
    /// ほかの場所から取り込む
    Import,
    /// パスワードがある
    Lock,
    Log,
    /// Mod（パズルのピース）
    Mod,
    Refresh,
    Save,
    Search,
    Trash,
    /// 新しいバージョンがある（上向きの矢印）
    Update,
}

/// `rect` の中央に、収まる大きさで描く。
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let side = rect.width().min(rect.height());
    let pen = Pen {
        painter,
        origin: rect.center() - Vec2::splat(side / 2.0),
        scale: side / GRID,
        color,
    };
    pen.draw(icon);
}

/// 升目の座標で描くための小物。
struct Pen<'a> {
    painter: &'a Painter,
    origin: Pos2,
    scale: f32,
    color: Color32,
}

impl Pen<'_> {
    fn at(&self, (x, y): (f32, f32)) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }

    fn points(&self, points: &[(f32, f32)]) -> Vec<Pos2> {
        points.iter().map(|&p| self.at(p)).collect()
    }

    fn stroke(&self, width: f32) -> Stroke {
        Stroke::new(width * self.scale, self.color)
    }

    /// 折れ線。
    fn line(&self, points: &[(f32, f32)], width: f32) {
        self.painter
            .add(Shape::line(self.points(points), self.stroke(width)));
    }

    /// 多角形の輪郭。
    fn outline(&self, points: &[(f32, f32)], width: f32) {
        self.painter
            .add(Shape::closed_line(self.points(points), self.stroke(width)));
    }

    /// 凸多角形の面（時計回り）。
    fn fill(&self, points: &[(f32, f32)]) {
        self.painter.add(Shape::convex_polygon(
            self.points(points),
            self.color,
            Stroke::NONE,
        ));
    }

    fn fill_rect(&self, min: (f32, f32), max: (f32, f32)) {
        self.painter.rect_filled(
            Rect::from_min_max(self.at(min), self.at(max)),
            0.0,
            self.color,
        );
    }

    fn rect(&self, min: (f32, f32), max: (f32, f32), width: f32) {
        self.outline(&[min, (max.0, min.1), max, (min.0, max.1)], width);
    }

    fn dot(&self, center: (f32, f32), radius: f32) {
        self.painter
            .circle_filled(self.at(center), radius * self.scale, self.color);
    }

    fn ring(&self, center: (f32, f32), radius: f32, width: f32) {
        self.painter
            .circle_stroke(self.at(center), radius * self.scale, self.stroke(width));
    }

    /// 弧。角度は右が 0 で、時計回りに度で数える。
    fn arc(&self, center: (f32, f32), radius: f32, from: f32, to: f32, width: f32) {
        self.line(&arc_points(center, radius, from, to), width);
    }

    /// `at` から `angle` の向きを指す矢じり。
    fn arrow_head(&self, at: (f32, f32), angle: f32, length: f32, half_width: f32) {
        let (sin, cos) = angle.to_radians().sin_cos();
        let tip = (at.0 + cos * length, at.1 + sin * length);
        let side = (-sin * half_width, cos * half_width);
        self.fill(&[
            tip,
            (at.0 + side.0, at.1 + side.1),
            (at.0 - side.0, at.1 - side.1),
        ]);
    }

    fn draw(&self, icon: Icon) {
        match icon {
            Icon::Add => {
                self.fill_rect((6.7, 2.5), (9.3, 13.5));
                self.fill_rect((2.5, 6.7), (13.5, 9.3));
            }
            Icon::Archive => {
                self.fill_rect((1.5, 2.5), (14.5, 5.7));
                self.line(&[(2.9, 5.7), (2.9, 13.1), (13.1, 13.1), (13.1, 5.7)], 1.8);
                self.line(&[(6.0, 8.6), (10.0, 8.6)], 1.8);
            }
            Icon::Check => self.line(&[(2.4, 8.4), (6.4, 12.4), (13.6, 4.0)], 2.6),
            Icon::Copy => {
                self.rect((2.4, 5.6), (10.0, 13.6), 1.8);
                self.line(
                    &[
                        (6.0, 3.4),
                        (6.0, 2.4),
                        (13.6, 2.4),
                        (13.6, 10.4),
                        (12.4, 10.4),
                    ],
                    1.8,
                );
            }
            Icon::Dropdown => self.fill(&[(3.4, 5.4), (12.6, 5.4), (8.0, 11.0)]),
            Icon::External => {
                self.line(
                    &[
                        (7.6, 3.4),
                        (2.6, 3.4),
                        (2.6, 13.4),
                        (12.6, 13.4),
                        (12.6, 8.4),
                    ],
                    1.8,
                );
                self.line(&[(7.2, 8.8), (12.0, 4.0)], 1.9);
                self.fill(&[(8.8, 1.8), (14.2, 1.8), (14.2, 7.2)]);
            }
            Icon::Folder => {
                self.fill(&[(1.4, 2.8), (6.0, 2.8), (7.6, 4.4), (1.4, 4.4)]);
                self.fill_rect((1.4, 4.4), (14.6, 5.6));
                self.fill_rect((1.4, 6.6), (14.6, 13.4));
            }
            Icon::Gear => {
                self.ring((8.0, 8.0), 3.9, 2.6);
                for i in 0..8 {
                    let angle = TAU * i as f32 / 8.0;
                    let (sin, cos) = angle.sin_cos();
                    let corner =
                        |r: f32, w: f32| (8.0 + cos * r - sin * w, 8.0 + sin * r + cos * w);
                    self.fill(&[
                        corner(4.2, 1.9),
                        corner(4.2, -1.9),
                        corner(7.7, -1.2),
                        corner(7.7, 1.2),
                    ]);
                }
            }
            Icon::Image => {
                self.rect((1.8, 3.0), (14.2, 13.0), 1.5);
                self.dot((5.2, 6.2), 1.3);
                self.fill(&[(6.2, 12.4), (10.2, 7.2), (13.6, 12.4)]);
                self.fill(&[(2.6, 12.4), (5.4, 9.0), (8.0, 12.4)]);
            }
            Icon::Import => {
                self.line(&[(9.4, 2.6), (13.4, 2.6), (13.4, 13.4), (9.4, 13.4)], 1.8);
                self.fill_rect((1.4, 6.8), (6.0, 9.2));
                self.fill(&[(5.8, 3.8), (10.4, 8.0), (5.8, 12.2)]);
            }
            Icon::Lock => {
                self.fill_rect((3.0, 7.0), (13.0, 14.0));
                let mut shackle = vec![(5.2, 7.4)];
                shackle.extend(arc_points((8.0, 5.2), 2.8, 180.0, 360.0));
                shackle.push((10.8, 7.4));
                self.line(&shackle, 1.8);
            }
            Icon::Log => {
                self.outline(
                    &[
                        (3.2, 1.8),
                        (10.0, 1.8),
                        (12.8, 4.6),
                        (12.8, 14.2),
                        (3.2, 14.2),
                    ],
                    1.6,
                );
                for y in [6.6, 9.0, 11.4] {
                    self.line(&[(5.4, y), (10.6, y)], 1.3);
                }
            }
            Icon::Mod => {
                self.fill_rect((1.8, 5.2), (10.8, 14.2));
                self.dot((6.3, 4.2), 2.2);
                self.dot((11.8, 9.7), 2.2);
            }
            Icon::Refresh => {
                for (from, to) in [(188.0, 318.0), (8.0, 138.0)] {
                    self.arc((8.0, 8.0), 5.0, from, to, 2.0);
                    let &end = arc_points((8.0, 8.0), 5.0, from, to)
                        .last()
                        .expect("弧には必ず点がある");
                    self.arrow_head(end, to + 78.0, 4.0, 3.0);
                }
            }
            Icon::Save => {
                self.outline(
                    &[
                        (2.2, 2.2),
                        (11.4, 2.2),
                        (13.8, 4.6),
                        (13.8, 13.8),
                        (2.2, 13.8),
                    ],
                    1.7,
                );
                self.fill_rect((5.0, 2.4), (10.4, 6.0));
                self.fill_rect((4.8, 8.8), (11.2, 13.4));
            }
            Icon::Search => {
                self.ring((6.6, 6.6), 4.3, 2.0);
                self.line(&[(9.6, 9.6), (14.0, 14.0)], 2.8);
            }
            Icon::Trash => {
                self.line(&[(2.4, 4.4), (13.6, 4.4)], 1.9);
                self.line(&[(6.0, 4.0), (6.0, 2.2), (10.0, 2.2), (10.0, 4.0)], 1.5);
                self.line(&[(3.9, 6.0), (4.5, 13.7), (11.5, 13.7), (12.1, 6.0)], 1.8);
                self.line(&[(6.8, 6.8), (6.8, 12.0)], 1.4);
                self.line(&[(9.2, 6.8), (9.2, 12.0)], 1.4);
            }
            Icon::Update => {
                self.fill(&[(8.0, 1.8), (14.0, 8.0), (2.0, 8.0)]);
                self.fill_rect((5.7, 7.8), (10.3, 14.0));
            }
        }
    }
}

/// 弧の上の点。
fn arc_points(center: (f32, f32), radius: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    const STEPS: u8 = 16;
    (0..=STEPS)
        .map(|i| {
            let angle = (from + (to - from) * f32::from(i) / f32::from(STEPS)).to_radians();
            (
                center.0 + angle.cos() * radius,
                center.1 + angle.sin() * radius,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn arc_starts_and_ends_where_asked() {
        let points = arc_points((8.0, 8.0), 4.0, 0.0, 90.0);
        let near = |(x, y): (f32, f32), (a, b): (f32, f32)| pos2(x, y).distance(pos2(a, b)) < 1e-3;
        assert!(near(points[0], (12.0, 8.0)));
        // 時計回り（画面では下へ向かう）
        assert!(near(points[points.len() - 1], (8.0, 12.0)));
    }
}
