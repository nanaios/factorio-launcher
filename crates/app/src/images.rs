//! セーブの画面写真・Mod のサムネイル・プロファイルのアイコンを、別のスレッドで読み込む。

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use eframe::egui::{self, ColorImage, Rect, TextureHandle, TextureOptions, Ui};
use factorio_launcher_core::{Profile, SaveFile, SaveHeader, icon, portal::Portal, saves};
use image::RgbaImage;

use crate::widgets::{self, IconImage};

/// 画面写真はこの大きさに収まるように縮める。
const MAX_WIDTH: u32 = 640;
const MAX_HEIGHT: u32 = 640;

/// 読み込むもの。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    /// 同じパスのまま上書きされるので、更新日時も見る
    Save(PathBuf, Option<i64>),
    /// Mod Portal の画像のパス
    Mod(String),
    /// プロファイルのアイコンの画像と更新日時、描く大きさ（一辺の画素数）
    Icon(PathBuf, i64, u32),
}

/// 読み込んだもの。
#[derive(Clone)]
pub struct Loaded {
    /// 画像がないセーブもある
    pub texture: Option<TextureHandle>,
    /// 透明なところがある
    pub has_alpha: bool,
    /// セーブのときだけ
    pub header: Option<Arc<SaveHeader>>,
}

struct Response {
    key: Key,
    image: Option<ColorImage>,
    header: Option<SaveHeader>,
}

pub struct Images {
    ctx: egui::Context,
    /// 読み込み中のものは `None`
    entries: HashMap<Key, Option<Loaded>>,
    save_requests: Sender<Key>,
    mod_requests: Sender<Key>,
    icon_requests: Sender<Key>,
    responses: Receiver<Response>,
}

impl Images {
    pub fn new(ctx: &egui::Context, portal: Portal) -> Self {
        let (tx, responses) = mpsc::channel();
        // 種類ごとに別のスレッドにして、通信や大きなセーブを待たないようにする
        let load = move |key: &Key| match key {
            Key::Save(path, _) => {
                let image = saves::preview(path).ok().flatten();
                let header = SaveHeader::read(path).ok();
                (image.as_deref().and_then(decode), header)
            }
            Key::Mod(path) => {
                let image = portal.thumbnail(path).ok();
                (image.as_deref().and_then(decode), None)
            }
            Key::Icon(path, _, size) => (decode_icon(path, *size), None),
        };
        let save_requests = spawn_worker(ctx, tx.clone(), load.clone());
        let mod_requests = spawn_worker(ctx, tx.clone(), load.clone());
        let icon_requests = spawn_worker(ctx, tx, load);
        Self {
            ctx: ctx.clone(),
            entries: HashMap::new(),
            save_requests,
            mod_requests,
            icon_requests,
            responses,
        }
    }

    /// 読み込みが終わったものを取り込む。毎フレーム呼ぶ。
    pub fn poll(&mut self) {
        while let Ok(response) = self.responses.try_recv() {
            let has_alpha = response
                .image
                .as_ref()
                .is_some_and(|image| image.pixels().iter().any(|p| !p.is_opaque()));
            let texture = response.image.map(|image| {
                self.ctx
                    .load_texture("thumbnail", image, TextureOptions::LINEAR)
            });
            self.entries.insert(
                response.key,
                Some(Loaded {
                    texture,
                    has_alpha,
                    header: response.header.map(Arc::new),
                }),
            );
        }
    }

    /// セーブの画面写真とヘッダー。まだなら読み込みを始めて `None` を返す。
    pub fn save(&mut self, save: &SaveFile) -> Option<Loaded> {
        let modified = save.modified.map(|t| t.as_millisecond());
        self.get(Key::Save(save.path.clone(), modified))
    }

    /// Mod のサムネイル。まだなら読み込みを始めて `None` を返す。
    pub fn mod_thumbnail(&mut self, path: &str) -> Option<Loaded> {
        self.get(Key::Mod(path.to_owned()))
    }

