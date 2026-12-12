//! ランチャーを使わずに起動した Factorio のデータフォルダ（既定は `%APPDATA%\Factorio`）。
//!
//! ここから設定・Mod・セーブを**読み取る**だけで、書き込みはしない。

use std::path::{Path, PathBuf};

use crate::{FactorioInstall, Result, SaveFile, ini::Ini, launch, saves};

/// 既存の Factorio のデータフォルダ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MainData {
    dir: PathBuf,
}

impl MainData {
    /// 既存のデータフォルダを探す。見つからなければ `None`。
    pub fn locate(install: Option<&FactorioInstall>) -> Option<Self> {
        let portable = install.and_then(|i| portable_write_dir(&i.root));
        let dir = portable.or_else(default_write_dir)?;
        dir.is_dir().then_some(Self { dir })
    }

    /// 指定したフォルダを既存のデータとして使う。
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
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
