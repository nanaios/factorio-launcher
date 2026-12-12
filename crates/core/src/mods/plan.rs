//! Mod を足したり更新したりするのに必要なものを調べる（依存関係の解決）。
//!
//! ここでは何も書き込まない。結果の [`Plan`] を利用者に見せてから [`super::Installer`] で実行する。

use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque, hash_map::Entry},
    path::PathBuf,
};

use super::{Dependency, DependencyKind, ModCache, ProfileMods, VersionReq};
use crate::{
    Error, Result, SaveHeader, Version,
    factorio::EXPANSION_MODS,
    portal::{ModDetails, Release},
};

/// 入れたい Mod。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub name: String,
    /// バージョンの条件。なければいちばん新しいもの。
    pub req: Option<VersionReq>,
}

impl Wanted {
    pub fn latest(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            req: None,
        }
    }
}

/// zip の入手先。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// 手元にある zip
    Local(PathBuf),
    Portal(Release),
}

/// 入れる Mod 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedMod {
    pub name: String,
    pub title: String,
    pub version: Version,
    pub source: Source,
    /// どの Mod に必要とされて入れるか。直接頼まれたものは `None`。
    pub required_by: Option<String>,
    /// いま入っているバージョン
    pub replaces: Option<Version>,
}

/// 入れるものと、その前に知らせておくこと。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// 入れる Mod（名前順）
    pub mods: Vec<PlannedMod>,
    /// 入っているが無効なので、有効にする Mod
    pub enable: Vec<String>,
    /// 解決できなかったことや、一緒に使えない Mod
    pub problems: Vec<String>,
    /// 頼まれた Mod が勧めている、まだ入っていない Mod
    pub recommended: Vec<String>,
    /// 問題ではないが、知らせておくこと
    pub notes: Vec<String>,
    /// これだけを有効にする（セーブに合わせるとき）
    pub enable_only: Option<HashSet<String>>,
}

impl Plan {
    /// することが何もない。
    pub fn is_empty(&self) -> bool {
        self.mods.is_empty() && self.enable.is_empty() && self.enable_only.is_none()
    }
}

/// 満たすべき条件と、それを求めている Mod。
struct Constraint {
    req: VersionReq,
    by: Option<String>,
}

struct Resolver<'a, F> {
    mods: &'a ProfileMods,
    factorio: Version,
    fetch: F,
    details: HashMap<String, ModDetails>,
    constraints: HashMap<String, Vec<Constraint>>,
    chosen: BTreeMap<String, PlannedMod>,
    queue: VecDeque<(String, Option<String>)>,
    plan: Plan,
}

/// `wanted` を入れるのに必要な Mod を調べる。
///
/// `fetch` は Mod Portal から詳細を取る関数（[`crate::portal::Portal::details`]）。
/// 通信の失敗はエラーにし、依存関係が解決できないことは [`Plan::problems`] に入れる。
pub fn resolve(
    wanted: &[Wanted],
    mods: &ProfileMods,
    factorio: Version,
    fetch: impl FnMut(&str) -> Result<ModDetails>,
) -> Result<Plan> {
    let mut resolver = Resolver {
        mods,
        factorio,
        fetch,
        details: HashMap::new(),
        constraints: HashMap::new(),
        chosen: BTreeMap::new(),
        queue: VecDeque::new(),
        plan: Plan::default(),
    };
    for w in wanted {
        resolver.require(&w.name, w.req, None);
    }
    let roots: HashSet<&str> = wanted.iter().map(|w| w.name.as_str()).collect();
    resolver.run(&roots)?;
    Ok(resolver.finish(&roots))
}

