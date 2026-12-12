//! ファイル操作の小物。

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

use crate::{Result, error::IoResultExt};

/// 一時ファイルに書いてから置き換える。書き込み途中で落ちても元のファイルが壊れない。
pub(crate) fn write_atomic(path: &Path, contents: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).at(parent)?;
    }
    let mut tmp_name = path.file_name().unwrap_or_default().to_owned();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    fs::write(&tmp, contents).at(&tmp)?;
    fs::rename(&tmp, path).at(path)
}

/// フォルダを中身ごとコピーする。`skip` が `true` を返した名前（直下のみ）は飛ばす。
/// ファイル 1 つのコピーは `copy` で行う（[`copy_file`] か、ハードリンクを使うもの）。
pub(crate) fn copy_dir_all(
    from: &Path,
    to: &Path,
    skip: &dyn Fn(&str) -> bool,
    copy: &dyn Fn(&Path, &Path) -> Result<()>,
) -> Result<()> {
    fs::create_dir_all(to).at(to)?;
    for entry in fs::read_dir(from).at(from)? {
        let entry = entry.at(from)?;
        let name = entry.file_name();
        if skip(&name.to_string_lossy()) {
            continue;
        }
        let src = entry.path();
        let dst = to.join(&name);
        let file_type = entry.file_type().at(&src)?;
        if file_type.is_dir() {
            copy_dir_all(&src, &dst, &|_| false, copy)?;
        } else if file_type.is_file() {
            copy(&src, &dst)?;
        }
        // シンボリックリンクなどはコピーしない（ランチャーは作らない）
    }
    Ok(())
}

/// ファイルをコピーし、更新日時もそろえる（セーブの並び順や新旧の判定に使うため）。
pub(crate) fn copy_file(from: &Path, to: &Path) -> Result<()> {
    fs::copy(from, to).at(from)?;
    // Windows の fs::copy は更新日時を引き継ぐが、ほかの OS では引き継がない
    if let Ok(modified) = fs::metadata(from).and_then(|m| m.modified())
        && let Ok(file) = File::options().write(true).open(to)
    {
        let _ = file.set_modified(modified);
    }
    Ok(())
}

/// ハードリンクを張る。別ドライブなどで張れないときはコピーする。
/// `to` がすでにあれば置き換える。中身を書き換えないファイル（Mod の zip）にだけ使う。
pub(crate) fn link_or_copy(from: &Path, to: &Path) -> Result<()> {
    if from == to {
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).at(parent)?;
    }
    remove_file_if_exists(to)?;
    if fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    copy_file(from, to)
}

/// ファイルを消す。なければ何もしない。
pub(crate) fn remove_file_if_exists(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).at(path),
        _ => Ok(()),
    }
}

/// フォルダの外を指さない、ただのファイル名か。Mod Portal などから来た名前を使う前に確かめる。
pub(crate) fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\0'])
}

/// `dir` の中で、まだ使われていない `<stem>.<ext>` を選ぶ。あれば ` (2)` ` (3)` を付ける。
pub(crate) fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2u32..)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_atomic_replaces_contents() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sub").join("a.toml");
        write_atomic(&path, b"one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "two");
        assert!(!tmp.path().join("sub").join("a.toml.tmp").exists());
    }

    #[test]
    fn copy_dir_all_copies_nested_and_skips() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        fs::create_dir_all(src.join("saves")).unwrap();
        fs::write(src.join("saves").join("a.zip"), b"save").unwrap();
        fs::write(src.join("skip.me"), b"x").unwrap();

        let dst = tmp.path().join("dst");
        copy_dir_all(&src, &dst, &|name| name == "skip.me", &copy_file).unwrap();

        assert_eq!(fs::read(dst.join("saves").join("a.zip")).unwrap(), b"save");
        assert!(!dst.join("skip.me").exists());
    }

    #[test]
    fn link_or_copy_replaces_and_keeps_source() {
        let tmp = tempfile::tempdir().unwrap();
        let [a, b] = ["a.zip", "b.zip"].map(|n| tmp.path().join(n));
        fs::write(&a, b"mod").unwrap();
        fs::write(&b, b"old").unwrap();
        link_or_copy(&a, &b).unwrap();
        assert_eq!(fs::read(&b).unwrap(), b"mod");
        // 片方を消しても、もう片方は残る
        fs::remove_file(&b).unwrap();
        assert_eq!(fs::read(&a).unwrap(), b"mod");
        link_or_copy(&a, &a).unwrap();
        assert!(a.exists());
    }

    #[test]
    fn file_names_cannot_escape_the_folder() {
        assert!(is_plain_file_name("Krastorio2_2.1.4.zip"));
        assert!(is_plain_file_name("Power Armor MK3_0.5.0.zip"));
        for bad in ["", "..", "../a.zip", r"a\b.zip", "C:a.zip", "a/b"] {
            assert!(!is_plain_file_name(bad), "{bad}");
        }
    }

    #[test]
    fn unique_path_adds_numbers() {
        let tmp = tempfile::tempdir().unwrap();
        for expected in ["a.zip", "a (2).zip", "a (3).zip"] {
            let path = unique_path(tmp.path(), "a", "zip");
            assert_eq!(path.file_name().unwrap(), expected);
            fs::write(path, b"").unwrap();
        }
    }
}
