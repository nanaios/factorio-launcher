//! ランチャーを使わずに起動した Factorio のデータフォルダ（既定は `%APPDATA%\Factorio`）。
//!
//! 標準プロファイル（[`crate::profile::STANDARD_ID`]）は、このフォルダをそのまま使う。
//! それ以外のプロファイルの処理（取り込み・設定やログイン情報の引き継ぎ）では**読み取る**だけで、書き込みはしない。

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use crate::{FactorioInstall, Result, SaveFile, ini::Ini, launch, saves};

/// 既存の Factorio のデータフォルダの場所を上書きする環境変数。
/// 開発中は `dev-data/main/` に向けて、標準プロファイルの操作で本物のデータを書き換えないようにする。
pub const MAIN_DIR_ENV: &str = "FACTORIO_LAUNCHER_MAIN_DIR";

/// 既存の Factorio のデータフォルダ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MainData {
    dir: PathBuf,
    overridden: bool,
}

impl MainData {
    /// 引数なしで起動した Factorio が使うフォルダ。一度も起動していなければ、まだないことがある。
    /// 環境変数 [`MAIN_DIR_ENV`] があればそれを使う。
    pub fn locate(install: Option<&FactorioInstall>) -> Option<Self> {
        Self::locate_from(std::env::var_os(MAIN_DIR_ENV), || {
            install
                .and_then(|i| portable_write_dir(&i.root))
                .or_else(default_write_dir)
        })
    }

    fn locate_from(
        env_value: Option<OsString>,
        default: impl FnOnce() -> Option<PathBuf>,
    ) -> Option<Self> {
        match env_value.filter(|v| !v.is_empty()) {
            Some(value) => Some(Self {
                dir: value.into(),
                overridden: true,
            }),
            None => default().map(Self::at),
        }
    }

    /// 指定したフォルダを既存のデータとして使う。
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            overridden: false,
        }
    }

    #[cfg(test)]
    pub(crate) fn overridden_at(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            overridden: true,
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// フォルダがあるか。なければ、取り込むものもない。
    pub fn exists(&self) -> bool {
        self.dir.is_dir()
    }

    /// 環境変数で場所を変えているか。このときは `--config` を渡さないと、Factorio は本来の場所を使う。
    pub fn is_overridden(&self) -> bool {
        self.overridden
    }

    pub fn mods_dir(&self) -> PathBuf {
        self.dir.join("mods")
    }

    pub fn saves_dir(&self) -> PathBuf {
        self.dir.join("saves")
    }

    pub fn config_file(&self) -> PathBuf {
        self.dir.join("config").join("config.ini")
    }

    /// セーブを新しい順に並べる。
    pub fn saves(&self) -> Result<Vec<SaveFile>> {
        saves::list_saves(&self.saves_dir())
    }

    /// ランチャーの外で Factorio が動いているか。
    pub fn is_running(&self) -> bool {
        launch::is_locked(&self.dir)
    }
}

/// zip 版のように、インストール先にデータを書く設定になっていればそのフォルダ。
///
/// `config-path.cfg` の `use-system-read-write-data-directories=false` がその印。
fn portable_write_dir(root: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(root.join("config-path.cfg")).ok()?;
    // セクションのない ini なので、仮の見出しを付けて読む
    let ini = Ini::parse(&format!("[cfg]\n{text}"));
    (ini.get("cfg", "use-system-read-write-data-directories") == Some("false"))
        .then(|| root.to_owned())
}

fn default_write_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    return Some(dirs::data_dir()?.join("Factorio"));
    #[cfg(target_os = "macos")]
    return Some(dirs::data_dir()?.join("factorio"));
    #[cfg(not(any(windows, target_os = "macos")))]
    return Some(dirs::home_dir()?.join(".factorio"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn env_value_overrides_default() {
        let default = || Some(PathBuf::from("C:/Users/a/AppData/Roaming/Factorio"));
        let main = MainData::locate_from(Some("D:/dev/main".into()), default).unwrap();
        assert_eq!(main.dir(), Path::new("D:/dev/main"));
        assert!(main.is_overridden());
        for empty in [None, Some(OsString::new())] {
            let main = MainData::locate_from(empty, default).unwrap();
            assert_eq!(Some(main.dir().to_owned()), default());
            assert!(!main.is_overridden());
        }
    }

    #[test]
    fn portable_install_writes_into_root() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(portable_write_dir(tmp.path()), None);
        let cfg = tmp.path().join("config-path.cfg");
        fs::write(
            &cfg,
            "config-path=__PATH__executable__/../../config\nuse-system-read-write-data-directories=false\n",
        )
        .unwrap();
        assert_eq!(
            portable_write_dir(tmp.path()),
            Some(tmp.path().to_path_buf())
        );
        fs::write(&cfg, "use-system-read-write-data-directories=true\n").unwrap();
        assert_eq!(portable_write_dir(tmp.path()), None);
    }
}