impl<F: FnMut(&str) -> Result<ModDetails>> Resolver<'_, F> {
    fn require(&mut self, name: &str, req: Option<VersionReq>, by: Option<&str>) {
        let by = by.map(str::to_owned);
        let constraints = self.constraints.entry(name.to_owned()).or_default();
        constraints.extend(req.map(|req| Constraint {
            req,
            by: by.clone(),
        }));
        self.queue.push_back((name.to_owned(), by));
    }

    fn accepts(&self, name: &str, version: Version) -> bool {
        self.constraints
            .get(name)
            .is_none_or(|c| c.iter().all(|c| c.req.matches(version)))
    }

    /// 条件の一覧（`>= 1.0.0（a）、< 2.0.0（b）`）。
    fn constraint_text(&self, name: &str) -> String {
        let texts: Vec<String> = self
            .constraints
            .get(name)
            .into_iter()
            .flatten()
            .map(|c| match &c.by {
                Some(by) => format!("{}（{by}）", c.req),
                None => c.req.to_string(),
            })
            .collect();
        texts.join("、")
    }

    fn run(&mut self, roots: &HashSet<&str>) -> Result<()> {
        // 条件は増える一方なので必ず止まる。入力がおかしいときのために上限も付けておく
        let mut steps = 0;
        while let Some((name, by)) = self.queue.pop_front() {
            steps += 1;
            if steps > 10_000 {
                break;
            }
            if name == "base" || EXPANSION_MODS.contains(&name.as_str()) {
                self.visit_builtin(&name, by.as_deref());
                continue;
            }
            // 依存として必要なだけなら、入っているもので足りればそのまま使う。
            // 直接頼まれたものは、新しいものがないか Mod Portal に聞く
            let is_root = roots.contains(name.as_str());
            if !is_root
                && !self.chosen.contains_key(&name)
                && let Some(installed) = self.mods.version_of(&name)
                && self.accepts(&name, installed)
            {
                self.use_installed(&name);
                continue;
            }
            self.choose_release(&name, by)?;
        }
        Ok(())
    }

    fn visit_builtin(&mut self, name: &str, by: Option<&str>) {
        let by = by.unwrap_or(name);
        match self.mods.version_of(name) {
            None => self.problem(format!("{by} には拡張の {name} が必要です")),
            Some(version) if !self.accepts(name, version) => {
                let text = self.constraint_text(name);
                self.problem(format!(
                    "Factorio {version} では条件を満たせません: {name} {text}"
                ));
            }
            Some(_) => self.enable_if_disabled(name),
        }
    }

    fn enable_if_disabled(&mut self, name: &str) {
        if !self.mods.is_enabled(name) && !self.plan.enable.iter().any(|n| n == name) {
            self.plan.enable.push(name.to_owned());
        }
    }

    /// 入っている Mod をそのまま使う。その依存先も（無効だったり消えていたりしないか）たどる。
    fn use_installed(&mut self, name: &str) {
        if self.mods.is_enabled(name) || self.plan.enable.iter().any(|n| n == name) {
            return;
        }
        self.plan.enable.push(name.to_owned());
        if let Some(installed) = self.mods.get(name) {
            let info = std::sync::Arc::clone(&installed.info);
            self.require_all(name, &info.dependencies);
        }
    }

    fn require_all(&mut self, by: &str, dependencies: &[Dependency]) {
        for dep in dependencies.iter().filter(|d| d.is_required()) {
            self.require(&dep.name, dep.req, Some(by));
        }
    }

    fn choose_release(&mut self, name: &str, by: Option<String>) -> Result<()> {
        if let Entry::Vacant(entry) = self.details.entry(name.to_owned()) {
            match (self.fetch)(name) {
                Ok(details) => {
                    entry.insert(details);
                }
                Err(Error::ModNotFound(_)) => {
                    let who = by.map(|by| format!("{by} に必要な ")).unwrap_or_default();
                    self.problem(format!("{who}{name} が Mod Portal に見つかりません"));
                    return Ok(());
                }
                Err(e) => return Err(e),
            }
        }
        let details = &self.details[name];
        let base = self.mods.version_of("base");
        let release = details
            .releases
            .iter()
            .filter(|r| r.supports(self.factorio) && self.accepts(name, r.version))
            // 新しすぎて今の Factorio では動かないもの（base >= 2.1.30 など）は選ばない
            .filter(|r| {
                r.dependencies()
                    .iter()
                    .filter(|d| d.name == "base" && d.is_required())
                    .all(|d| base.is_none_or(|base| d.accepts(base)))
            })
            .max_by_key(|r| r.version);
        let Some(release) = release.cloned() else {
            let conditions = self.constraint_text(name);
            let conditions = if conditions.is_empty() {
                String::new()
            } else {
                format!("、条件: {conditions}")
            };
            let (major, minor) = self.factorio.major_minor();
            self.problem(format!(
                "{name} に使えるバージョンがありません（Factorio {major}.{minor} 用{conditions}）"
            ));
            return Ok(());
        };

        let installed = self.mods.version_of(name);
        if installed == Some(release.version) {
            self.chosen.remove(name);
            self.use_installed(name);
            return Ok(());
        }
        if self
            .chosen
            .get(name)
            .is_some_and(|c| c.version == release.version)
        {
            return Ok(());
        }
        let dependencies = release.dependencies();
        let planned = PlannedMod {
            name: name.to_owned(),
            title: self.details[name].title.clone(),
            version: release.version,
            source: Source::Portal(release),
            required_by: self
                .chosen
                .get(name)
                .map_or(by, |previous| previous.required_by.clone()),
            replaces: installed,
        };
        self.chosen.insert(name.to_owned(), planned);
        self.require_all(name, &dependencies);
        Ok(())
    }

    fn problem(&mut self, text: String) {
        if !self.plan.problems.contains(&text) {
            self.plan.problems.push(text);
        }
    }

    /// 入れた後に有効になっている Mod のバージョン。
    fn version_after(&self, name: &str) -> Option<Version> {
        match self.chosen.get(name) {
            Some(planned) => Some(planned.version),
            None => (self.mods.is_enabled(name) || self.plan.enable.iter().any(|n| n == name))
                .then(|| self.mods.version_of(name))?,
        }
    }

    fn finish(mut self, roots: &HashSet<&str>) -> Plan {
        // 入れる Mod の側から見た衝突
        let chosen: Vec<(String, Vec<Dependency>)> = self
            .chosen
            .values()
            .map(|p| match &p.source {
                Source::Portal(release) => (p.name.clone(), release.dependencies()),
                Source::Local(_) => (p.name.clone(), Vec::new()),
            })
            .collect();
        for (name, dependencies) in &chosen {
            for dep in dependencies {
                let after = self.version_after(&dep.name);
                match dep.kind {
                    DependencyKind::Incompatible if after.is_some() => {
                        self.problem(format!("{name} と {} は一緒に使えません", dep.name));
                    }
                    DependencyKind::Recommended
                        if after.is_none()
                            && roots.contains(name.as_str())
                            && !self.plan.recommended.contains(&dep.name) =>
                    {
                        self.plan.recommended.push(dep.name.clone());
                    }
                    _ => {}
                }
            }
        }
        // 今ある Mod の側から見た衝突（更新で条件を満たさなくなるものなど）
        let mods = self.mods;
        for installed in mods.mods().iter().filter(|m| m.enabled) {
            let name = &installed.info.name;
            if self.chosen.contains_key(name) {
                continue;
            }
            for dep in &installed.info.dependencies {
                let Some(planned) = self.chosen.get(&dep.name) else {
                    continue;
                };
                let version = planned.version;
                if dep.kind == DependencyKind::Incompatible {
                    self.problem(format!("{name} と {} は一緒に使えません", dep.name));
                } else if let Some(req) = dep.req
                    && !req.matches(version)
                {
                    self.problem(format!(
                        "{name} は {} {req} が必要ですが、{version} になります",
                        dep.name
                    ));
                }
            }
        }
        self.plan.mods = self.chosen.into_values().collect();
        self.plan
    }
}

