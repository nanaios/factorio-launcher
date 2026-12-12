//! [`Plan`] を実行する。
//!
//! 先に zip をすべてキャッシュにそろえ、最後にプロファイルへ入れる。途中で失敗したり中止したりしても、
//! プロファイルは元のまま残る。

use std::sync::atomic::{AtomicBool, Ordering};

use super::{
    ModCache, Plan, PlannedMod, ProfileMods,
    cache::{self, CachedMod},
    plan::Source,
};
use crate::{
    Error, Result, fs_util,
    portal::{self, Credentials, Portal},
};

/// 進み具合。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    /// いま扱っている Mod の題名
    pub title: String,
    /// 何番目か（0 から）
    pub index: usize,
    pub count: usize,
    pub received: u64,
    pub total: Option<u64>,
}

/// 計画の実行に必要なもの。
#[derive(Clone, Copy, Debug)]
pub struct Installer<'a> {
    pub portal: &'a Portal,
    pub cache: &'a ModCache,
    /// ダウンロードするものがなければ、なくてもよい
    pub credentials: Option<&'a Credentials>,
}

impl Installer<'_> {
    pub fn run(
        &self,
        plan: &Plan,
        mods: &mut ProfileMods,
        progress: &dyn Fn(Progress),
        cancel: &AtomicBool,
    ) -> Result<()> {
        let mut ready = Vec::with_capacity(plan.mods.len());
        for (index, planned) in plan.mods.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let report = |received, total| {
                progress(Progress {
                    title: planned.title.clone(),
                    index,
                    count: plan.mods.len(),
                    received,
                    total,
                });
            };
            report(0, None);
            ready.push(self.fetch(planned, &report, cancel)?);
        }

        for cached in &ready {
            mods.add(cached)?;
        }
        for name in &plan.enable {
            mods.set_enabled(name, true)?;
        }
        if let Some(names) = &plan.enable_only {
            mods.enable_only(names)?;
        }
        Ok(())
    }

    /// zip をキャッシュに用意する。
    fn fetch(
        &self,
        planned: &PlannedMod,
        report: &dyn Fn(u64, Option<u64>),
        cancel: &AtomicBool,
    ) -> Result<CachedMod> {
        let release = match &planned.source {
            Source::Local(path) => return self.cache.add(path),
            Source::Portal(release) => release,
        };
        if let Some(cached) = self.cache.find(&planned.name, planned.version) {
            if portal::file_sha1(&cached.path)? == release.sha1 {
                return Ok(cached);
            }
            // 手元で作り直した同じバージョンの zip や壊れた zip。プロファイルにあるのは
            // ハードリンクなので、ここで消しても影響しない
            fs_util::remove_file_if_exists(&cached.path)?;
        }
        let credentials = self.credentials.ok_or(Error::NoCredentials)?;
        let path = self
            .cache
            .dir()
            .join(cache::file_name(&planned.name, planned.version)?);
        self.portal
            .download(release, credentials, &path, report, cancel)?;
        self.cache.add(&path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Version, mods::cache::test_util::write_mod};
    use std::collections::HashSet;

    #[test]
    fn local_plan_is_applied_and_failure_leaves_profile_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = ModCache::new(tmp.path().join("cache"));
        let portal = Portal::new(tmp.path().join("portal"));
        let installer = Installer {
            portal: &portal,
            cache: &cache,
            credentials: None,
        };
        let mut mods = ProfileMods::load_dir(&tmp.path().join("mods"), None).unwrap();
        let zip = tmp.path().join("a.zip");
        write_mod(&zip, "a", "1.0.0", "2.1", &[]);
        let local = PlannedMod {
            name: "a".into(),
            title: "A".into(),
            version: Version::new(1, 0, 0),
            source: Source::Local(zip),
            required_by: None,
            replaces: None,
        };
        let remote = PlannedMod {
            name: "b".into(),
            source: Source::Portal(portal::Release::for_test("b", "1.0.0", "2.1", &[])),
            ..local.clone()
        };

        // ログイン情報がないのでダウンロードできない。先にそろった a もまだ入らない
        let cancel = AtomicBool::new(false);
        let plan = Plan {
            mods: vec![local.clone(), remote],
            ..Plan::default()
        };
        let result = installer.run(&plan, &mut mods, &|_| {}, &cancel);
        assert!(matches!(result, Err(Error::NoCredentials)));
        assert!(mods.mods().is_empty());

        let plan = Plan {
            mods: vec![local],
            enable_only: Some(HashSet::new()),
            ..Plan::default()
        };
        installer.run(&plan, &mut mods, &|_| {}, &cancel).unwrap();
        assert_eq!(mods.mods().len(), 1);
        assert!(!mods.is_enabled("a"), "enable_only にないものは無効");

        cancel.store(true, Ordering::Relaxed);
        let result = installer.run(&plan, &mut mods, &|_| {}, &cancel);
        assert!(matches!(result, Err(Error::Cancelled)));
    }
}
