//! プロファイルのアイコンにする画像。
//!
//! 選ばれたファイルは、正方形に切り抜いて縮めた PNG にしてからプロファイルに入れる（[`crate::ProfileStore::set_icon`]）。
//! 元のファイルはその後使わないので、消したり動かしたりしてもアイコンは変わらない。

use std::{
    fs::File,
    io::{BufReader, Cursor},
    path::Path,
};

use image::{
    DynamicImage, ImageDecoder as _, ImageFormat, ImageReader, ImageResult, Rgba, RgbaImage,
    imageops::{self, FilterType},
    metadata::Orientation,
};

use crate::{Error, Result, error::IoResultExt};

/// 読める画像の拡張子。`jfif` は、Windows のブラウザーで保存した JPEG に付くことがある。
pub const EXTENSIONS: [&str; 8] = ["png", "jpg", "jpeg", "jfif", "webp", "gif", "bmp", "ico"];

/// 保存する画像の一辺の画素数。これより小さい画像は、引き伸ばさずにそのまま入れる。
const MAX_SIZE: u32 = 256;

/// 画像のファイルを、アイコンにする PNG に変える。正方形でなければ中央を使う。
pub fn from_file(path: &Path) -> Result<Vec<u8>> {
    // 拡張子が違っていても読めるよう、中身から形式を決める
    let reader = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .at(path)?;
    convert(reader).map_err(|_| Error::InvalidImage(path.to_owned()))
}

fn convert(reader: ImageReader<BufReader<File>>) -> ImageResult<Vec<u8>> {
    let mut decoder = reader.into_decoder()?;
    // スマートフォンの写真などは、横向きのまま保存して、正しい向きを別に書いてある
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);

    let mut icon = square(&image.into_rgba8());
    if icon.width() > MAX_SIZE {
        icon = resize(icon, MAX_SIZE);
    }
    let mut png = Cursor::new(Vec::new());
    icon.write_to(&mut png, ImageFormat::Png)?;
    Ok(png.into_inner())
}

/// アイコンに使うところを正方形に切り抜く。
fn square(image: &RgbaImage) -> RgbaImage {
    let (width, height) = image.dimensions();
    let side = width.min(height);
    if has_mipmaps(image) {
        return crop(image, 0, 0, side);
    }
    crop(image, (width - side) / 2, (height - side) / 2, side)
}

fn crop(image: &RgbaImage, x: u32, y: u32, side: u32) -> RgbaImage {
    imageops::crop_imm(image, x, y, side, side).to_image()
}

/// 右に、半分ずつの大きさに縮めた同じ絵が並んでいるか。
///
/// Factorio や Mod のアイコンはこの形をしている（64×64 の絵なら、右に 32・16・8 の絵が付いて 120×64）。
/// 使うのは左端のいちばん大きい絵だけ。
fn has_mipmaps(image: &RgbaImage) -> bool {
    /// これより大きい画像は調べない（Factorio のものは大きくても 256）
    const MAX_HEIGHT: u32 = 512;

    let (width, height) = image.dimensions();
    let half = height / 2;
    let width_of = |levels: u32| -> u32 { (0..levels).map(|n| height >> n).sum() };
    if height > MAX_HEIGHT || half == 0 || !(2..=6).any(|levels| width_of(levels) == width) {
        return false;
    }
    // 大きさが合うだけの写真などもあるので、次の絵が本当に縮めたものかを確かめる
    let mut expected = resize(crop(image, 0, 0, height), half);
    let mut next = crop(image, height, 0, half);
    premultiply(&mut expected);
    premultiply(&mut next);
    // 余白の多い絵では、別の絵でもずれが小さくなるので、絵の濃淡の大きさと比べる。半分までなら同じ絵とみなす
    // （Factorio 2.1 のアイコンは、手で描き直した縮小版も含めてほとんどがこれに収まる）
    let contrast = difference(&expected, &flat(&expected));
    difference(&expected, &next) * 2 < contrast
}

/// 平均の色で塗りつぶした、同じ大きさの画像。
fn flat(image: &RgbaImage) -> RgbaImage {
    let count = u64::from(image.width()) * u64::from(image.height());
    let mut sum = [0u64; 4];
    for pixel in image.pixels() {
        for (sum, &channel) in sum.iter_mut().zip(&pixel.0) {
            *sum += u64::from(channel);
        }
    }
    let average = sum.map(|sum| u8::try_from(sum / count.max(1)).unwrap_or(u8::MAX));
    RgbaImage::from_pixel(image.width(), image.height(), Rgba(average))
}

