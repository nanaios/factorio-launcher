//! ランチャーのデータフォルダ（`%APPDATA%\factorio-launcher`）の配置。

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use crate::{Error, Result, error::IoResultExt};

/// データフォルダの場所を上書きする環境変数。開発中は `dev-data/` に向けて本物のデータを触らない。
pub const DATA_DIR_ENV: &str = "FACTORIO_LAUNCHER_DATA_DIR";

/// 既定のデータフォルダ名（`%APPDATA%` の下に作る）。
const DATA_DIR_NAME: &str = "factorio-launcher";

/// ランチャーのデータフォルダ。
///
/// ```text
/// <root>\
///   launcher.toml
///   cache\mods\
///   cache\portal\
///   shared\
///   profiles\<id>\
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataDir {
    root: PathBuf,
    overridden: bool,
}

impl DataDir {
    /// 環境変数 [`DATA_DIR_ENV`] があればそれを、なければ `%APPDATA%\factorio-launcher` を使う。
    pub fn resolve() -> Result<Self> {
        Self::resolve_from(std::env::var_os(DATA_DIR_ENV), dirs::data_dir())
    }

    fn resolve_from(env_value: Option<OsString>, data_dir: Option<PathBuf>) -> Result<Self> {
        if let Some(value) = env_value.filter(|v| !v.is_empty()) {
            return Ok(Self {
                root: PathBuf::from(value),
                overridden: true,
            });
        }
        let root = data_dir.ok_or(Error::NoDataDir)?.join(DATA_DIR_NAME);
        Ok(Self {
            root,
            overridden: false,
        })
    }

    /// 指定したフォルダをデータフォルダとして使う（テスト用）。
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            overridden: true,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 環境変数などで既定の場所から変えられているか。
    pub fn is_overridden(&self) -> bool {
        self.overridden
    }

    /// ランチャー全体の設定ファイル。
    pub fn settings_file(&self) -> PathBuf {
        self.root.join("launcher.toml")
    }

    /// プロファイルを並べるフォルダ。
    pub fn profiles_dir(&self) -> PathBuf {
        self.root.join("profiles")
    }

    /// Mod の zip を共有で置くフォルダ。
    pub fn mod_cache_dir(&self) -> PathBuf {
        self.root.join("cache").join("mods")
    }

    /// プロファイルの間で共有するファイル（ログイン情報・ブループリント）を置くフォルダ。
    pub fn shared_dir(&self) -> PathBuf {
        self.root.join("shared")
    }

    /// Mod Portal の一覧のキャッシュを置くフォルダ。
    pub fn portal_cache_dir(&self) -> PathBuf {
        self.root.join("cache").join("portal")
    }

    /// Windows の通知に出すアイコン。通知を出すたびに Windows がここから読む。
    pub fn notice_icon_file(&self) -> PathBuf {
        self.root.join("cache").join("notice-icon.png")
    }

    /// 必要なフォルダを作る。
    pub fn ensure(&self) -> Result<()> {
        for dir in [self.profiles_dir(), self.mod_cache_dir()] {
            std::fs::create_dir_all(&dir).at(&dir)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_value_overrides_default() {
        let dir = DataDir::resolve_from(
            Some(OsString::from("D:/dev-data")),
            Some(PathBuf::from("C:/Users/a/AppData/Roaming")),
        )
        .unwrap();
        assert_eq!(dir.root(), Path::new("D:/dev-data"));
        assert!(dir.is_overridden());
    }

    #[test]
    fn empty_env_value_is_ignored() {
        let dir = DataDir::resolve_from(
            Some(OsString::new()),
            Some(PathBuf::from("C:/Users/a/AppData/Roaming")),
        )
        .unwrap();
        assert_eq!(
            dir.root(),
            Path::new("C:/Users/a/AppData/Roaming").join(DATA_DIR_NAME)
        );
        assert!(!dir.is_overridden());
    }

    #[test]
    fn no_data_dir_is_an_error() {
        assert!(matches!(
            DataDir::resolve_from(None, None),
            Err(Error::NoDataDir)
        ));
    }

    #[test]
    fn ensure_creates_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = DataDir::at(tmp.path().join("data"));
        dir.ensure().unwrap();
        assert!(dir.profiles_dir().is_dir());
        assert!(dir.mod_cache_dir().is_dir());
    }
}
