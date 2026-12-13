//! アプリのアイコン（`assets/icon.ico` と `assets/icon.png`）と、それを置いたインストーラーの絵
//! （リポジトリ直下の `installer/` の PNG）を作る。デザインを変えたときだけ手で動かす。
//!
//! ```sh
//! cargo run -p factorio-launcher --example make_icon
//! ```
//!
//! 歯車の輪がそのまま電源マークになっていて、上の歯 1 枚が縦棒を兼ねる。縦棒は「プレイ」のボタンと同じ緑。
//! 本物の Factorio のアイコンも（錆びた）オレンジの歯車なので、口の開いた輪と緑の縦棒で見分けられるようにする。
//! Factorio 本体のアイコンや画像は使わない。
//!
//! 縮めると縁がにじむので、1 枚を縮めずに、大きさごとに描く。
//! 形は「縁からの距離（中が負）」を返す関数で表し、その距離から縁の丸みと影を計算する。
//! 座標は絵の中心が原点で、端が ±1、y は下向き。

use std::{
    f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU},
    fs::File,
    io::BufWriter,
    path::Path,
};

use image::{
    ExtendedColorType, Rgba, RgbaImage,
    codecs::ico::{IcoEncoder, IcoFrame},
};

/// 100%・125%・150%・200% の画面の、題名の横（16）・タスクバー（24）・大きいアイコン（32）と、エクスプローラー用。
const SIZES: [u32; 12] = [16, 20, 24, 30, 32, 36, 40, 48, 64, 96, 128, 256];

type Point = (f32, f32);
type Color = [f32; 3];

const ORANGE: [u32; 2] = [0xffb949, 0xe67c18];
const GREEN: [u32; 2] = [0x8be08f, 0x46a04c];
/// 小さいときの緑。棒が数画素の幅しかないので、明るい地でも薄く見えないよう少し濃くする。
const SMALL_GREEN: [u32; 2] = [0x6fcf74, 0x3f9a46];

/// 歯の数、歯の付け根までの半径、穴の半径。
const TEETH: f32 = 8.0;
const ROOT: f32 = 0.74;
const HOLE: f32 = 0.44;

/// 描く大きさに合わせた寸法。
struct Shape {
    /// 歯の先までの半径
    tip: f32,
    /// 歯の、付け根と先の幅の半分
    tooth: (f32, f32),
    /// 角の丸みの強さ（0 か 1）。小さいときは、丸めずに角を立てる
    soft: f32,
    /// 縦棒の幅の半分と、上端、色
    bar: f32,
    top: f32,
    green: [u32; 2],
    /// 輪の口の幅の半分
    mouth: f32,
}

impl Shape {
    fn new(size: u32) -> Self {
        // 縦棒と口は画素の境目にそろえ、小さくても線がにじまないようにする
        let pixel = 2.0 / size as f32;
        let snap = |length: f32| (length / pixel).round().max(1.0) * pixel;
        let bar = snap(0.15);
        let small = size <= 24;
        let tip = if small { 0.99 } else { 0.96 };
        Self {
            tip,
            tooth: (0.19, if small { 0.17 } else { 0.145 }),
            soft: if small { 0.0 } else { 1.0 },
            bar,
            top: -snap(tip),
            green: if small { SMALL_GREEN } else { GREEN },
            mouth: snap(0.29).max(bar + pixel),
        }
    }

    /// 歯車の輪。上の歯は縦棒が代わりになるので作らず、そこに口を開ける。
    fn ring(&self, p: Point) -> f32 {
        // いちばん近い歯が右を向くように回して考える
        let step = TAU / TEETH;
        let turn = (p.1.atan2(p.0) / step).round() * step;
        let is_top = (turn + FRAC_PI_2).abs() < 0.01;
        let mut ring = length(p) - ROOT;
        if !is_top {
            ring = smooth_min(ring, self.tooth(rotate(p, -turn)), 0.06 * self.soft);
        }
        ring = ring.max(HOLE - length(p));

        // 口は、両隣の歯の付け根まで斜めに開ける。内側で縦棒とくっつかないよう、幅の下限も決める
        let (sin, cos) = (FRAC_PI_4 - 0.27).sin_cos();
        let x = p.0.abs();
        let outside_mouth = if p.1 < 0.0 {
            (x * cos + p.1 * sin).min(x - self.mouth)
        } else {
            1.0
        };
        smooth_max(ring, -outside_mouth, 0.05 * self.soft)
    }

