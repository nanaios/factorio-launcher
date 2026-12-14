//! 既存の Factorio のデータ（[`MainData`]）を、プロファイルに取り込む。
//!
//! 取り込み元は読み取るだけで変えない。Mod の zip はハードリンクにするので、ほとんど時間も容量も使わない。

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

use crate::{
    Error, MainData, Profile, Result,
    error::IoResultExt,
    fs_util,
    mods::{ModCache, list, settings},
    saves,
};

/// 取り込むもの。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportOptions {
    /// Mod と、その有効/無効・Mod 設定
    pub mods: bool,
    /// セーブのパス
    pub saves: Vec<PathBuf>,
}

/// 取り込む。`progress` には（済んだ数, 全体の数）を渡す。
///
/// 同じ名前のセーブがあれば ` (2)` を付けて並べる。読めない zip は飛ばし、その説明を返す。
pub fn import(
    main: &MainData,
    profile: &Profile,
    cache: &ModCache,
    options: &ImportOptions,
    progress: &dyn Fn(usize, usize),
    cancel: &AtomicBool,
) -> Result<Vec<String>> {
    let mod_files = if options.mods {
        let dir = main.mods_dir();
        match fs::read_dir(&dir) {
            Ok(entries) => entries
                .map(|e| Ok(e.at(&dir)?.path()))
                .collect::<Result<Vec<_>>>()?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e).at(dir),
        }
    } else {
        Vec::new()
    };

    let count = mod_files.len() + options.saves.len();
    let mut skipped = Vec::new();
    let mut done = 0;
    let mut step = || {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        progress(done, count);
        done += 1;
        Ok(())
    };

    let mods_dir = profile.mods_dir();
    fs::create_dir_all(&mods_dir).at(&mods_dir)?;
    for path in &mod_files {
        step()?;
        let name = path.file_name().unwrap_or_default();
        let dest = mods_dir.join(name);
        let is_zip = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
        if path.is_dir() {
            // 展開したまま置いてある Mod。書き換えることがあるので、リンクではなくコピーする
            if path.join("info.json").is_file() {
                fs_util::copy_dir_all(path, &dest, &|_| false, &fs_util::copy_file)?;
            }
        } else if is_zip {
            match cache.add(path) {
                Ok(cached) => fs_util::link_or_copy(&cached.path, &dest)?,
                Err(e @ Error::InvalidMod { .. }) => skipped.push(e.to_string()),
                Err(e) => return Err(e),
            }
        } else if name == list::FILE_NAME || name == settings::FILE_NAME {
            fs_util::copy_file(path, &dest)?;
        }
    }
    for path in &options.saves {
        step()?;
        saves::copy_into(path, &profile.saves_dir())?;
    }
    progress(count, count);
    Ok(skipped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ProfileStore,
        mods::{ProfileMods, cache::test_util::write_mod},
    };

    #[test]
    fn imports_mods_settings_and_selected_saves() {
        let tmp = tempfile::tempdir().unwrap();
        let main = MainData::at(tmp.path().join("main"));
        let mods = main.mods_dir();
        write_mod(&mods.join("flib_0.17.2.zip"), "flib", "0.17.2", "2.1", &[]);
        fs::write(mods.join("broken.zip"), b"x").unwrap();
        fs::write(
            mods.join("mod-list.json"),
            r#"{"mods":[{"name":"base","enabled":true},{"name":"flib","enabled":false}]}"#,
        )
        .unwrap();
        fs::write(mods.join("mod-settings.dat"), b"settings").unwrap();
        fs::create_dir_all(mods.join("dev_1.0.0")).unwrap();
        fs::write(
            mods.join("dev_1.0.0").join("info.json"),
            r#"{"name":"dev","version":"1.0.0"}"#,
        )
        .unwrap();
        fs::create_dir_all(main.saves_dir()).unwrap();
        for name in ["a.zip", "b.zip"] {
            fs::write(main.saves_dir().join(name), name).unwrap();
        }

        let store = ProfileStore::new(tmp.path().join("profiles"));
        let profile = store.create("Main").unwrap();
        let cache = ModCache::new(tmp.path().join("cache"));
        let options = ImportOptions {
            mods: true,
            saves: vec![main.saves_dir().join("a.zip")],
        };
        let cancel = AtomicBool::new(false);
        let skipped = import(&main, &profile, &cache, &options, &|_, _| {}, &cancel).unwrap();
        assert_eq!(skipped.len(), 1);

        let loaded = ProfileMods::load(&profile, None).unwrap();
        assert_eq!(loaded.mods().len(), 2);
        assert!(!loaded.is_enabled("flib"), "有効/無効も引き継ぐ");
        assert_eq!(
            fs::read(profile.mods_dir().join("mod-settings.dat")).unwrap(),
            b"settings"
        );
        let saves = profile.saves().unwrap();
        assert_eq!(saves.len(), 1);
        assert_eq!(saves[0].name, "a");

        // 取り込み元は変わらない
        assert_eq!(fs::read_dir(&mods).unwrap().count(), 5);

        cancel.store(true, Ordering::Relaxed);
        assert!(matches!(
            import(&main, &profile, &cache, &options, &|_, _| {}, &cancel),
            Err(Error::Cancelled)
        ));
    }
}