/// 同じ大きさの 2 つの画像の、色の差の合計。
fn difference(a: &RgbaImage, b: &RgbaImage) -> u64 {
    let pairs = a.as_raw().iter().zip(b.as_raw());
    pairs.map(|(&a, &b)| u64::from(a.abs_diff(b))).sum()
}

/// 正方形の画像の大きさを変える。透明なところの色が縁ににじまないよう、透明度を掛けた色で計算する。
pub fn resize(mut image: RgbaImage, size: u32) -> RgbaImage {
    premultiply(&mut image);
    let mut resized = imageops::resize(&image, size, size, FilterType::CatmullRom);
    for Rgba([r, g, b, a]) in resized.pixels_mut() {
        let alpha = u32::from(*a);
        for channel in [r, g, b] {
            let color = (u32::from(*channel) * 255 + alpha / 2)
                .checked_div(alpha)
                .unwrap_or(0);
            *channel = u8::try_from(color).unwrap_or(u8::MAX);
        }
    }
    resized
}

fn premultiply(image: &mut RgbaImage) {
    for Rgba([r, g, b, a]) in image.pixels_mut() {
        for channel in [r, g, b] {
            let color = (u32::from(*channel) * u32::from(*a) + 127) / 255;
            *channel = u8::try_from(color).unwrap_or(u8::MAX);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageEncoder as _, codecs::png::PngEncoder};

    const RED: Rgba<u8> = Rgba([220, 30, 20, 255]);
    const BLUE: Rgba<u8> = Rgba([20, 60, 230, 255]);
    const CLEAR: Rgba<u8> = Rgba([0, 0, 0, 0]);

    /// ファイルに書いてから [`from_file`] で変える。
    fn convert(image: &RgbaImage, name: &str) -> RgbaImage {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(name);
        match ImageFormat::from_path(&path).unwrap() {
            // JPEG には透明度がない
            ImageFormat::Jpeg => DynamicImage::from(image.clone())
                .into_rgb8()
                .save(&path)
                .unwrap(),
            _ => image.save(&path).unwrap(),
        }
        decode(&from_file(&path).unwrap())
    }

    fn decode(png: &[u8]) -> RgbaImage {
        image::load_from_memory_with_format(png, ImageFormat::Png)
            .unwrap()
            .into_rgba8()
    }

    fn near(a: Rgba<u8>, b: Rgba<u8>) -> bool {
        a.0.iter().zip(b.0).all(|(a, b)| a.abs_diff(b) <= 6)
    }

    /// 中央の円だけが塗ってあり、ほかは透明な絵。
    fn disc(size: u32, color: Rgba<u8>) -> RgbaImage {
        let middle = (size as f32 - 1.0) / 2.0;
        RgbaImage::from_fn(size, size, |x, y| {
            let distance = (x as f32 - middle).hypot(y as f32 - middle);
            if distance < size as f32 * 0.4 {
                color
            } else {
                CLEAR
            }
        })
    }

    #[test]
    fn large_images_are_cropped_and_shrunk() {
        // 左右の端だけ青い、横長の画像
        let wide = RgbaImage::from_fn(
            1200,
            600,
            |x, _| {
                if (300..900).contains(&x) { RED } else { BLUE }
            },
        );
        for name in ["a.png", "a.jpg", "a.webp", "a.bmp", "a.gif"] {
            let icon = convert(&wide, name);
            assert_eq!(icon.dimensions(), (256, 256), "{name}");
            for (x, y) in [(4, 4), (251, 4), (128, 128), (4, 251), (251, 251)] {
                let pixel = *icon.get_pixel(x, y);
                assert!(near(pixel, RED), "{name} {x},{y}: {pixel:?}");
            }
        }
        let tall = imageops::rotate90(&wide);
        assert!(near(*convert(&tall, "b.png").get_pixel(128, 4), RED));
    }

    #[test]
    fn small_images_keep_their_size() {
        let icon = convert(&RgbaImage::from_pixel(48, 40, BLUE), "a.png");
        assert_eq!(icon.dimensions(), (40, 40));
        assert_eq!(*icon.get_pixel(20, 20), BLUE);
        // 1 画素でも止まらない
        assert_eq!(convert(&disc(1, RED), "b.png").dimensions(), (1, 1));
    }

    #[test]
    fn transparent_edges_do_not_bleed() {
        let icon = convert(&disc(1024, RED), "a.png");
        assert_eq!(icon.get_pixel(2, 2).0[3], 0);
        // 縁の半透明のところにも、透明なところの黒が混ざらない
        let edge = icon.pixels().filter(|p| (40..216).contains(&p.0[3]));
        let mut count = 0;
        for pixel in edge {
            let [r, g, b, _] = pixel.0;
            assert!(near(Rgba([r, g, b, 255]), RED), "{pixel:?}");
            count += 1;
        }
        assert!(count > 100);
    }

    /// `size` の絵と、その右に縮めた絵を並べた画像。
    fn with_mipmaps(image: &RgbaImage, levels: u32) -> RgbaImage {
        let size = image.width();
        let width = (0..levels).map(|n| size >> n).sum();
        let mut sheet = RgbaImage::new(width, size);
        let mut x = 0;
        for level in 0..levels {
            let mipmap = resize(image.clone(), size >> level);
            imageops::replace(&mut sheet, &mipmap, i64::from(x), 0);
            x += size >> level;
        }
        sheet
    }

    #[test]
    fn factorio_icons_use_the_largest_picture() {
        let picture = disc(64, RED);
        for (levels, width) in [(2, 96), (3, 112), (4, 120)] {
            let sheet = with_mipmaps(&picture, levels);
            assert_eq!(sheet.dimensions(), (width, 64));
            assert_eq!(convert(&sheet, "a.png"), picture, "{levels} 段");
        }
    }

    #[test]
    fn wide_pictures_are_not_mistaken_for_factorio_icons() {
        // 余白の多い横長の絵。左端の正方形と、その右は似ていない
        let mut logo = RgbaImage::from_pixel(120, 64, Rgba([255, 255, 255, 255]));
        for x in 50..70 {
            for y in 22..42 {
                logo.put_pixel(x, y, BLUE);
            }
        }
        assert!(!has_mipmaps(&logo));
        let icon = convert(&logo, "a.png");
        assert_eq!(*icon.get_pixel(32, 32), BLUE);
        // 1 色だけの画像は、どこを切り抜いても同じ
        assert!(!has_mipmaps(&RgbaImage::from_pixel(96, 64, RED)));
    }

    #[test]
    fn photos_are_turned_the_right_way_up() {
        // 左が赤、右が青の画像に「時計回りに 90 度回して見る」と書いておく
        let image = RgbaImage::from_fn(64, 64, |x, _| if x < 32 { RED } else { BLUE });
        let exif = [
            b"II*\0\x08\0\0\0".as_slice(),
            b"\x01\0",
            b"\x12\x01\x03\0\x01\0\0\0\x06\0\0\0",
            b"\0\0\0\0",
        ]
        .concat();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("photo.png");
        let mut encoder = PngEncoder::new(File::create(&path).unwrap());
        encoder.set_exif_metadata(exif).unwrap();
        encoder
            .write_image(image.as_raw(), 64, 64, image::ExtendedColorType::Rgba8)
            .unwrap();
        let icon = decode(&from_file(&path).unwrap());
        assert_eq!(*icon.get_pixel(32, 4), RED);
        assert_eq!(*icon.get_pixel(32, 60), BLUE);
    }

    #[test]
    fn other_files_are_errors() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("メモ.png");
        assert!(matches!(from_file(&path), Err(Error::Io { .. })));
        std::fs::write(&path, b"not an image").unwrap();
        let error = from_file(&path).unwrap_err();
        assert!(matches!(error, Error::InvalidImage(_)));
        assert_eq!(error.to_string(), "メモ.png は画像として読めません");
        // 途中で切れている画像
        let mut png = Cursor::new(Vec::new());
        disc(64, RED).write_to(&mut png, ImageFormat::Png).unwrap();
        std::fs::write(&path, &png.get_ref()[..60]).unwrap();
        assert!(matches!(from_file(&path), Err(Error::InvalidImage(_))));
        // 拡張子が違っていても、知らないものでも、中身が画像なら読める
        for name in ["picture.jpg", "picture.jfif"] {
            let path = tmp.path().join(name);
            std::fs::write(&path, png.get_ref()).unwrap();
            assert!(from_file(&path).is_ok(), "{name}");
        }
    }
}
