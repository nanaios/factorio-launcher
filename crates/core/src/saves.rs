//! セーブファイルの一覧。

use std::{
    fs,
    path::{Path, PathBuf},
};

use jiff::Timestamp;

use crate::{Result, error::IoResultExt};

/// `saves/` の中のセーブ 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveFile {
    /// 拡張子を除いた名前（Factorio のロード画面と同じ表示）
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<Timestamp>,
}

/// フォルダの中の `*.zip` を新しい順に並べる。フォルダがなければ空。
pub fn list_saves(dir: &Path) -> Result<Vec<SaveFile>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).at(dir),
    };
    let mut saves = Vec::new();
    for entry in entries {
        let entry = entry.at(dir)?;
        let path = entry.path();
        let is_zip = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"));
        let metadata = entry.metadata().at(&path)?;
        if !is_zip || !metadata.is_file() {
            continue;
        }
        saves.push(SaveFile {
            name: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            size: metadata.len(),
            modified: metadata
                .modified()
                .ok()
                .and_then(|t| Timestamp::try_from(t).ok()),
            path,
        });
    }
    saves.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(saves)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_zip_files() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("my-base.zip"), b"12345").unwrap();
        fs::write(tmp.path().join("_autosave1.ZIP"), b"1").unwrap();
        fs::write(tmp.path().join("notes.txt"), b"x").unwrap();
        fs::create_dir(tmp.path().join("folder.zip")).unwrap();

        let saves = list_saves(tmp.path()).unwrap();
        let mut names: Vec<_> = saves.iter().map(|s| s.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["_autosave1", "my-base"]);
        let base = saves.iter().find(|s| s.name == "my-base").unwrap();
        assert_eq!(base.size, 5);
        assert!(base.modified.is_some());
    }

    #[test]
    fn missing_folder_is_empty() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(list_saves(&tmp.path().join("none")).unwrap().is_empty());
    }
}
