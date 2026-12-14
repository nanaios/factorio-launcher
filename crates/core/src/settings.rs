//! ランチャー全体の設定（`launcher.toml`）。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Error, Result, error::IoResultExt, fs_util};

/// `launcher.toml` の中身。項目が増えても古いファイルを読めるよう、足りない項目は既定値で埋める。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 手動で指定した `factorio.exe`。`None` なら自動検出の結果を使う。
    pub factorio_exe: Option<PathBuf>,

    /// 起動したとき（常駐しているなら、その後もときどき）に、ランチャーの新しいバージョンがないか確かめる。
    pub check_updates: bool,

    /// ウィンドウを閉じても終わらずに、トレイに常駐する。
    pub resident: bool,

    /// 常駐していることを、もう知らせたか。初めてウィンドウを閉じたときにだけ知らせる。
    pub told_resident: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            factorio_exe: None,
            check_updates: true,
            resident: true,
            told_resident: false,
        }
    }
}

impl Settings {
    /// ファイルがなければ既定値を返す。
    pub fn load(path: &Path) -> Result<Self> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e).at(path),
        };
        toml::from_str(&text).map_err(|e| Error::Parse {
            path: path.to_owned(),
            message: e.message().to_owned(),
        })
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let text = toml::to_string_pretty(self).map_err(|e| Error::Parse {
            path: path.to_owned(),
            message: e.to_string(),
        })?;
        fs_util::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_gives_default() {
        let tmp = tempfile::tempdir().unwrap();
        let settings = Settings::load(&tmp.path().join("launcher.toml")).unwrap();
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("launcher.toml");
        let settings = Settings {
            factorio_exe: Some(PathBuf::from(r"D:\Games\Factorio\bin\x64\factorio.exe")),
            check_updates: false,
            resident: false,
            told_resident: true,
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path).unwrap(), settings);
    }

    #[test]
    fn unknown_and_missing_keys_are_tolerated() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("launcher.toml");
        // `last_profile` は前のバージョンが書いていたもの
        std::fs::write(&path, "last_profile = \"a\"\nfuture_option = 1\n").unwrap();
        let settings = Settings::load(&path).unwrap();
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn broken_file_is_a_parse_error() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("launcher.toml");
        std::fs::write(&path, "check_updates = ").unwrap();
        assert!(matches!(Settings::load(&path), Err(Error::Parse { .. })));
    }
}
