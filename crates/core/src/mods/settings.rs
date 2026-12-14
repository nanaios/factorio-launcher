//! Mod 設定（`mods/mod-settings.dat`）の読み書きと、プロファイルの間でのコピー。
//!
//! 形は Factorio の wiki（Mod settings file format・Property tree・Data types）による。
//!
//! ```text
//! u16×4          書いた Factorio のバージョン（major, minor, patch, build）
//! u8             フラグ（wiki では常に false。意味が分からないので、読んだまま持つ）
//! property tree  辞書。"startup"・"runtime-global"・"runtime-per-user" の下に、設定の名前 → { "value": 値 }
//! ```
//!
//! property tree は、u8 の型・u8 のフラグ（any-type）・型ごとの中身でできている。
//!
//! | 型 | 中身 |
//! | --- | --- |
//! | 0 なし | なし |
//! | 1 真偽 | u8 |
//! | 2 数 | f64 |
//! | 3 文字列 | 下の文字列 |
//! | 4 リスト・5 辞書 | u32 の数、続けて（文字列のキー, property tree）の組。リストのキーは空 |
//! | 6 符号付き整数 | i64 |
//! | 7 符号なし整数 | u64 |
//!
//! 文字列は、u8（1 なら「なし」）に続けて opt u32 の長さと UTF-8 の中身。opt は 255 未満なら 1 バイト、
//! それ以上なら 0xFF に続けて 4 バイトで書く。数はすべてリトルエンディアン。
//! 読んで書き戻すと元と同じバイト列になることを、Factorio 2.1.25 が書いたファイルで確かめた
//! （バージョンは 2.1.25.10、整数の設定は型 6 で入っていた）。

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{Error, Profile, Result, error::IoResultExt, fs_util};

pub const FILE_NAME: &str = "mod-settings.dat";

/// 入れ子の深さの上限。設定の値は深くても 5 段ほどなので、これより深いものは壊れているとみなす。
const MAX_DEPTH: usize = 64;

/// `mod-settings.dat` の中身。
#[derive(Clone, Debug, PartialEq)]
pub struct ModSettings {
    /// 書いた Factorio のバージョン（major, minor, patch, build）
    version: [u16; 4],
    /// バージョンの後の 1 バイト
    flag: u8,
    /// 根の辞書の any-type フラグ
    root_any_type: bool,
    /// 区分（"startup" など）と、その中身。中身はふつう、設定の名前 → `{ "value": 値 }` の辞書
    sections: Entries,
}

/// 辞書とリストの中身。キーが「なし」と空の文字列は区別して書き戻す。
type Entries = Vec<(Option<String>, Tree)>;

#[derive(Clone, Debug, PartialEq)]
struct Tree {
    any_type: bool,
    value: Value,
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    None,
    Bool(bool),
    Number(f64),
    String(Option<String>),
    List(Entries),
    Dictionary(Entries),
    Signed(i64),
    Unsigned(u64),
}