    /// 右を向いた歯 1 枚。輪の中まで伸ばしておく。
    fn tooth(&self, p: Point) -> f32 {
        let round = 0.035 * self.soft;
        let (base, end) = (self.tooth.0 - round, self.tooth.1 - round);
        let inner = ROOT * 0.6;
        let slope = (base - end) / (self.tip - ROOT);
        let wide = base + slope * (ROOT - inner);
        let tip = self.tip - round;
        polygon(p, &[(inner, -wide), (tip, -end), (tip, end), (inner, wide)]) - round
    }

    /// 縦棒。絵の上端から中心まで。
    fn bar(&self, p: Point) -> f32 {
        let half = (self.bar, -self.top / 2.0);
        rounded_rect(p, (0.0, self.top / 2.0), half, 0.06 * self.soft)
    }

    /// 1 点の色。
    fn color_at(&self, p: Point) -> Ink {
        let silhouette = |p: Point| self.ring(p).min(self.bar(p));
        let mut ink = Ink::default();
        // 明るい地でも輪郭が分かるよう、まわりと下に薄い影を敷く
        ink.shadow(silhouette(p), 0.025, 0.5);
        ink.shadow(silhouette((p.0, p.1 - 0.035)), 0.05, 0.4);
        ink.solid(p, &|p| self.ring(p), ORANGE, (-0.9, 0.9), (0.055, 0.6, 0.5));
        let edge = (0.055 * self.soft, 0.5, 0.4);
        ink.solid(p, &|p| self.bar(p), self.green, (-0.95, 0.0), edge);
        ink
    }
}

/// 重ねていく途中の色と濃さ。
#[derive(Default)]
struct Ink {
    color: Color,
    alpha: f32,
}

impl Ink {
    fn over(&mut self, color: Color, alpha: f32) {
        let below = self.alpha * (1.0 - alpha);
        self.alpha = alpha + below;
        if self.alpha > 0.0 {
            let blend = |i: usize| (color[i] * alpha + self.color[i] * below) / self.alpha;
            self.color = [0, 1, 2].map(blend);
        }
    }

    /// 縁から `distance` の場所の、ぼかした影。
    fn shadow(&mut self, distance: f32, blur: f32, strength: f32) {
        let t = ((distance + blur) / (2.0 * blur)).clamp(0.0, 1.0);
        self.over([0.0; 3], strength * (1.0 - t * t * (3.0 - 2.0 * t)));
    }

    /// 上から下へ色の変わる、縁の丸い面。`edge` は縁の丸みの幅と、光の当たる側の明るさ・影になる側の暗さ。
    fn solid(
        &mut self,
        p: Point,
        shape: &dyn Fn(Point) -> f32,
        colors: [u32; 2],
        (top, bottom): (f32, f32),
        (bevel, light, dark): (f32, f32, f32),
    ) {
        /// 光の来る向き（左上の手前）
        const LIGHT: [f32; 3] = [-0.36, -0.76, 0.54];
        const STEP: f32 = 0.002;

        let distance = shape(p);
        if distance > 0.0 {
            return;
        }
        let [from, to] = colors.map(rgb);
        let mut color = mix(from, to, (p.1 - top) / (bottom - top));
        if -distance < bevel {
            // 縁に近いほど、面が外へ傾いている
            let tilt = 1.5 * (1.0 + distance / bevel);
            let dx = shape((p.0 + STEP, p.1)) - shape((p.0 - STEP, p.1));
            let dy = shape((p.0, p.1 + STEP)) - shape((p.0, p.1 - STEP));
            let scale = tilt / length((dx, dy)).max(1e-6);
            let (nx, ny) = (dx * scale, dy * scale);
            let facing = nx * LIGHT[0] + ny * LIGHT[1] + LIGHT[2];
            let shade = facing / (nx * nx + ny * ny + 1.0).sqrt() / LIGHT[2] - 1.0;
            color = if shade > 0.0 {
                mix(color, [1.0; 3], shade * light)
            } else {
                mix(color, [0.0; 3], -shade * dark)
            };
        }
        self.over(color, 1.0);
    }
}

