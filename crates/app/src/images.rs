//! セーブの画面写真と Mod のサムネイルを、別のスレッドで読み込む。

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use factorio_launcher_core::{SaveFile, SaveHeader, portal::Portal, saves};

/// 画面写真はこの大きさに収まるように縮める。一覧と詳細の両方に同じものを使う。
const MAX_WIDTH: u32 = 640;
const MAX_HEIGHT: u32 = 640;

/// 読み込むもの。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    /// 同じパスのまま上書きされるので、更新日時も見る
    Save(PathBuf, Option<i64>),
    /// Mod Portal の画像のパス
    Mod(String),
}

/// 読み込んだもの。
#[derive(Clone)]
pub struct Loaded {
    /// 画像がないセーブもある
    pub texture: Option<TextureHandle>,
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
    responses: Receiver<Response>,
}

impl Images {
    pub fn new(ctx: &egui::Context, portal: Portal) -> Self {
        let (tx, responses) = mpsc::channel();
        let save_requests = spawn_worker(ctx, tx.clone(), |key| match key {
            Key::Save(path, _) => {
                let image = saves::preview(path).ok().flatten();
                (image, SaveHeader::read(path).ok())
            }
            Key::Mod(_) => (None, None),
        });
        let mod_requests = spawn_worker(ctx, tx, move |key| match key {
            Key::Mod(path) => (portal.thumbnail(path).ok(), None),
            Key::Save(..) => (None, None),
        });
        Self {
            ctx: ctx.clone(),
            entries: HashMap::new(),
            save_requests,
            mod_requests,
            responses,
        }
    }

    /// 読み込みが終わったものを取り込む。毎フレーム呼ぶ。
    pub fn poll(&mut self) {
        while let Ok(response) = self.responses.try_recv() {
            let texture = response.image.map(|image| {
                self.ctx
                    .load_texture("thumbnail", image, TextureOptions::LINEAR)
            });
            self.entries.insert(
                response.key,
                Some(Loaded {
                    texture,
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

    fn get(&mut self, key: Key) -> Option<Loaded> {
        if let Some(entry) = self.entries.get(&key) {
            return entry.clone();
        }
        let queue = match key {
            Key::Save(..) => &self.save_requests,
            Key::Mod(_) => &self.mod_requests,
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
    load: impl Fn(&Key) -> (Option<Vec<u8>>, Option<SaveHeader>) + Send + 'static,
) -> Sender<Key> {
    let (tx, rx) = mpsc::channel::<Key>();
    let ctx = ctx.clone();
    thread::spawn(move || {
        for key in rx {
            let (bytes, header) = load(&key);
            let response = Response {
                key,
                image: bytes.as_deref().and_then(decode),
                header,
            };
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
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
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
