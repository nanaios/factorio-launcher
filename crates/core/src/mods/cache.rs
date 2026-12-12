//! ランチャー全体で共有する Mod の zip 置き場（`cache/mods/`）。
//!
//! プロファイルの `mods/` にはここからハードリンクを張るので、同じ Mod を何個のプロファイルで使っても
//! 容量は 1 つぶんで済む。

use std::{
    collections::HashSet,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use super::ModInfo;
use crate::{Error, Result, Version, error::IoResultExt, fs_util};

/// ダウンロードの途中のファイルに付ける拡張子。
pub(crate) const PART_EXTENSION: &str = "part";

/// キャッシュに入っている Mod。
#[derive(Clone, Debug)]
pub struct CachedMod {
    pub info: Arc<ModInfo>,
    pub path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct ModCache {
    dir: PathBuf,
}

/// キャッシュの大きさと、どのプロファイルでも使っていないファイル。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheUsage {
    pub files: usize,
    pub bytes: u64,
    pub unused: Vec<PathBuf>,
    pub unused_bytes: u64,
}

impl ModCache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// 手元の zip をキャッシュに入れる。同じ名前とバージョンのものがあれば、大きさが違うときだけ置き換える。
    pub fn add(&self, zip: &Path) -> Result<CachedMod> {
        let info = ModInfo::from_zip(zip)?;
        let path = self.dir.join(file_name(&info.name, info.version)?);
        let size = |p: &Path| fs::metadata(p).ok().map(|m| m.len());
        if size(&path) != size(zip) {
            fs_util::link_or_copy(zip, &path)?;
        }
        Ok(CachedMod { info, path })
    }

    /// 入っていれば読んで返す。壊れていて読めないものは、ないものとして扱う。
    pub fn find(&self, name: &str, version: Version) -> Option<CachedMod> {
        let path = self.dir.join(file_name(name, version).ok()?);
        if !path.is_file() {
            return None;
        }
        let info = ModInfo::from_zip(&path).ok()?;
        Some(CachedMod { info, path })
    }

    /// キャッシュの大きさと、どのプロファイルも使っていない zip を調べる。
    ///
    /// `mods_dirs` は全プロファイルの `mods/`。ハードリンクかどうかは見ず、ファイル名で突き合わせる。
    pub fn usage<'a>(&self, mods_dirs: impl IntoIterator<Item = &'a Path>) -> Result<CacheUsage> {
        let mut used: HashSet<OsString> = HashSet::new();
        for dir in mods_dirs {
            if let Ok(entries) = fs::read_dir(dir) {
                used.extend(entries.flatten().map(|e| e.file_name()));
            }
        }
        let mut usage = CacheUsage::default();
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(usage),
            Err(e) => return Err(e).at(&self.dir),
        };
        for entry in entries.flatten() {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if !metadata.is_file() {
                continue;
            }
            usage.files += 1;
            usage.bytes += metadata.len();
            if !used.contains(&entry.file_name()) {
                usage.unused.push(entry.path());
                usage.unused_bytes += metadata.len();
            }
        }
        Ok(usage)
    }

    /// [`ModCache::usage`] で見つけた、使っていないファイルを消す。
    pub fn remove_unused(&self, usage: &CacheUsage) -> Result<()> {
        for path in &usage.unused {
            if path.parent() == Some(self.dir.as_path()) {
                fs_util::remove_file_if_exists(path)?;
            }
        }
        Ok(())
    }
}

/// Factorio が求める zip の名前（`<名前>_<バージョン>.zip`）。
pub(crate) fn file_name(name: &str, version: Version) -> Result<String> {
    let file = format!("{name}_{version}.zip");
    if fs_util::is_plain_file_name(&file) {
        Ok(file)
    } else {
        Err(Error::InvalidFileName(file))
    }
}

#[cfg(test)]
pub(crate) mod test_util {
    use std::{fs::File, io::Write as _, path::Path};

    use zip::write::SimpleFileOptions;

    /// テスト用の Mod の zip を作る。
    pub fn write_mod(
        path: &Path,
        name: &str,
        version: &str,
        factorio: &str,
        dependencies: &[&str],
    ) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        // 奥のフォルダの info.json を間違えて読まないことも確かめる
        zip.start_file("folder/sub/info.json", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"{}").unwrap();
        zip.start_file("folder/info.json", SimpleFileOptions::default())
            .unwrap();
        let info = serde_json::json!({
            "name": name, "version": version, "title": format!("{name} の題名"),
            "author": "tester", "factorio_version": factorio, "dependencies": dependencies,
        });
        zip.write_all(info.to_string().as_bytes()).unwrap();
        zip.finish().unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::{test_util::write_mod, *};

    #[test]
    fn add_renames_and_finds() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = ModCache::new(tmp.path().join("cache"));
        let zip = tmp.path().join("ダウンロード (1).zip");
        write_mod(&zip, "flib", "0.17.2", "2.1", &["base"]);

        let cached = cache.add(&zip).unwrap();
        assert_eq!(cached.info.name, "flib");
        assert_eq!(cached.path, cache.dir().join("flib_0.17.2.zip"));
        assert!(zip.exists(), "元の zip は動かさない");
        let found = cache.find("flib", Version::new(0, 17, 2)).unwrap();
        assert_eq!(found.path, cached.path);
        assert!(cache.find("flib", Version::new(0, 1, 0)).is_none());
        assert!(cache.find("../flib", Version::new(0, 17, 2)).is_none());
        // 2 回目も同じ
        assert_eq!(cache.add(&zip).unwrap().path, cached.path);
    }

    #[test]
    fn rejects_other_files() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = ModCache::new(tmp.path().join("cache"));
        let not_zip = tmp.path().join("a.zip");
        fs::write(&not_zip, b"hello").unwrap();
        assert!(matches!(cache.add(&not_zip), Err(Error::InvalidMod { .. })));

        let evil = tmp.path().join("evil.zip");
        write_mod(&evil, "../evil", "1.0.0", "2.1", &[]);
        assert!(matches!(cache.add(&evil), Err(Error::InvalidFileName(_))));
    }

    #[test]
    fn unused_files_are_found_by_name() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = ModCache::new(tmp.path().join("cache"));
        let mods = tmp.path().join("mods");
        for name in ["a", "b"] {
            let zip = tmp.path().join(format!("{name}.zip"));
            write_mod(&zip, name, "1.0.0", "2.1", &[]);
            cache.add(&zip).unwrap();
        }
        fs::create_dir_all(&mods).unwrap();
        fs::write(mods.join("a_1.0.0.zip"), b"").unwrap();
        let usage = cache.usage([mods.as_path()]).unwrap();
        assert_eq!(usage.files, 2);
        assert_eq!(usage.unused, [cache.dir().join("b_1.0.0.zip")]);
        cache.remove_unused(&usage).unwrap();
        assert_eq!(cache.usage([mods.as_path()]).unwrap().files, 1);
    }
}