fn rgb(hex: u32) -> Color {
    [hex >> 16, hex >> 8, hex].map(|channel| (channel & 0xff) as f32 / 255.0)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn length(p: Point) -> f32 {
    p.0.hypot(p.1)
}

fn rotate(p: Point, angle: f32) -> Point {
    let (sin, cos) = angle.sin_cos();
    (p.0 * cos - p.1 * sin, p.0 * sin + p.1 * cos)
}

/// 2 つの形を合わせる。`k` の幅で、境目をなめらかにつなぐ。
fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k / 4.0
}

/// 2 つの形の重なるところ。
fn smooth_max(a: f32, b: f32, k: f32) -> f32 {
    -smooth_min(-a, -b, k)
}

fn rounded_rect(p: Point, center: Point, half: Point, radius: f32) -> f32 {
    let x = (p.0 - center.0).abs() - half.0 + radius;
    let y = (p.1 - center.1).abs() - half.1 + radius;
    length((x.max(0.0), y.max(0.0))) + x.max(y).min(0.0) - radius
}

fn polygon(p: Point, points: &[Point]) -> f32 {
    let mut distance = f32::MAX;
    let mut inside = false;
    for (i, &a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        let edge = (b.0 - a.0, b.1 - a.1);
        let from = (p.0 - a.0, p.1 - a.1);
        let t = (from.0 * edge.0 + from.1 * edge.1) / (edge.0 * edge.0 + edge.1 * edge.1);
        let t = t.clamp(0.0, 1.0);
        distance = distance.min(length((from.0 - edge.0 * t, from.1 - edge.1 * t)));
        if (a.1 > p.1) != (b.1 > p.1) && from.0 < edge.0 * from.1 / edge.1 {
            inside = !inside;
        }
    }
    if inside { -distance } else { distance }
}

fn draw(size: u32) -> RgbaImage {
    // 1 画素の中を細かく分けて平均し、輪郭をなめらかにする
    let samples: u32 = if size <= 64 { 8 } else { 4 };
    let shape = Shape::new(size);
    RgbaImage::from_fn(size, size, |x, y| {
        let mut sum = [0.0; 4];
        for i in 0..samples * samples {
            let at = |pixel: u32, sample: u32| {
                let inside = (sample as f32 + 0.5) / samples as f32;
                (pixel as f32 + inside) / size as f32 * 2.0 - 1.0
            };
            let Ink { color, alpha } = shape.color_at((at(x, i % samples), at(y, i / samples)));
            for (sum, channel) in sum.iter_mut().zip(color) {
                *sum += channel * alpha;
            }
            sum[3] += alpha;
        }
        let [r, g, b, alpha] = sum;
        let channel = |sum: f32| (sum / alpha.max(1e-6) * 255.0).round() as u8;
        let alpha = (alpha / (samples * samples) as f32 * 255.0).round() as u8;
        Rgba([channel(r), channel(g), channel(b), alpha])
    })
}

/// 透明な地の真ん中にアイコンを置いた絵。
fn draw_centered(size: u32, width: u32, height: u32) -> RgbaImage {
    let mut image = RgbaImage::new(width, height);
    let (x, y) = ((width - size) / 2, (height - size) / 2);
    image::imageops::replace(&mut image, &draw(size), x.into(), y.into());
    image
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let assets = crate_dir.join("assets");
    let frames = SIZES
        .iter()
        .map(|&size| IcoFrame::as_png(draw(size).as_raw(), size, size, ExtendedColorType::Rgba8))
        .collect::<Result<Vec<_>, _>>()?;
    let ico = BufWriter::new(File::create(assets.join("icon.ico"))?);
    IcoEncoder::new(ico).encode_images(&frames)?;
    draw(256).save(assets.join("icon.png"))?;

    // インストーラーの、最後の画面の左側と、ほかの画面の右上。画面の拡大率に合わせて Inno Setup が縮めるので、
    // 250% のときの大きさで作る
    let installer = crate_dir.join("../../installer");
    draw_centered(320, 534, 1022).save(installer.join("wizard.png"))?;
    draw_centered(120, 160, 160).save(installer.join("wizard-small.png"))?;
    Ok(())
}