/// セーブが使っている Mod に合わせる計画を立てる。
///
/// 同じバージョンを、手元（プロファイル → キャッシュ → `local_dirs` の zip）→ Mod Portal の順に探す。
/// セーブが別のメジャーバージョンの Factorio のものなら、同じバージョンの Mod は読み込めないので、
/// 今の Factorio で使えるいちばん新しいものにする。
pub fn match_save(
    save: &SaveHeader,
    mods: &ProfileMods,
    factorio: Version,
    cache: &ModCache,
    local_dirs: &[PathBuf],
    mut fetch: impl FnMut(&str) -> Result<ModDetails>,
) -> Result<Plan> {
    let names: HashSet<String> = save.mods.iter().map(|(name, _)| name.clone()).collect();
    if save.version.major_minor() != factorio.major_minor() {
        let wanted: Vec<Wanted> = save
            .mods
            .iter()
            .map(|(name, _)| Wanted::latest(name))
            .collect();
        let mut plan = resolve(&wanted, mods, factorio, fetch)?;
        let (save_major, save_minor) = save.version.major_minor();
        let (major, minor) = factorio.major_minor();
        if save.mod_count() > 0 {
            plan.notes.push(format!(
                "Factorio {save_major}.{save_minor} のセーブなので、Mod は {major}.{minor} 用の新しいものにします"
            ));
        }
        plan.enable_only = Some(names);
        return Ok(plan);
    }

    let mut plan = Plan::default();
    for (name, version) in &save.mods {
        if name == "base" || EXPANSION_MODS.contains(&name.as_str()) {
            // 組み込み Mod のバージョンは本体で決まる。古いセーブは Factorio が読み込むときに移行する
            if mods.version_of(name).is_none() {
                plan.problems
                    .push(format!("このセーブには拡張の {name} が必要です"));
            }
            continue;
        }
        let installed = mods.version_of(name);
        if installed == Some(*version) {
            continue;
        }
        let local = cache.find(name, *version).or_else(|| {
            let file = super::cache::file_name(name, *version).ok()?;
            local_dirs
                .iter()
                .map(|dir| dir.join(&file))
                .filter(|path| path.is_file())
                .find_map(|path| {
                    let info = super::ModInfo::from_zip(&path).ok()?;
                    Some(super::cache::CachedMod { info, path })
                })
        });
        let (title, source) = if let Some(local) = local {
            (local.info.title.clone(), Source::Local(local.path))
        } else {
            let details = match fetch(name) {
                Ok(details) => details,
                Err(Error::ModNotFound(_)) => {
                    plan.problems
                        .push(format!("{name} {version} が Mod Portal に見つかりません"));
                    continue;
                }
                Err(e) => return Err(e),
            };
            match details.releases.iter().find(|r| r.version == *version) {
                Some(release) => (details.title.clone(), Source::Portal(release.clone())),
                None => {
                    plan.problems.push(format!(
                        "{name} の {version} は Mod Portal から消えています"
                    ));
                    continue;
                }
            }
        };
        plan.mods.push(PlannedMod {
            name: name.clone(),
            title,
            version: *version,
            source,
            required_by: None,
            replaces: installed,
        });
    }
    plan.enable_only = Some(names);
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        FactorioInstall, InstallSource,
        mods::{cache::test_util::write_mod, info::VersionOp},
    };
    use std::path::Path;

    const FACTORIO: Version = Version::new(2, 1, 25);

    /// 名前・バージョン・対応する Factorio・依存関係
    type Entry<'a> = (&'a str, &'a str, &'a str, &'a [&'a str]);

    fn fetcher<'a>(entries: &'a [Entry<'a>]) -> impl FnMut(&str) -> Result<ModDetails> + 'a {
        move |name| {
            let releases: Vec<Release> = entries
                .iter()
                .filter(|e| e.0 == name)
                .map(|(n, v, f, d)| Release::for_test(n, v, f, d))
                .collect();
            if releases.is_empty() {
                return Err(Error::ModNotFound(name.to_owned()));
            }
            Ok(ModDetails {
                name: name.to_owned(),
                title: name.to_uppercase(),
                owner: String::new(),
                summary: String::new(),
                description: String::new(),
                downloads_count: 0,
                thumbnail: None,
                releases,
            })
        }
    }

    fn profile_mods(dir: &Path) -> ProfileMods {
        let install = FactorioInstall {
            exe: PathBuf::new(),
            root: PathBuf::new(),
            source: InstallSource::Standalone,
            version: Some(FACTORIO),
            expansions: Vec::new(),
        };
        ProfileMods::load_dir(dir, Some(&install)).unwrap()
    }

    fn summary(plan: &Plan) -> Vec<String> {
        plan.mods
            .iter()
            .map(|m| format!("{} {}", m.name, m.version))
            .collect()
    }

    #[test]
    fn picks_newest_supported_release_with_dependencies() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = profile_mods(tmp.path());
        let plan = resolve(
            &[Wanted::latest("top")],
            &mods,
            FACTORIO,
            fetcher(&[
                ("top", "1.0.0", "2.0", &["base"]),
                (
                    "top",
                    "1.1.0",
                    "2.1",
                    &["base >= 2.1.0", "~ lib >= 1.0.0", "? x"],
                ),
                // この Factorio にはまだ早い
                ("top", "1.2.0", "2.1", &["base >= 2.1.99", "lib"]),
                ("top", "2.0.0", "2.2", &["base"]),
                ("lib", "1.0.0", "2.1", &[]),
                ("lib", "1.5.0", "2.1", &["deep"]),
                ("deep", "0.1.0", "2.1", &[]),
            ]),
        )
        .unwrap();
        assert_eq!(summary(&plan), ["deep 0.1.0", "lib 1.5.0", "top 1.1.0"]);
        assert_eq!(plan.mods[1].required_by.as_deref(), Some("top"));
        assert_eq!(plan.mods[2].required_by, None);
        assert_eq!(plan.mods[2].title, "TOP");
        assert!(plan.problems.is_empty());
    }

    #[test]
    fn later_constraints_lower_the_choice() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = profile_mods(tmp.path());
        let entries: &[Entry] = &[
            ("a", "1.0.0", "2.1", &["lib"]),
            ("b", "1.0.0", "2.1", &["lib < 2.0.0"]),
            ("lib", "1.9.0", "2.1", &[]),
            ("lib", "2.0.0", "2.1", &[]),
        ];
        let wanted = [Wanted::latest("a"), Wanted::latest("b")];
        let plan = resolve(&wanted, &mods, FACTORIO, fetcher(entries)).unwrap();
        assert_eq!(summary(&plan), ["a 1.0.0", "b 1.0.0", "lib 1.9.0"]);

        // どうしても両立しないものは知らせる
        let entries: &[Entry] = &[
            ("a", "1.0.0", "2.1", &["lib >= 2.0.0"]),
            ("b", "1.0.0", "2.1", &["lib < 2.0.0"]),
            ("lib", "1.9.0", "2.1", &[]),
            ("lib", "2.0.0", "2.1", &[]),
        ];
        let plan = resolve(&wanted, &mods, FACTORIO, fetcher(entries)).unwrap();
        assert_eq!(
            plan.problems,
            [
                "lib に使えるバージョンがありません（Factorio 2.1 用、条件: >= 2.0.0（a）、< 2.0.0（b））"
            ]
        );
    }

    #[test]
    fn missing_things_are_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = profile_mods(tmp.path());
        let plan = resolve(
            &[Wanted::latest("a"), Wanted::latest("none")],
            &mods,
            FACTORIO,
            fetcher(&[("a", "1.0.0", "2.1", &["space-age", "gone", "base"])]),
        )
        .unwrap();
        assert_eq!(summary(&plan), ["a 1.0.0"]);
        assert_eq!(
            plan.problems,
            [
                "none が Mod Portal に見つかりません",
                "a には拡張の space-age が必要です",
                "a に必要な gone が Mod Portal に見つかりません",
            ]
        );
    }

    #[test]
    fn network_errors_stop_the_plan() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = profile_mods(tmp.path());
        let result = resolve(&[Wanted::latest("a")], &mods, FACTORIO, |_| {
            Err(Error::Cancelled)
        });
        assert!(result.is_err());
    }

    fn install(tmp: &Path, entries: &[Entry]) -> ProfileMods {
        let dir = tmp.join("mods");
        let cache = ModCache::new(tmp.join("cache"));
        let mut mods = profile_mods(&dir);
        for (name, version, factorio, deps) in entries {
            let zip = tmp.join(format!("{name}.zip"));
            write_mod(&zip, name, version, factorio, deps);
            mods.add(&cache.add(&zip).unwrap()).unwrap();
        }
        mods
    }

    #[test]
    fn installed_dependencies_are_reused_and_enabled() {
        let tmp = tempfile::tempdir().unwrap();
        let mut mods = install(
            tmp.path(),
            &[
                ("lib", "1.0.0", "2.1", &["deep"]),
                ("deep", "1.0.0", "2.1", &[]),
            ],
        );
        mods.set_all_enabled(false).unwrap();
        let entries: &[Entry] = &[
            ("a", "1.0.0", "2.1", &["lib >= 1.0.0"]),
            ("lib", "2.0.0", "2.1", &[]),
        ];
        let plan = resolve(&[Wanted::latest("a")], &mods, FACTORIO, fetcher(entries)).unwrap();
        assert_eq!(summary(&plan), ["a 1.0.0"]);
        assert_eq!(plan.enable, ["lib", "deep"]);

        // 足りなければ更新する
        let entries: &[Entry] = &[
            ("a", "1.0.0", "2.1", &["lib >= 1.5.0"]),
            ("lib", "2.0.0", "2.1", &[]),
        ];
        let plan = resolve(&[Wanted::latest("a")], &mods, FACTORIO, fetcher(entries)).unwrap();
        assert_eq!(summary(&plan), ["a 1.0.0", "lib 2.0.0"]);
        assert_eq!(plan.mods[1].replaces, Some(Version::new(1, 0, 0)));
    }

    #[test]
    fn update_to_the_same_version_does_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = install(tmp.path(), &[("lib", "1.0.0", "2.1", &[])]);
        let entries: &[Entry] = &[("lib", "1.0.0", "2.1", &[])];
        let plan = resolve(&[Wanted::latest("lib")], &mods, FACTORIO, fetcher(entries)).unwrap();
        assert!(plan.is_empty());
    }

    #[test]
    fn conflicts_and_recommendations() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = install(
            tmp.path(),
            &[
                ("lib", "1.0.0", "2.1", &[]),
                ("user", "1.0.0", "2.1", &["lib < 2.0.0", "! new"]),
                ("rival", "1.0.0", "2.1", &[]),
            ],
        );
        let entries: &[Entry] = &[
            (
                "new",
                "1.0.0",
                "2.1",
                &["lib >= 2.0.0", "! rival", "+ nice", "+ lib"],
            ),
            ("lib", "2.0.0", "2.1", &[]),
        ];
        let plan = resolve(&[Wanted::latest("new")], &mods, FACTORIO, fetcher(entries)).unwrap();
        assert_eq!(
            plan.problems,
            [
                "new と rival は一緒に使えません",
                "user は lib < 2.0.0 が必要ですが、2.0.0 になります",
                "user と new は一緒に使えません",
            ]
        );
        assert_eq!(plan.recommended, ["nice"]);
    }

    #[test]
    fn specific_version_can_be_requested() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = profile_mods(tmp.path());
        let entries: &[Entry] = &[
            ("a", "1.0.0", "2.1", &[]),
            ("a", "1.1.0", "2.1", &[]),
            ("a", "1.2.0", "2.1", &[]),
        ];
        let wanted = Wanted {
            name: "a".into(),
            req: Some(VersionReq {
                op: VersionOp::Eq,
                version: Version::new(1, 1, 0),
            }),
        };
        let plan = resolve(&[wanted], &mods, FACTORIO, fetcher(entries)).unwrap();
        assert_eq!(summary(&plan), ["a 1.1.0"]);
    }

    #[test]
    fn match_save_prefers_local_files() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = install(
            tmp.path(),
            &[
                ("same", "1.0.0", "2.1", &[]),
                ("newer", "2.0.0", "2.1", &[]),
            ],
        );
        let cache = ModCache::new(tmp.path().join("cache"));
        let main = tmp.path().join("main");
        write_mod(&main.join("local_0.5.0.zip"), "local", "0.5.0", "2.1", &[]);

        let v = |s: &str| s.parse::<Version>().unwrap();
        let save_mods: Vec<(String, Version)> = [
            ("base", "2.1.20"),
            ("same", "1.0.0"),
            ("newer", "1.0.0"),
            ("local", "0.5.0"),
            ("gone", "1.0.0"),
            ("newer2", "9.9.9"),
            ("space-age", "2.1.20"),
        ]
        .into_iter()
        .map(|(n, ver)| (n.to_owned(), v(ver)))
        .collect();
        let entries: &[Entry] = &[
            ("newer", "1.0.0", "2.1", &[]),
            ("newer", "2.0.0", "2.1", &[]),
            ("newer2", "1.0.0", "2.1", &[]),
        ];
        let mut save = SaveHeader {
            version: v("2.1.20"),
            mods: save_mods,
        };
        let plan = match_save(
            &save,
            &mods,
            FACTORIO,
            &cache,
            std::slice::from_ref(&main),
            fetcher(entries),
        )
        .unwrap();
        assert_eq!(summary(&plan), ["newer 1.0.0", "local 0.5.0"]);
        assert_eq!(plan.mods[0].replaces, Some(v("2.0.0")));
        assert_eq!(
            plan.mods[1].source,
            Source::Local(main.join("local_0.5.0.zip"))
        );
        assert_eq!(
            plan.problems,
            [
                "gone 1.0.0 が Mod Portal に見つかりません",
                "newer2 の 9.9.9 は Mod Portal から消えています",
                "このセーブには拡張の space-age が必要です",
            ]
        );
        assert!(plan.enable_only.unwrap().contains("same"));
        assert!(plan.notes.is_empty());

        // 2.0 のセーブでは、2.1 で使える新しいものを選ぶ
        save.version = v("2.0.69");
        save.mods = vec![("base".into(), v("2.0.69")), ("newer2".into(), v("0.1.0"))];
        let plan = match_save(&save, &mods, FACTORIO, &cache, &[], fetcher(entries)).unwrap();
        assert_eq!(summary(&plan), ["newer2 1.0.0"]);
        assert_eq!(plan.notes.len(), 1);
        assert_eq!(plan.enable_only.unwrap().len(), 2);
    }
}
