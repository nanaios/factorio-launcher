//! Mod の `info.json` と依存関係の読み取り。

use std::{
    collections::HashMap,
    ffi::OsString,
    fmt,
    fs::{self, File},
    io::Read as _,
    path::Path,
    str::FromStr,
    sync::{Arc, LazyLock, Mutex},
    time::SystemTime,
};

use serde::Deserialize;

use crate::{Error, Result, Version, error::IoResultExt};

/// Mod の `info.json`（ランチャーで使う項目だけ）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModInfo {
    pub name: String,
    pub version: Version,
    pub title: String,
    pub author: String,
    pub description: String,
    /// 対応する Factorio のメジャーバージョン（`2.1` など。patch は 0）
    pub factorio_version: Version,
    pub dependencies: Vec<Dependency>,
}

#[derive(Deserialize)]
struct RawInfo {
    name: String,
    version: String,
    title: Option<String>,
    author: Option<String>,
    description: Option<String>,
    factorio_version: Option<String>,
    dependencies: Option<Vec<String>>,
}

impl ModInfo {
    /// `info.json` の文字列から読む。
    pub fn parse(text: &str) -> Result<Self, String> {
        let raw: RawInfo = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("info.json を読み取れません（{e}）"))?;
        let version = raw.version.parse().map_err(|e| format!("{e}"))?;
        // 省略時は 0.12 とみなすのが Factorio の決まり
        let factorio_version = raw
            .factorio_version
            .as_deref()
            .unwrap_or("0.12")
            .parse()
            .map_err(|e| format!("{e}"))?;
        Ok(Self {
            title: raw.title.unwrap_or_else(|| raw.name.clone()),
            name: raw.name,
            version,
            author: raw.author.unwrap_or_default(),
            description: raw.description.unwrap_or_default(),
            factorio_version,
            dependencies: raw
                .dependencies
                .unwrap_or_else(|| vec!["base".to_owned()])
                .iter()
                .filter_map(|d| d.parse().ok())
                .collect(),
        })
    }

    /// Mod の zip から読む。同じファイルを読み直すときは覚えておいたものを返す。
    pub fn from_zip(path: &Path) -> Result<Arc<Self>> {
        type Key = (OsString, u64, Option<SystemTime>);
        static CACHE: LazyLock<Mutex<HashMap<Key, Arc<ModInfo>>>> = LazyLock::new(Mutex::default);

        let metadata = fs::metadata(path).at(path)?;
        let key = (
            path.file_name().unwrap_or_default().to_owned(),
            metadata.len(),
            metadata.modified().ok(),
        );
        let cache = || CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(info) = cache().get(&key) {
            return Ok(Arc::clone(info));
        }
        let info = Arc::new(Self::read_zip(path).map_err(|message| Error::InvalidMod {
            path: path.to_owned(),
            message,
        })?);
        cache().insert(key, Arc::clone(&info));
        Ok(info)
    }

    fn read_zip(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(file).map_err(|_| "zip として開けません".to_owned())?;
        // zip の中は <フォルダ>/info.json。フォルダの名前は決まっていない
        let index = zip
            .file_names_raw()
            .position(|name| {
                name.strip_suffix(b"/info.json")
                    .is_some_and(|folder| !folder.contains(&b'/'))
            })
            .ok_or("info.json がありません")?;
        let mut text = String::new();
        zip.by_index(index)
            .map_err(|e| e.to_string())?
            .read_to_string(&mut text)
            .map_err(|e| e.to_string())?;
        Self::parse(&text)
    }

    /// 展開した Mod のフォルダから読む。
    pub fn from_dir(path: &Path) -> Result<Arc<Self>> {
        let file = path.join("info.json");
        let text = fs::read_to_string(&file).at(&file)?;
        Self::parse(&text)
            .map(Arc::new)
            .map_err(|message| Error::InvalidMod {
                path: path.to_owned(),
                message,
            })
    }

    /// その Factorio で読み込めるか。メジャーバージョン（`2.1`）が同じものだけが読み込める。
    /// `0.18` の Mod だけは例外として `1.0` でも読み込める。
    pub fn supports(&self, factorio: Version) -> bool {
        supports(self.factorio_version, factorio)
    }
}

/// [`ModInfo::supports`] の判定。
pub fn supports(mod_factorio: Version, factorio: Version) -> bool {
    mod_factorio.major_minor() == factorio.major_minor()
        || (mod_factorio.major_minor() == (0, 18) && factorio.major_minor() == (1, 0))
}

/// 依存関係の種類（`info.json` の `dependencies` の先頭の記号）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DependencyKind {
    /// 記号なし: 必須
    Required,
    /// `~`: 必須だが、読み込み順には影響しない
    RequiredNoOrder,
    /// `+`: 任意だが、一緒に入れることを勧めている（2.1 で増えた）
    Recommended,
    /// `?`: 任意
    Optional,
    /// `(?)`: 任意（画面には出さない）
    HiddenOptional,
    /// `!`: 一緒に使えない
    Incompatible,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VersionOp {
    Lt,
    Le,
    Eq,
    Ge,
    Gt,
}

/// バージョンの条件（`>= 0.17.0`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VersionReq {
    pub op: VersionOp,
    pub version: Version,
}

impl VersionReq {
    pub fn exact(version: Version) -> Self {
        Self {
            op: VersionOp::Eq,
            version,
        }
    }

    pub fn matches(self, version: Version) -> bool {
        match self.op {
            VersionOp::Lt => version < self.version,
            VersionOp::Le => version <= self.version,
            VersionOp::Eq => version == self.version,
            VersionOp::Ge => version >= self.version,
            VersionOp::Gt => version > self.version,
        }
    }
}

