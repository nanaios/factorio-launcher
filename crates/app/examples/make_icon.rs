//! アプリのアイコン（`assets/icon.ico` と `assets/icon.png`）を作る。デザインを変えたときだけ手で動かす。
//!
//! ```sh
//! cargo run -p factorio-launcher --example make_icon
//! ```
//!
//! 重ねた 2 枚の札（プロファイル）と、ランチャーのプレイボタンと同じ右向き矢印を、UI と同じ
//! 色と陰影で描く。Factorio 本体のアイコンや画像は使わない。

use std::{fs::File, io::BufWriter, path::Path};

use image::{
    ExtendedColorType, Rgba, RgbaImage,
    codecs::ico::{IcoEncoder, IcoFrame},
    imageops::{self, FilterType},
};

/// 描くときの大きさ。縮めて滑らかにする。
const CANVAS: u32 = 1024;
const SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

type Color = [u8; 3];

/// 0〜1 の座標での凸多角形。
fn polygon(image: &mut RgbaImage, points: &[(f32, f32)], color: Color) {
    for y in 0..CANVAS {
        for x in 0..CANVAS {
            let (px, py) = (
                (x as f32 + 0.5) / CANVAS as f32,
                (y as f32 + 0.5) / CANVAS as f32,
            );
            let inside = points.iter().enumerate().all(|(i, &(ax, ay))| {
                let (bx, by) = points[(i + 1) % points.len()];
                (bx - ax) * (py - ay) - (by - ay) * (px - ax) >= 0.0
            });
            if inside {
                image.put_pixel(x, y, Rgba([color[0], color[1], color[2], 255]));
            }
        }
    }
}

/// 上の縁が明るく下の縁が黒い、出っ張った面。
fn raised(image: &mut RgbaImage, shape: &[(f32, f32)], edge: f32, colors: [Color; 3]) {
    let [light, face, dark] = colors;
    let shift = |dy: f32| -> Vec<(f32, f32)> { shape.iter().map(|&(x, y)| (x, y + dy)).collect() };
    polygon(image, &shift(edge), dark);
    polygon(image, shape, light);
    // 面は上の縁のぶんだけ下げ、下にはみ出す部分を縮める
    let top = shape.iter().map(|p| p.1).fold(f32::MAX, f32::min);
    let bottom = shape.iter().map(|p| p.1).fold(f32::MIN, f32::max);
    let inner: Vec<(f32, f32)> = shape
        .iter()
        .map(|&(x, y)| (x, y + edge * (bottom - y) / (bottom - top)))
        .collect();
    polygon(image, &inner, face);
}

fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> [(f32, f32); 4] {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

fn draw() -> RgbaImage {
    let mut image = RgbaImage::new(CANVAS, CANVAS);
    // 地: ウィンドウの枠と、くぼんだ暗い面
    raised(
        &mut image,
        &rect(0.02, 0.02, 0.98, 0.95),
        0.03,
        [[0x8e, 0x8a, 0x88], [0x4a, 0x48, 0x49], [0x10, 0x10, 0x10]],
    );
    polygon(
        &mut image,
        &rect(0.10, 0.11, 0.90, 0.88),
        [0x1f, 0x1e, 0x1f],
    );
    // 後ろの札と手前の札
    raised(
        &mut image,
        &rect(0.17, 0.17, 0.60, 0.50),
        0.025,
        [[0xc9, 0xc9, 0xc9], [0x8e, 0x8e, 0x8e], [0x0a, 0x0a, 0x0a]],
    );
    raised(
        &mut image,
        &rect(0.26, 0.27, 0.69, 0.60),
        0.025,
        [[0xf7, 0xcb, 0x80], [0xe7, 0x9c, 0x26], [0x41, 0x1f, 0x00]],
    );
    // プレイボタンの右向き矢印
    raised(
        &mut image,
        &[
            (0.38, 0.42),
            (0.68, 0.42),
            (0.86, 0.60),
            (0.68, 0.78),
            (0.38, 0.78),
        ],
        0.03,
        [[0xa1, 0xfc, 0xa7], [0x5e, 0xb7, 0x63], [0x02, 0x18, 0x03]],
    );
    image
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let canvas = draw();
    let resize = |size| imageops::resize(&canvas, size, size, FilterType::CatmullRom);
    let frames = SIZES
        .iter()
        .map(|&size| IcoFrame::as_png(resize(size).as_raw(), size, size, ExtendedColorType::Rgba8))
        .collect::<Result<Vec<_>, _>>()?;
    let ico = BufWriter::new(File::create(assets.join("icon.ico"))?);
    IcoEncoder::new(ico).encode_images(&frames)?;
    resize(256).save(assets.join("icon.png"))?;
    Ok(())
}
