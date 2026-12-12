//! セーブのヘッダー（Factorio のバージョンと、使っている Mod の一覧）の読み取り。
//!
//! セーブの zip の `level.dat0`（zlib で圧縮されている）の先頭に入っている。公開された仕様はなく、
//! Factorio 2.0.43・2.0.77・2.1.25 のセーブの中身から形を調べた。
//!
//! `level-init.dat` にも同じ形のヘッダーが圧縮されずに入っているが、そちらは**マップを作ったときのもの**で、
//! 新しい Factorio や違う Mod で保存し直しても変わらない。読み間違えないこと。
//!
//! ```text
//! u16×4        保存した Factorio のバージョン（major, minor, patch, build）
//! u8
//! string       キャンペーン名
//! string       シナリオ名（freeplay）
//! string       シナリオの Mod（base）
//! u8×3         難易度・クリア済み・勝利
//! string       次のレベル
//! u8×4         続行できるか、など
//! opt u16×3    読み込んだ Factorio のバージョン
//! u32          そのビルド番号
//! u8           コマンドを使えるか
//! [u8; 4]      2.0 で増えた項目（中身は不明）
//! opt u32      Mod の数
//!   string       名前
//!   opt u16×3    バージョン
//!   u32          CRC
//! ```
//!
//! `opt` は 255 未満なら 1 バイト、それ以上なら 0xFF に続けて本来の幅で書く可変長の数。
//! 文字列は opt u32 の長さと UTF-8 の中身。

use std::{io::Read as _, path::Path};

use flate2::read::ZlibDecoder;

use crate::{Error, Result, Version, saves};

/// セーブのヘッダー。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveHeader {
    /// 保存した Factorio のバージョン
    pub version: Version,
    /// 使っている Mod（`base` や拡張も含む）
    pub mods: Vec<(String, Version)>,
}

impl SaveHeader {
    pub fn read(save: &Path) -> Result<Self> {
        let error = |message: &str| Error::Parse {
            path: save.to_owned(),
            message: message.to_owned(),
        };
        // ヘッダーは先頭にあり、Mod が多くても数十 KB に収まる
        const LIMIT: u64 = 256 * 1024;
        let compressed = saves::read_entry(save, "level.dat0", Some(LIMIT))?
            .ok_or_else(|| error("セーブの中に level.dat0 がありません"))?;
        let mut bytes = Vec::new();
        // 途中までしか読んでいないので、終わりで必ずエラーになる。展開できたところまでを使う
        let _ = ZlibDecoder::new(compressed.as_slice())
            .take(LIMIT)
            .read_to_end(&mut bytes);
        Self::parse(&bytes).ok_or_else(|| error("ヘッダーの形が想定と違います"))
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader(bytes);
        let version = Version::new(r.u16()?, r.u16()?, r.u16()?);
        r.skip(2 + 1)?;
        for _ in 0..3 {
            r.string()?;
        }
        r.skip(3)?;
        r.string()?;
        r.skip(4)?;
        r.version()?;
        r.skip(4 + 1)?;
        // 2.0 で増えた 4 バイト。ほかのバージョンでも読めるよう、なかったものとしても試す
        let with_extra = {
            let mut r = r;
            r.skip(4).and_then(|()| r.mods())
        };
        let mods = with_extra.or_else(|| r.mods())?;
        Some(Self { version, mods })
    }

    /// 拡張と `base` を除いた Mod の数。
    pub fn mod_count(&self) -> usize {
        self.mods
            .iter()
            .filter(|(name, _)| {
                name != "base" && !crate::factorio::EXPANSION_MODS.contains(&name.as_str())
            })
            .count()
    }
}

