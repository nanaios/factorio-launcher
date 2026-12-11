//! ファイル操作の小物。

use std::{fs, path::Path};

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
pub(crate) fn copy_dir_all(from: &Path, to: &Path, skip: &dyn Fn(&str) -> bool) -> Result<()> {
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
            copy_dir_all(&src, &dst, &|_| false)?;
        } else if file_type.is_file() {
            fs::copy(&src, &dst).at(&src)?;
        }
        // シンボリックリンクなどはコピーしない（ランチャーは作らない）
    }
    Ok(())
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
        copy_dir_all(&src, &dst, &|name| name == "skip.me").unwrap();

        assert_eq!(fs::read(dst.join("saves").join("a.zip")).unwrap(), b"save");
        assert!(!dst.join("skip.me").exists());
    }
}