impl fmt::Display for VersionReq {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let op = match self.op {
            VersionOp::Lt => "<",
            VersionOp::Le => "<=",
            VersionOp::Eq => "=",
            VersionOp::Ge => ">=",
            VersionOp::Gt => ">",
        };
        write!(f, "{op} {}", self.version)
    }
}

/// 依存関係 1 つ（`? some-other-mod >= 4.2.0`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    pub kind: DependencyKind,
    pub name: String,
    pub req: Option<VersionReq>,
}

impl Dependency {
    pub fn is_required(&self) -> bool {
        matches!(
            self.kind,
            DependencyKind::Required | DependencyKind::RequiredNoOrder
        )
    }

    /// そのバージョンで条件を満たすか。条件がなければ何でもよい。
    pub fn accepts(&self, version: Version) -> bool {
        self.req.is_none_or(|req| req.matches(version))
    }
}

/// 依存関係として読めなかった。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("「{0}」は依存関係として読めません")]
pub struct ParseDependencyError(String);

impl FromStr for Dependency {
    type Err = ParseDependencyError;

    /// `<記号> <名前> <演算子> <バージョン>`。名前には空白が入ることがある（`Power Armor MK3`）。
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ParseDependencyError(s.to_owned());
        let s_trimmed = s.trim();
        let (kind, rest) = [
            ("(?)", DependencyKind::HiddenOptional),
            ("?", DependencyKind::Optional),
            ("!", DependencyKind::Incompatible),
            ("~", DependencyKind::RequiredNoOrder),
            ("+", DependencyKind::Recommended),
        ]
        .into_iter()
        .find_map(|(prefix, kind)| Some((kind, s_trimmed.strip_prefix(prefix)?)))
        .unwrap_or((DependencyKind::Required, s_trimmed));

        let (name, req) = match rest.find(['<', '>', '=']) {
            None => (rest, None),
            Some(at) => {
                let (name, cond) = rest.split_at(at);
                let (op, version) = [
                    ("<=", VersionOp::Le),
                    (">=", VersionOp::Ge),
                    ("<", VersionOp::Lt),
                    (">", VersionOp::Gt),
                    ("=", VersionOp::Eq),
                ]
                .into_iter()
                .find_map(|(text, op)| Some((op, cond.strip_prefix(text)?)))
                .ok_or_else(err)?;
                let version = version.parse().map_err(|_| err())?;
                (name, Some(VersionReq { op, version }))
            }
        };
        let name = name.trim();
        if name.is_empty() {
            return Err(err());
        }
        Ok(Self {
            kind,
            name: name.to_owned(),
            req,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dep(s: &str) -> Dependency {
        s.parse().unwrap()
    }

    #[test]
    fn parse_dependencies() {
        let d = dep("flib >= 0.17.0");
        assert_eq!(d.kind, DependencyKind::Required);
        assert_eq!(d.name, "flib");
        assert!(d.accepts(Version::new(0, 17, 0)));
        assert!(!d.accepts(Version::new(0, 16, 9)));

        assert_eq!(dep("base").req, None);
        assert_eq!(dep("? quality").kind, DependencyKind::Optional);
        assert_eq!(dep("(?) space-age").kind, DependencyKind::HiddenOptional);
        assert_eq!(dep("~ lib > 1.0.0").kind, DependencyKind::RequiredNoOrder);
        assert_eq!(dep("+ other >= 1.3.0").kind, DependencyKind::Recommended);
        // 空白なし・空白入りの名前
        assert_eq!(dep("!Krastorio").name, "Krastorio");
        assert_eq!(dep("! Power Armor MK3").name, "Power Armor MK3");
        assert_eq!(dep("(?)Flow Control>=3.0.5").name, "Flow Control");
        assert!("".parse::<Dependency>().is_err());
        assert!("a >= x".parse::<Dependency>().is_err());
    }

    #[test]
    fn version_ops() {
        let v = Version::new(1, 2, 3);
        for (op, lower, same, higher) in [
            (VersionOp::Lt, true, false, false),
            (VersionOp::Le, true, true, false),
            (VersionOp::Eq, false, true, false),
            (VersionOp::Ge, false, true, true),
            (VersionOp::Gt, false, false, true),
        ] {
            let req = VersionReq { op, version: v };
            assert_eq!(req.matches(Version::new(1, 2, 2)), lower, "{req}");
            assert_eq!(req.matches(v), same, "{req}");
            assert_eq!(req.matches(Version::new(1, 3, 0)), higher, "{req}");
        }
    }

    #[test]
    fn parse_info() {
        let info = ModInfo::parse(
            r#"{"name":"flib","version":"0.17.2","title":"Factorio Library","author":"raiguard",
                "factorio_version":"2.1","dependencies":["base >= 2.1.0"],"package":{}}"#,
        )
        .unwrap();
        assert_eq!(info.version, Version::new(0, 17, 2));
        assert_eq!(info.dependencies.len(), 1);
        assert!(info.supports(Version::new(2, 1, 25)));
        assert!(!info.supports(Version::new(2, 0, 72)));

        // 省略したときの決まり
        let info = ModInfo::parse(r#"{"name":"old","version":"1.0.0"}"#).unwrap();
        assert_eq!(info.title, "old");
        assert_eq!(info.factorio_version, Version::new(0, 12, 0));
        assert_eq!(info.dependencies[0].name, "base");
        assert!(ModInfo::parse(r#"{"name":"x"}"#).is_err());
    }
}
