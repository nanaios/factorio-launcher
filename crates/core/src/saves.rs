//! セーブファイルの一覧・サムネイル・バックアップ・コピー・削除。

use std::{
    fs::{self, File},
    io::Read as _,
    path::{Path, PathBuf},
};

use jiff::{Timestamp, tz::TimeZone};

use crate::{Error, Profile, Result, error::IoResultExt, fs_util, os};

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

impl SaveFile {
    /// 一定の間隔で上書きされるオートセーブか。
    pub fn is_autosave(&self) -> bool {
        self.name.starts_with("_autosave")
    }
}

/// セーブの中の `preview.jpg`（保存したときの画面）。画面なしで作ったセーブなどにはない。
pub fn preview(save: &Path) -> Result<Option<Vec<u8>>> {
    read_entry(save, "preview.jpg", None)
}

/// セーブの zip の `<セーブ名>/<name>` を読む。`limit` があれば先頭だけ読む。
pub(crate) fn read_entry(save: &Path, name: &str, limit: Option<u64>) -> Result<Option<Vec<u8>>> {
    let parse_error = |e: zip::result::ZipError| Error::Parse {
        path: save.to_owned(),
        message: e.to_string(),
    };
    let file = File::open(save).at(save)?;
    let mut zip = zip::ZipArchive::new(file).map_err(parse_error)?;
    let index = zip.file_names_raw().position(|entry| {
        entry
            .strip_suffix(name.as_bytes())
            .and_then(|folder| folder.strip_suffix(b"/"))
            .is_some_and(|folder| !folder.contains(&b'/'))
    });
    let Some(index) = index else {
        return Ok(None);
    };
    let entry = zip.by_index(index).map_err(parse_error)?;
    let mut bytes = Vec::new();
    entry
        .take(limit.unwrap_or(u64::MAX))
        .read_to_end(&mut bytes)
        .at(save)?;
    Ok(Some(bytes))
}

/// セーブを `saves_dir` にコピーする。同じ名前があれば ` (2)` を付ける。コピー先のパスを返す。
pub fn copy_into(save: &Path, saves_dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(saves_dir).at(saves_dir)?;
    let stem = save.file_stem().unwrap_or_default().to_string_lossy();
    let dest = fs_util::unique_path(saves_dir, &stem, "zip");
    fs_util::copy_file(save, &dest)?;
    Ok(dest)
}

/// プロファイルの `backups/` に、日時を付けた名前でコピーする。
pub fn back_up(profile: &Profile, save: &SaveFile) -> Result<PathBuf> {
    back_up_at(profile, save, Timestamp::now(), TimeZone::system())
}

fn back_up_at(profile: &Profile, save: &SaveFile, now: Timestamp, tz: TimeZone) -> Result<PathBuf> {
    let dir = profile.backups_dir();
    fs::create_dir_all(&dir).at(&dir)?;
    // 「:」はファイル名に使えない
    let time = now.to_zoned_datetime(tz).strftime("%Y-%m-%d %H-%M-%S");
    let dest = fs_util::unique_path(&dir, &format!("{} [{time}]", save.name), "zip");
    fs_util::copy_file(&save.path, &dest)?;
    Ok(dest)
}

/// バックアップを新しい順に並べる。
pub fn list_backups(profile: &Profile) -> Result<Vec<SaveFile>> {
    list_saves(&profile.backups_dir())
}

/// バックアップを `saves/` に戻す。今のセーブは上書きせず、日時の付いた名前のまま並べる。
pub fn restore(profile: &Profile, backup: &SaveFile) -> Result<PathBuf> {
    copy_into(&backup.path, &profile.saves_dir())
}

/// セーブかバックアップをごみ箱に移す。
pub fn delete(save: &SaveFile) -> Result<()> {
    os::move_to_trash(&save.path)
}

/// [`delete`] でごみ箱に移したものを戻す。
pub fn undelete(save: &SaveFile) -> Result<()> {
    os::restore_from_trash(&save.path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ProfileStore, SaveHeader, Version,
        save_header::tests::{compress, header_bytes},
    };
    use std::io::Write as _;
    use zip::write::SimpleFileOptions;

    fn write_save(path: &Path, files: &[(&str, &[u8])]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, bytes) in files {
            zip.start_file(format!("工場/{name}"), SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn reads_preview_and_header() {
        let tmp = tempfile::tempdir().unwrap();
        let save = tmp.path().join("a.zip");
        // level-init.dat はマップを作ったときのままなので、こちらを読んではいけない
        let mut old_header = header_bytes(true, &[("base", [2, 0, 69]), ("flib", [0, 16, 3])]);
        old_header[..6].copy_from_slice(&[2, 0, 0, 0, 69, 0]);
        // 読む上限より大きいセーブ（圧縮しても縮まない中身）でも、先頭だけで読める
        let mut header = header_bytes(true, &[("base", [2, 1, 25]), ("flib", [0, 17, 2])]);
        let mut x = 1_u32;
        header.extend(
            std::iter::repeat_with(|| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 24) as u8
            })
            .take(600 * 1024),
        );
        write_save(
            &save,
            &[
                ("locale/preview.jpg", b"wrong"),
                ("preview.jpg", b"jpeg"),
                ("level-init.dat", &old_header),
                ("level.dat0", &compress(&header)),
            ],
        );
        assert_eq!(preview(&save).unwrap().as_deref(), Some(&b"jpeg"[..]));
        let header = SaveHeader::read(&save).unwrap();
        assert_eq!(header.version, Version::new(2, 1, 25));
        assert_eq!(header.mod_count(), 1);
        assert_eq!(header.mods[1], ("flib".into(), Version::new(0, 17, 2)));

        write_save(&save, &[("level-init.dat", &old_header)]);
        assert_eq!(preview(&save).unwrap(), None);
        assert!(SaveHeader::read(&save).is_err());
        fs::write(&save, b"not a zip").unwrap();
        assert!(preview(&save).is_err());
    }

    #[test]
    fn back_up_and_restore_never_overwrite() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(tmp.path().join("profiles"));
        let profile = store.create("Vanilla").unwrap();
        fs::write(profile.saves_dir().join("base.zip"), b"v1").unwrap();
        let save = profile.saves().unwrap().remove(0);

        let now: Timestamp = "2026-12-12T06:30:05Z".parse().unwrap();
        let tz = TimeZone::get("Asia/Tokyo").unwrap();
        let first = back_up_at(&profile, &save, now, tz.clone()).unwrap();
        let second = back_up_at(&profile, &save, now, tz).unwrap();
        assert_eq!(first.file_name().unwrap(), "base [2026-12-12 15-30-05].zip");
        assert_ne!(first, second);
        assert_eq!(list_backups(&profile).unwrap().len(), 2);

        fs::write(&save.path, b"v2").unwrap();
        let backup = list_backups(&profile)
            .unwrap()
            .into_iter()
            .find(|b| b.path == first)
            .unwrap();
        let restored = restore(&profile, &backup).unwrap();
        assert_eq!(fs::read(restored).unwrap(), b"v1");
        assert_eq!(fs::read(&save.path).unwrap(), b"v2");
        assert_eq!(profile.saves().unwrap().len(), 2);
    }

    #[test]
    fn copy_into_keeps_both() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("a.zip");
        fs::write(&src, b"x").unwrap();
        let saves = tmp.path().join("saves");
        copy_into(&src, &saves).unwrap();
        let second = copy_into(&src, &saves).unwrap();
        assert_eq!(second.file_name().unwrap(), "a (2).zip");
    }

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