impl ModSettings {
    /// バイト列から読む。形が違えば、その説明を返す。
    pub fn parse(bytes: &[u8]) -> Result<Self, &'static str> {
        let mut r = Reader(bytes);
        let version = [r.u16()?, r.u16()?, r.u16()?, r.u16()?];
        let flag = r.u8()?;
        let root = r.tree(0)?;
        if !r.0.is_empty() {
            return Err("終わりに余計なデータがあります");
        }
        let Value::Dictionary(sections) = root.value else {
            return Err("中身が辞書ではありません");
        };
        Ok(Self {
            version,
            flag,
            root_any_type: root.any_type,
            sections,
        })
    }

    /// ファイルから読む。なければ `None`。
    fn read(path: &Path) -> Result<Option<(Vec<u8>, Self)>> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e).at(path),
        };
        let settings = Self::parse(&bytes).map_err(|message| Error::Parse {
            path: path.to_owned(),
            message: message.to_owned(),
        })?;
        Ok(Some((bytes, settings)))
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for n in self.version {
            out.extend(n.to_le_bytes());
        }
        out.push(self.flag);
        out.push(5);
        out.push(self.root_any_type.into());
        write_entries(&mut out, &self.sections);
        out
    }

    /// `other` の設定で上書きする。`self` にしかない設定は残す。
    ///
    /// 区分ごとに、同じ名前の設定は `other` の値にし、`self` にない設定は後ろに足す。
    /// 辞書になっていない区分は、まるごと `other` のものにする。
    /// バージョンは新しいほうにする（同じなら `self` のまま）。
    pub fn merge_from(&mut self, other: &Self) {
        for (name, from) in &other.sections {
            let Some(i) = self.sections.iter().position(|(n, _)| n == name) else {
                self.sections.push((name.clone(), from.clone()));
                continue;
            };
            let to = &mut self.sections[i].1;
            match (&mut to.value, &from.value) {
                (Value::Dictionary(settings), Value::Dictionary(from_settings)) => {
                    for (key, value) in from_settings {
                        match settings.iter_mut().find(|(k, _)| k == key) {
                            Some((_, old)) => old.clone_from(value),
                            None => settings.push((key.clone(), value.clone())),
                        }
                    }
                }
                _ => to.clone_from(from),
            }
        }
        if other.version > self.version {
            self.version = other.version;
            self.flag = other.flag;
        }
    }
}

/// プロファイルの Mod 設定のファイル。
pub fn file(profile: &Profile) -> PathBuf {
    profile.mods_dir().join(FILE_NAME)
}

/// `from` の Mod 設定を `to` に写す。
///
/// `to` に Mod 設定がなければ、そのままコピーする。あれば、同じ名前の設定を `from` の値にし、
/// `to` にしかない設定（`from` で使っていない Mod のもの）は残す。
/// 書き換える前の `to` の Mod 設定を返すので、[`Backup::restore`] で元に戻せる。
pub fn copy(from: &Profile, to: &Profile) -> Result<Backup> {
    let (source, settings) = ModSettings::read(&file(from))?
        .ok_or_else(|| Error::NoModSettings(from.name().to_owned()))?;
    let path = file(to);
    let previous = ModSettings::read(&path)?;
    let merged = match &previous {
        // Factorio が書いたものを、手を加えずに使う
        None => source,
        Some((_, current)) => {
            let mut merged = current.clone();
            merged.merge_from(&settings);
            merged.to_bytes()
        }
    };
    fs_util::write_atomic(&path, &merged)?;
    Ok(Backup {
        path,
        previous: previous.map(|(bytes, _)| bytes),
    })
}

/// [`copy`] で書き換える前の Mod 設定。
#[derive(Clone, Debug)]
pub struct Backup {
    path: PathBuf,
    /// 書き換える前の中身。もともとなければ `None`
    previous: Option<Vec<u8>>,
}

impl Backup {
    /// 書き換える前に戻す。もともとなければ消す。
    pub fn restore(&self) -> Result<()> {
        match &self.previous {
            Some(bytes) => fs_util::write_atomic(&self.path, bytes),
            None => fs_util::remove_file_if_exists(&self.path),
        }
    }
}

/// バイト列を先頭から読む。
struct Reader<'a>(&'a [u8]);

const TRUNCATED: &str = "途中で終わっています";