/// バイト列を先頭から読む。足りなければ `None`。
#[derive(Clone, Copy)]
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }

    fn skip(&mut self, n: usize) -> Option<()> {
        self.take(n).map(|_| ())
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn opt_u16(&mut self) -> Option<u16> {
        match self.u8()? {
            0xff => self.u16(),
            n => Some(n.into()),
        }
    }

    fn opt_u32(&mut self) -> Option<u32> {
        match self.u8()? {
            0xff => self.u32(),
            n => Some(n.into()),
        }
    }

    fn string(&mut self) -> Option<&'a str> {
        let len = self.opt_u32()?;
        std::str::from_utf8(self.take(len.try_into().ok()?)?).ok()
    }

    fn version(&mut self) -> Option<Version> {
        Some(Version::new(
            self.opt_u16()?,
            self.opt_u16()?,
            self.opt_u16()?,
        ))
    }

    /// Mod の一覧。`base` が入っていなければ、違う場所を読んでいるとみなす。
    fn mods(&mut self) -> Option<Vec<(String, Version)>> {
        let count = self.opt_u32()?;
        let mut mods = Vec::new();
        for _ in 0..count {
            let name = self.string()?;
            if name.is_empty() || name.chars().any(char::is_control) {
                return None;
            }
            let version = self.version()?;
            self.skip(4)?;
            mods.push((name.to_owned(), version));
        }
        mods.iter().any(|(name, _)| name == "base").then_some(mods)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// `level.dat0` と同じように圧縮する。
    pub fn compress(bytes: &[u8]) -> Vec<u8> {
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut encoder, bytes).unwrap();
        encoder.finish().unwrap()
    }

    /// Factorio が書くのと同じ形のヘッダーを作る（保存したバージョンは 2.1.25）。
    pub fn header_bytes(extra: bool, mods: &[(&str, [u8; 3])]) -> Vec<u8> {
        let mut b = vec![2, 0, 1, 0, 25, 0, 10, 0, 0];
        let string = |b: &mut Vec<u8>, s: &str| {
            b.push(s.len() as u8);
            b.extend(s.as_bytes());
        };
        string(&mut b, "");
        string(&mut b, "freeplay");
        string(&mut b, "base");
        b.extend([1, 0, 0]);
        string(&mut b, "");
        b.extend([0, 0, 0, 1]);
        b.extend([2, 1, 25]);
        b.extend(88022_u32.to_le_bytes());
        b.push(1);
        if extra {
            b.extend([0, 0, 0xa0, 0]);
        }
        b.push(mods.len() as u8);
        for (name, version) in mods {
            string(&mut b, name);
            b.extend(version);
            b.extend([1, 2, 3, 4]);
        }
        b.extend([0; 64]);
        b
    }

    #[test]
    fn reads_version_and_mods() {
        let mods = [
            ("base", [2, 1, 25]),
            ("flib", [0, 17, 2]),
            ("Krastorio2", [2, 1, 4]),
        ];
        for extra in [true, false] {
            let header = SaveHeader::parse(&header_bytes(extra, &mods)).unwrap();
            assert_eq!(header.version, Version::new(2, 1, 25));
            assert_eq!(header.mods.len(), 3);
            assert_eq!(header.mods[1], ("flib".into(), Version::new(0, 17, 2)));
            assert_eq!(header.mod_count(), 2);
        }
    }

    #[test]
    fn variable_length_numbers() {
        let mut r = Reader(&[254, 0xff, 0x2c, 0x01, 0xff, 1, 0, 0, 0]);
        assert_eq!(r.opt_u16(), Some(254));
        assert_eq!(r.opt_u16(), Some(300));
        assert_eq!(r.opt_u32(), Some(1));
        assert_eq!(r.u8(), None);
    }

    #[test]
    fn garbage_is_none() {
        assert_eq!(SaveHeader::parse(b""), None);
        assert_eq!(SaveHeader::parse(&[0xff; 100]), None);
        let mut cut = header_bytes(true, &[("base", [2, 1, 25]), ("flib", [0, 1, 0])]);
        cut.truncate(52);
        assert_eq!(SaveHeader::parse(&cut), None);
    }
}
