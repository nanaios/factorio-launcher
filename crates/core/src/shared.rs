//! プロファイルの間で共有するファイル（ログイン情報とブループリント）。
//!
//! Factorio はこれらを write-data の直下に書くので、プロファイルごとに分けたままだと
//! ログインもブループリントもプロファイルごとになってしまう。そこで `shared/` に最新のものを置き、
//! 起動の前にプロファイルへ配り、終了の後に集める。既存の `%APPDATA%\Factorio` からは読み取るだけで、
//! 書き戻さない（標準プロファイルはそのフォルダをそのまま使うので、ここでの処理をしない）。
//!
//! Steam 版で Steam Cloud が有効なときは、Factorio が自分で Steam Cloud に保存して共有する。
//! そのときプロファイルのフォルダには書かれないので、ここでの処理は何もしない。

use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use crate::{DataDir, MainData, Result, error::IoResultExt, factorio, fs_util};

/// ログイン情報（Mod Portal のトークン）とゲーム全体の記録。
pub(crate) const PLAYER_DATA: &str = "player-data.json";
/// 「マイブループリント」。
const BLUEPRINTS: &str = "blueprint-storage-2.dat";

/// 共有するファイルの名前。
fn names(share_blueprints: bool) -> &'static [&'static str] {
    if share_blueprints {
        &[PLAYER_DATA, BLUEPRINTS]
    } else {
        &[PLAYER_DATA]
    }
}

/// プロファイルの新しいファイルを `shared/` に集める。
pub(crate) fn collect(profile: &Path, shared: &Path, share_blueprints: bool) -> Result<()> {
    for name in names(share_blueprints) {
        copy_if_newer(&profile.join(name), &shared.join(name))?;
    }
    Ok(())
}

/// `shared/` と既存の Factorio のうち新しいほうを、プロファイルに配る。
pub(crate) fn distribute(
    profile: &Path,
    shared: &Path,
    main: Option<&Path>,
    share_blueprints: bool,
) -> Result<()> {
    for name in names(share_blueprints) {
        let mut sources: Vec<PathBuf> = vec![shared.join(name)];
        sources.extend(main.map(|m| m.join(name)));
        if let Some(newest) = newest(&sources) {
            copy_if_newer(&newest, &profile.join(name))?;
        }
    }
    Ok(())
}

/// ログイン情報などを読める `player-data.json` の候補。
pub(crate) fn player_data_files(data_dir: &DataDir, main: Option<&MainData>) -> Vec<PathBuf> {
    let mut files = vec![data_dir.shared_dir().join(PLAYER_DATA)];
    files.extend(main.map(|m| m.dir().join(PLAYER_DATA)));
    files.extend(factorio::steam_cloud_player_data());
    files
}

/// 更新日時の新しい順に並べる。ないファイルは最後になる。
pub(crate) fn sort_newest_first(files: &mut [PathBuf]) {
    files.sort_by_cached_key(|path| std::cmp::Reverse(modified(path)));
}

/// 更新日時がいちばん新しいもの。
pub(crate) fn newest(paths: &[PathBuf]) -> Option<PathBuf> {
    paths
        .iter()
        .filter_map(|p| Some((modified(p)?, p)))
        .max_by_key(|(time, _)| *time)
        .map(|(_, p)| p.clone())
}

fn modified(path: &Path) -> Option<SystemTime> {
    let metadata = fs::metadata(path).ok()?;
    metadata.is_file().then(|| metadata.modified().ok())?
}

fn copy_if_newer(from: &Path, to: &Path) -> Result<()> {
    let Some(from_time) = modified(from) else {
        return Ok(());
    };
    if modified(to).is_some_and(|to_time| to_time >= from_time) {
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).at(parent)?;
    }
    fs_util::copy_file(from, to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn write_at(path: &Path, text: &str, age_secs: u64) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
        let time = SystemTime::now() - Duration::from_secs(age_secs);
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(time)
            .unwrap();
    }

    #[test]
    fn distributes_newest_and_keeps_newer_profile_file() {
        let tmp = tempfile::tempdir().unwrap();
        let [profile, shared, main] = ["p", "s", "m"].map(|d| tmp.path().join(d));
        fs::create_dir_all(&profile).unwrap();
        write_at(&main.join(PLAYER_DATA), "main", 100);
        write_at(&shared.join(PLAYER_DATA), "shared", 50);
        write_at(&main.join(BLUEPRINTS), "bp", 100);

        distribute(&profile, &shared, Some(&main), true).unwrap();
        assert_eq!(
            fs::read_to_string(profile.join(PLAYER_DATA)).unwrap(),
            "shared"
        );
        assert_eq!(fs::read_to_string(profile.join(BLUEPRINTS)).unwrap(), "bp");

        // プロファイルのほうが新しければ上書きしない
        write_at(&profile.join(PLAYER_DATA), "profile", 10);
        distribute(&profile, &shared, Some(&main), true).unwrap();
        assert_eq!(
            fs::read_to_string(profile.join(PLAYER_DATA)).unwrap(),
            "profile"
        );

        // 集めると shared が新しくなり、既存の Factorio は変わらない
        collect(&profile, &shared, true).unwrap();
        assert_eq!(
            fs::read_to_string(shared.join(PLAYER_DATA)).unwrap(),
            "profile"
        );
        assert_eq!(fs::read_to_string(main.join(PLAYER_DATA)).unwrap(), "main");
    }

    #[test]
    fn blueprints_can_be_kept_separate() {
        let tmp = tempfile::tempdir().unwrap();
        let [profile, shared] = ["p", "s"].map(|d| tmp.path().join(d));
        fs::create_dir_all(&profile).unwrap();
        write_at(&shared.join(BLUEPRINTS), "bp", 100);
        distribute(&profile, &shared, None, false).unwrap();
        assert!(!profile.join(BLUEPRINTS).exists());
        write_at(&profile.join(BLUEPRINTS), "own", 10);
        collect(&profile, &shared, false).unwrap();
        assert_eq!(fs::read_to_string(shared.join(BLUEPRINTS)).unwrap(), "bp");
    }
}