impl<'a> Reader<'a> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], &'static str> {
        let (head, rest) = self.0.split_first_chunk::<N>().ok_or(TRUNCATED)?;
        self.0 = rest;
        Ok(*head)
    }

    fn bytes(&mut self, n: usize) -> Result<&'a [u8], &'static str> {
        let (head, rest) = self.0.split_at_checked(n).ok_or(TRUNCATED)?;
        self.0 = rest;
        Ok(head)
    }

    fn u8(&mut self) -> Result<u8, &'static str> {
        self.take::<1>().map(|[b]| b)
    }

    fn u16(&mut self) -> Result<u16, &'static str> {
        self.take().map(u16::from_le_bytes)
    }

    fn u32(&mut self) -> Result<u32, &'static str> {
        self.take().map(u32::from_le_bytes)
    }

    /// 0 か 1 だけを受け付ける。ほかの値は書き戻すと変わってしまうので、壊れているとみなす。
    fn bool(&mut self) -> Result<bool, &'static str> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err("真偽値が 0 でも 1 でもありません"),
        }
    }

    fn opt_u32(&mut self) -> Result<u32, &'static str> {
        match self.u8()? {
            0xff => self.u32(),
            n => Ok(n.into()),
        }
    }

    fn string(&mut self) -> Result<Option<String>, &'static str> {
        if self.bool()? {
            return Ok(None);
        }
        let len = usize::try_from(self.opt_u32()?).map_err(|_| TRUNCATED)?;
        let bytes = self.bytes(len)?;
        let text = std::str::from_utf8(bytes).map_err(|_| "文字列が UTF-8 ではありません")?;
        Ok(Some(text.to_owned()))
    }

    fn tree(&mut self, depth: usize) -> Result<Tree, &'static str> {
        if depth > MAX_DEPTH {
            return Err("入れ子が深すぎます");
        }
        let kind = self.u8()?;
        let any_type = self.bool()?;
        let value = match kind {
            0 => Value::None,
            1 => Value::Bool(self.bool()?),
            2 => Value::Number(f64::from_le_bytes(self.take()?)),
            3 => Value::String(self.string()?),
            4 => Value::List(self.entries(depth)?),
            5 => Value::Dictionary(self.entries(depth)?),
            6 => Value::Signed(i64::from_le_bytes(self.take()?)),
            7 => Value::Unsigned(u64::from_le_bytes(self.take()?)),
            _ => return Err("知らない型があります"),
        };
        Ok(Tree { any_type, value })
    }

    fn entries(&mut self, depth: usize) -> Result<Entries, &'static str> {
        let count = self.u32()?;
        // 数は信用せず、読めた分だけ積む（壊れたファイルで大きな領域を確保しない）
        let mut entries = Vec::new();
        for _ in 0..count {
            let key = self.string()?;
            entries.push((key, self.tree(depth + 1)?));
        }
        Ok(entries)
    }
}

fn write_tree(out: &mut Vec<u8>, tree: &Tree) {
    let kind = match &tree.value {
        Value::None => 0,
        Value::Bool(_) => 1,
        Value::Number(_) => 2,
        Value::String(_) => 3,
        Value::List(_) => 4,
        Value::Dictionary(_) => 5,
        Value::Signed(_) => 6,
        Value::Unsigned(_) => 7,
    };
    out.push(kind);
    out.push(tree.any_type.into());
    match &tree.value {
        Value::None => {}
        Value::Bool(b) => out.push((*b).into()),
        Value::Number(n) => out.extend(n.to_le_bytes()),
        Value::String(s) => write_string(out, s.as_deref()),
        Value::List(entries) | Value::Dictionary(entries) => write_entries(out, entries),
        Value::Signed(n) => out.extend(n.to_le_bytes()),
        Value::Unsigned(n) => out.extend(n.to_le_bytes()),
    }
}

fn write_entries(out: &mut Vec<u8>, entries: &Entries) {
    let count = u32::try_from(entries.len()).expect("u32 で数えられないほどの設定は読めない");
    out.extend(count.to_le_bytes());
    for (key, tree) in entries {
        write_string(out, key.as_deref());
        write_tree(out, tree);
    }
}

fn write_string(out: &mut Vec<u8>, s: Option<&str>) {
    let Some(s) = s else {
        out.push(1);
        return;
    };
    out.push(0);
    let len = u32::try_from(s.len()).expect("4 GB を超える文字列は読めない");
    match u8::try_from(len) {
        Ok(short) if short < 0xff => out.push(short),
        _ => {
            out.push(0xff);
            out.extend(len.to_le_bytes());
        }
    }
    out.extend(s.as_bytes());
}