    /// プロファイルのアイコンを `rect` に描く。画像を選んでいなければ、名前の頭文字にする。
    pub fn paint_profile_icon(&mut self, ui: &Ui, rect: Rect, profile: &Profile) {
        let Some(modified) = profile.icon else {
            return widgets::paint_profile_icon(ui, rect, &profile.id, profile.name());
        };
        // 画面の画素と同じ大きさに縮めておき、描くときに粗くならないようにする
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "画面に収まる大きさ"
        )]
        let size = (rect.height() * ui.pixels_per_point()).round().max(1.0) as u32;
        let (path, modified) = (profile.icon_file(), modified.as_millisecond());
        let loaded = self
            .get(Key::Icon(path.clone(), modified, size))
            // 読み込んでいる間は、ほかの画面で使った大きさのもので代わりにして、ちらつかせない
            .or_else(|| self.other_size(&path, modified));
        match loaded {
            None => widgets::paint_icon_image(ui, rect, IconImage::Loading),
            Some(Loaded {
                texture: Some(texture),
                has_alpha,
                ..
            }) => {
                let image = if has_alpha {
                    IconImage::Transparent(&texture)
                } else {
                    IconImage::Opaque(&texture)
                };
                widgets::paint_icon_image(ui, rect, image);
            }
            // ほかのアプリで壊されている
            Some(_) => widgets::paint_profile_icon(ui, rect, &profile.id, profile.name()),
        }
    }

    /// 同じアイコンを別の大きさで読み込んであれば、そのうちいちばん大きいもの。
    fn other_size(&self, path: &Path, modified: i64) -> Option<Loaded> {
        let same = self.entries.iter().filter_map(|(key, loaded)| match key {
            Key::Icon(p, m, size) if p == path && *m == modified => Some((size, loaded.as_ref()?)),
            _ => None,
        });
        same.max_by_key(|(size, _)| **size)
            .map(|(_, loaded)| loaded.clone())
    }

    fn get(&mut self, key: Key) -> Option<Loaded> {
        if let Some(entry) = self.entries.get(&key) {
            return entry.clone();
        }
        let queue = match key {
            Key::Save(..) => &self.save_requests,
            Key::Mod(_) => &self.mod_requests,
            Key::Icon(..) => &self.icon_requests,
        };
        let _ = queue.send(key.clone());
        self.entries.insert(key, None);
        None
    }
}

/// 頼まれた順に読み込むスレッドを作る。
fn spawn_worker(
    ctx: &egui::Context,
    responses: Sender<Response>,
    load: impl Fn(&Key) -> (Option<ColorImage>, Option<SaveHeader>) + Send + 'static,
) -> Sender<Key> {
    let (tx, rx) = mpsc::channel::<Key>();
    let ctx = ctx.clone();
    thread::spawn(move || {
        for key in rx {
            let (image, header) = load(&key);
            let response = Response { key, image, header };
            if responses.send(response).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    tx
}

fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = if image.width() > MAX_WIDTH || image.height() > MAX_HEIGHT {
        image.thumbnail(MAX_WIDTH, MAX_HEIGHT)
    } else {
        image
    };
    Some(color_image(&image.into_rgba8()))
}

/// アイコンの画像を読み、一辺が `size` の正方形にする。
fn decode_icon(path: &Path, size: u32) -> Option<ColorImage> {
    let image = image::open(path).ok()?.into_rgba8();
    Some(color_image(&icon::resize(image, size)))
}

fn color_image(image: &RgbaImage) -> ColorImage {
    let size = [image.width() as usize, image.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, image.as_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_images_are_shrunk() {
        let image = image::RgbImage::from_pixel(1920, 1080, image::Rgb([10, 20, 30]));
        let mut png = std::io::Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let decoded = decode(png.get_ref()).unwrap();
        assert_eq!(decoded.resolution(), [640, 360]);
        assert!(decode(b"not an image").is_none());
    }
}