#[cfg(test)]
pub(crate) mod test_util {
    //! テスト用に、Factorio が書くのと同じ形の `mod-settings.dat` を組み立てる。

    /// 設定の値。
    pub enum V<'a> {
        Bool(bool),
        Number(f64),
        Str(&'a str),
        Int(i64),
        /// 色（r, g, b, a の辞書）
        Color([f64; 4]),
    }

    /// `sections` は（区分, [(設定の名前, 値)]）の並び。バージョンは、2.1.25 が書いたものと同じ。
    pub fn settings_bytes(sections: &[(&str, &[(&str, V)])]) -> Vec<u8> {
        settings_bytes_at([2, 1, 25, 10], sections)
    }

    pub fn settings_bytes_at(version: [u16; 4], sections: &[(&str, &[(&str, V)])]) -> Vec<u8> {
        let mut b = Vec::new();
        for n in version {
            b.extend(n.to_le_bytes());
        }
        b.push(0);
        dict_header(&mut b, sections.len());
        for (section, settings) in sections {
            key(&mut b, section);
            dict_header(&mut b, settings.len());
            for (name, value) in *settings {
                key(&mut b, name);
                dict_header(&mut b, 1);
                key(&mut b, "value");
                write_value(&mut b, value);
            }
        }
        b
    }

    fn dict_header(b: &mut Vec<u8>, len: usize) {
        b.extend([5, 0]);
        b.extend(u32::try_from(len).unwrap().to_le_bytes());
    }

    fn key(b: &mut Vec<u8>, s: &str) {
        b.push(0);
        b.push(u8::try_from(s.len()).unwrap());
        b.extend(s.as_bytes());
    }

    fn write_value(b: &mut Vec<u8>, value: &V) {
        match value {
            V::Bool(v) => b.extend([1, 0, u8::from(*v)]),
            V::Number(n) => {
                b.extend([2, 0]);
                b.extend(n.to_le_bytes());
            }
            V::Str(s) => {
                b.extend([3, 0]);
                key(b, s);
            }
            V::Int(n) => {
                b.extend([6, 0]);
                b.extend(n.to_le_bytes());
            }
            V::Color(rgba) => {
                dict_header(b, 4);
                for (name, n) in ["r", "g", "b", "a"].iter().zip(rgba) {
                    key(b, name);
                    b.extend([2, 0]);
                    b.extend(n.to_le_bytes());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        test_util::{V, settings_bytes, settings_bytes_at},
        *,
    };
    use crate::ProfileStore;

    fn sample() -> Vec<u8> {
        settings_bytes(&[
            (
                "startup",
                &[
                    ("kr-realistic-reactors", V::Bool(true)),
                    ("kr-loaders", V::Str("enabled")),
                ],
            ),
            (
                "runtime-global",
                &[("rich-text-power", V::Int(-5)), ("speed", V::Number(1.5))],
            ),
            (
                "runtime-per-user",
                &[
                    ("kr-shelter-color", V::Color([1.0, 0.5, 0.0, 1.0])),
                    // 空の文字列は「なし」とは別の形で入っている
                    ("ee-default-infinity-filters", V::Str("")),
                ],
            ),
        ])
    }

    /// 入っている設定の数（区分をまたいだ合計）。
    fn count(settings: &ModSettings) -> usize {
        settings
            .sections
            .iter()
            .map(|(_, tree)| match &tree.value {
                Value::Dictionary(settings) => settings.len(),
                _ => 0,
            })
            .sum()
    }

    /// 指定した区分の、設定の値を取り出す。
    fn value<'a>(settings: &'a ModSettings, section: &str, name: &str) -> Option<&'a Value> {
        let (_, tree) = settings
            .sections
            .iter()
            .find(|(n, _)| n.as_deref() == Some(section))?;
        let Value::Dictionary(entries) = &tree.value else {
            return None;
        };
        let (_, setting) = entries.iter().find(|(n, _)| n.as_deref() == Some(name))?;
        let Value::Dictionary(fields) = &setting.value else {
            return None;
        };
        fields
            .iter()
            .find(|(n, _)| n.as_deref() == Some("value"))
            .map(|(_, tree)| &tree.value)
    }

    #[test]
    fn round_trips_byte_for_byte() {
        let bytes = sample();
        let settings = ModSettings::parse(&bytes).unwrap();
        assert_eq!(settings.version, [2, 1, 25, 10]);
        assert_eq!(count(&settings), 6);
        assert_eq!(
            value(&settings, "runtime-global", "rich-text-power"),
            Some(&Value::Signed(-5))
        );
        assert_eq!(settings.to_bytes(), bytes);
    }

    #[test]
    fn round_trips_unusual_shapes() {
        // 長い文字列（opt の長い形）・「なし」のキー・リスト・符号なし整数・any-type フラグ
        let long = "x".repeat(300);
        let mut b = vec![1, 0, 1, 0, 110, 0, 0, 0, 1];
        b.extend([5, 1, 2, 0, 0, 0]);
        b.extend([0, 0xff]);
        b.extend(300_u32.to_le_bytes());
        b.extend(long.as_bytes());
        b.extend([3, 0, 1]);
        b.push(1);
        b.extend([4, 0, 2, 0, 0, 0]);
        b.extend([0, 0, 0, 0]);
        b.extend([1, 7, 1]);
        b.extend(u64::MAX.to_le_bytes());
        let settings = ModSettings::parse(&b).unwrap();
        assert_eq!(settings.flag, 1);
        assert!(settings.root_any_type);
        assert_eq!(settings.to_bytes(), b);
    }

    #[test]
    fn rejects_broken_files() {
        let bytes = sample();
        assert!(ModSettings::parse(b"").is_err());
        assert!(ModSettings::parse(&bytes[..bytes.len() - 1]).is_err());
        let mut extra = bytes.clone();
        extra.push(0);
        assert!(ModSettings::parse(&extra).is_err());
        // 根が辞書ではない
        let mut not_dict = bytes[..9].to_vec();
        not_dict.extend([1, 0, 1]);
        assert!(ModSettings::parse(&not_dict).is_err());
        // 知らない型
        let mut unknown = bytes[..9].to_vec();
        unknown.extend([9, 0]);
        assert!(ModSettings::parse(&unknown).is_err());
        // 数だけ大きくて中身がない
        let mut huge = bytes[..9].to_vec();
        huge.extend([5, 0, 0xff, 0xff, 0xff, 0xff]);
        assert!(ModSettings::parse(&huge).is_err());
        // 深すぎる入れ子でも、スタックを使い切らずに止まる
        let mut deep = bytes[..9].to_vec();
        for _ in 0..10_000 {
            deep.extend([4, 0, 1, 0, 0, 0, 1]);
        }
        assert!(ModSettings::parse(&deep).is_err());
    }

    #[test]
    fn merge_overwrites_same_names_and_keeps_the_rest() {
        let mut to = ModSettings::parse(&settings_bytes(&[
            (
                "startup",
                &[
                    ("kr-loaders", V::Str("disabled")),
                    ("qol-only", V::Bool(false)),
                ],
            ),
            ("runtime-per-user", &[("qol-color", V::Bool(true))]),
        ]))
        .unwrap();
        let from = ModSettings::parse(&sample()).unwrap();
        to.merge_from(&from);

        // 同じ名前は from の値
        assert_eq!(
            value(&to, "startup", "kr-loaders"),
            Some(&Value::String(Some("enabled".into())))
        );
        // to にしかないものは残る
        assert_eq!(value(&to, "startup", "qol-only"), Some(&Value::Bool(false)));
        assert_eq!(
            value(&to, "runtime-per-user", "qol-color"),
            Some(&Value::Bool(true))
        );
        // from にしかないものは足される（区分ごと足されるものも）
        assert!(value(&to, "startup", "kr-realistic-reactors").is_some());
        assert!(value(&to, "runtime-global", "speed").is_some());
        assert!(value(&to, "runtime-per-user", "kr-shelter-color").is_some());
        assert_eq!(count(&to), 8);
        // 書き戻したものも読める
        assert_eq!(ModSettings::parse(&to.to_bytes()).unwrap(), to);
    }

    #[test]
    fn merge_takes_the_newer_version() {
        let old = settings_bytes_at([2, 0, 77, 0], &[("startup", &[("a", V::Bool(true))])]);
        let new = settings_bytes_at([2, 1, 25, 0], &[("startup", &[("a", V::Bool(false))])]);
        let mut to = ModSettings::parse(&old).unwrap();
        to.merge_from(&ModSettings::parse(&new).unwrap());
        assert_eq!(to.version, [2, 1, 25, 0]);
        let mut to = ModSettings::parse(&new).unwrap();
        to.merge_from(&ModSettings::parse(&old).unwrap());
        assert_eq!(to.version, [2, 1, 25, 0]);
        assert_eq!(value(&to, "startup", "a"), Some(&Value::Bool(true)));
    }

    #[test]
    fn copy_between_profiles_and_restore() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(tmp.path().join("profiles"));
        let a = store.create("A").unwrap();
        let b = store.create("B").unwrap();
        let c = store.create("C").unwrap();

        // コピー元に Mod 設定がない
        assert!(matches!(copy(&a, &b), Err(Error::NoModSettings(_))));

        // コピー先にないときは、そのままコピーする
        fs::write(file(&a), sample()).unwrap();
        let backup = copy(&a, &b).unwrap();
        assert_eq!(fs::read(file(&b)).unwrap(), sample());
        backup.restore().unwrap();
        assert!(!file(&b).exists(), "もともとなかったので消える");

        // あるときは、c にしかない設定を残して上書きする
        let own = settings_bytes(&[(
            "startup",
            &[("kr-loaders", V::Str("disabled")), ("c-only", V::Int(3))],
        )]);
        fs::write(file(&c), &own).unwrap();
        let backup = copy(&a, &c).unwrap();
        let merged = ModSettings::parse(&fs::read(file(&c)).unwrap()).unwrap();
        assert_eq!(count(&merged), 7);
        assert_eq!(value(&merged, "startup", "c-only"), Some(&Value::Signed(3)));
        assert_eq!(
            value(&merged, "startup", "kr-loaders"),
            Some(&Value::String(Some("enabled".into())))
        );
        // コピー元は変わらない
        assert_eq!(fs::read(file(&a)).unwrap(), sample());
        backup.restore().unwrap();
        assert_eq!(fs::read(file(&c)).unwrap(), own);

        // 壊れたものは書き換えない
        fs::write(file(&c), b"broken").unwrap();
        assert!(matches!(copy(&a, &c), Err(Error::Parse { .. })));
        assert_eq!(fs::read(file(&c)).unwrap(), b"broken");
    }

    #[test]
    fn copy_into_standard_profile_creates_mods_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let mut store = ProfileStore::new(tmp.path().join("profiles"));
        let main = tmp.path().join("Factorio");
        store.set_standard_dir(Some(main.clone()));
        let a = store.create("A").unwrap();
        fs::write(file(&a), sample()).unwrap();
        let standard = store.get(crate::profile::STANDARD_ID).unwrap();
        // 一度も起動していない標準の Factorio には、まだ mods/ がない
        copy(&a, &standard).unwrap();
        assert_eq!(
            fs::read(main.join("mods").join(FILE_NAME)).unwrap(),
            sample()
        );
    }
}
