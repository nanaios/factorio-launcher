//! プロファイルに入っている Mod の一覧・有効/無効の切り替え・問題の検出。

use std::{
    collections::{BTreeMap, HashSet},
    fmt, fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use super::{
    Dependency, DependencyKind, ModInfo, VersionReq,
    cache::{self, CachedMod},
    info,
    list::{self, ModList},
};
use crate::{
    Error, FactorioInstall, Profile, Result, Version, error::IoResultExt, factorio::EXPANSION_MODS,
    fs_util,
};

/// プロファイルに入っている Mod。
#[derive(Clone, Debug)]
pub struct InstalledMod {
    pub info: Arc<ModInfo>,
    pub path: PathBuf,
    /// 展開したフォルダのまま置いてある（Mod を開発しているときなど）
    pub is_dir: bool,
    pub size: u64,
    pub enabled: bool,
}

/// Mod を使えない、または一緒に使えない理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// 別のメジャーバージョンの Factorio 用
    FactorioVersion(Version),
    Missing {
        name: String,
        req: Option<VersionReq>,
    },
    Disabled {
        name: String,
    },
    WrongVersion {
        name: String,
        req: VersionReq,
        installed: Version,
    },
    Incompatible {
        name: String,
    },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::FactorioVersion(v) => write!(f, "Factorio {}.{} 用", v.major, v.minor),
            Problem::Missing { name, req: None } => write!(f, "{name} がない"),
            Problem::Missing {
                name,
                req: Some(req),
            } => write!(f, "{name} {req} がない"),
            Problem::Disabled { name } => write!(f, "{name} が無効"),
            Problem::WrongVersion {
                name,
                req,
                installed,
            } => write!(f, "{name} {installed}（{req} が必要）"),
            Problem::Incompatible { name } => write!(f, "{name} と併用不可"),
        }
    }
}

/// プロファイルの `mods/` の中身。
#[derive(Clone, Debug)]
pub struct ProfileMods {
    dir: PathBuf,
    list: ModList,
    /// 題名順。同じ Mod の複数のバージョンがあるときは、使われるものだけ。
    mods: Vec<InstalledMod>,
    /// 読めなかった zip の名前と理由
    broken: Vec<String>,
    factorio: Option<Version>,
    /// 組み込み Mod の名前（`base` と、入っている拡張）
    builtins: Vec<String>,
}

impl ProfileMods {
    pub fn load(profile: &Profile, install: Option<&FactorioInstall>) -> Result<Self> {
        Self::load_dir(&profile.mods_dir(), install)
    }

    /// `mods/` フォルダを直接指定して読む（既存の Factorio のデータなど）。
    pub fn load_dir(dir: &Path, install: Option<&FactorioInstall>) -> Result<Self> {
        let mut mods = Self {
            dir: dir.to_owned(),
            list: ModList::load(&dir.join(list::FILE_NAME))?,
            mods: Vec::new(),
            broken: Vec::new(),
            factorio: install.and_then(|i| i.version),
            builtins: std::iter::once("base".to_owned())
                .chain(install.iter().flat_map(|i| i.expansions.iter().cloned()))
                .collect(),
        };
        mods.scan()?;
        Ok(mods)
    }

    fn scan(&mut self) -> Result<()> {
        let mut found: BTreeMap<String, Vec<InstalledMod>> = BTreeMap::new();
        self.broken.clear();
        for path in entries(&self.dir)? {
            let is_dir = path.is_dir();
            let info = if is_dir && path.join("info.json").is_file() {
                ModInfo::from_dir(&path)
            } else if !is_dir && is_zip(&path) {
                ModInfo::from_zip(&path)
            } else {
                continue;
            };
            match info {
                Ok(info) => {
                    let size = if is_dir {
                        0
                    } else {
                        fs::metadata(&path).map(|m| m.len()).unwrap_or(0)
                    };
                    found
                        .entry(info.name.clone())
                        .or_default()
                        .push(InstalledMod {
                            enabled: self.list.is_enabled(&info.name),
                            size,
                            info,
                            path,
                            is_dir,
                        });
                }
                Err(e) => self.broken.push(broken_text(&path, &e)),
            }
        }
        self.mods = found
            .into_iter()
            .filter_map(|(name, versions)| self.pick_version(&name, versions))
            .collect();
        self.mods
            .sort_by_cached_key(|m| (m.info.title.to_lowercase(), m.info.name.clone()));
        Ok(())
    }

    /// `mod-list.json` で指定したバージョン、なければいちばん新しいもの（Factorio と同じ選び方）。
    fn pick_version(&self, name: &str, versions: Vec<InstalledMod>) -> Option<InstalledMod> {
        let pinned: Option<Version> = self.list.pinned_version(name).and_then(|v| v.parse().ok());
        versions
            .into_iter()
            .max_by_key(|m| (Some(m.info.version) == pinned, m.info.version))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn mods(&self) -> &[InstalledMod] {
        &self.mods
    }

    /// 読めなかった zip の名前と理由。
    pub fn broken(&self) -> &[String] {
        &self.broken
    }

    pub fn factorio(&self) -> Option<Version> {
        self.factorio
    }

    pub fn get(&self, name: &str) -> Option<&InstalledMod> {
        self.mods.iter().find(|m| m.info.name == name)
    }

    /// 組み込み Mod も含めて、入っていて有効か。
    pub fn is_enabled(&self, name: &str) -> bool {
        self.version_of(name).is_some() && self.list.is_enabled(name)
    }

    /// 入っているバージョン。組み込み Mod は Factorio 本体と同じバージョンになる。
    pub fn version_of(&self, name: &str) -> Option<Version> {
        if self.builtins.iter().any(|b| b == name) {
            // 本体のバージョンが読めないときは、`>=` の条件を満たすものとして扱う
            return Some(
                self.factorio
                    .unwrap_or(Version::new(u16::MAX, u16::MAX, u16::MAX)),
            );
        }
        self.get(name).map(|m| m.info.version)
    }

    /// 有効/無効を切り替えて保存する。有効にするときは、入っている必須の依存 Mod も有効にする。
    /// 一緒に有効にした Mod の名前を返す。
    pub fn set_enabled(&mut self, name: &str, enabled: bool) -> Result<Vec<String>> {
        self.list.set_enabled(name, enabled);
        let also = if enabled {
            self.enable_dependencies(vec![name.to_owned()])
        } else {
            Vec::new()
        };
        self.save()?;
        Ok(also)
    }

    /// `names` の必須の依存先を、入っているものに限ってたどって有効にする。有効にした Mod の名前を返す。
    fn enable_dependencies(&mut self, names: Vec<String>) -> Vec<String> {
        let mut also = Vec::new();
        let mut seen: HashSet<String> = names.iter().cloned().collect();
        let mut queue = names;
        while let Some(current) = queue.pop() {
            let Some(info) = self.get(&current).map(|m| Arc::clone(&m.info)) else {
                continue;
            };
            for dep in info.dependencies.iter().filter(|d| d.is_required()) {
                if self.version_of(&dep.name).is_none() || !seen.insert(dep.name.clone()) {
                    continue;
                }
                if !self.list.is_enabled(&dep.name) {
                    self.list.set_enabled(&dep.name, true);
                    also.push(dep.name.clone());
                }
                queue.push(dep.name.clone());
            }
        }
        also
    }

    /// すべての Mod（組み込み Mod を除く）を有効か無効にする。
    pub fn set_all_enabled(&mut self, enabled: bool) -> Result<()> {
        for m in &self.mods {
            self.list.set_enabled(&m.info.name, enabled);
        }
        self.save()
    }

    /// 有効にする Mod を `names` と、その必須の依存先だけにする（`base` は常に有効）。
    pub fn enable_only(&mut self, names: &HashSet<String>) -> Result<()> {
        self.list_only(names);
        self.save()
    }

    /// [`ProfileMods::enable_only`] で切り替わる Mod の名前。（有効になるもの, 無効になるもの）
    pub fn enable_only_changes(&self, names: &HashSet<String>) -> (Vec<String>, Vec<String>) {
        let mut after = self.clone();
        after.list_only(names);
        let (mut on, mut off) = (Vec::new(), Vec::new());
        for name in self.mods.iter().map(|m| &m.info.name).chain(&self.builtins) {
            match (self.list.is_enabled(name), after.list.is_enabled(name)) {
                (false, true) => on.push(name.clone()),
                (true, false) => off.push(name.clone()),
                _ => {}
            }
        }
        (on, off)
    }

    fn list_only(&mut self, names: &HashSet<String>) {
        let mods = self.mods.iter().map(|m| &m.info.name);
        for name in mods.chain(&self.builtins) {
            let enabled = name == "base" || names.contains(name);
            self.list.set_enabled(name, enabled);
        }
        self.enable_dependencies(names.iter().cloned().collect());
    }

    /// キャッシュの Mod をプロファイルに入れて有効にする。同じ Mod の別のバージョンは取り除く。
    pub fn add(&mut self, cached: &CachedMod) -> Result<()> {
        let name = &cached.info.name;
        if name == "base" || EXPANSION_MODS.contains(&name.as_str()) {
            return Err(Error::InvalidMod {
                path: cached.path.clone(),
                message: "組み込み Mod と同じ名前です".to_owned(),
            });
        }
        // 開発中の Mod のフォルダを黙って消さない
        self.refuse_dir(name, "展開したフォルダで入っているため置き換えません")?;
        let dest = self.dir.join(cache::file_name(name, cached.info.version)?);
        fs_util::link_or_copy(&cached.path, &dest)?;
        for old in self.zips_of(name)? {
            if old != dest {
                fs_util::remove_file_if_exists(&old)?;
            }
        }
        self.list.clear_pinned_version(name);
        self.list.set_enabled(name, true);
        self.save()?;
        self.scan()
    }

    /// プロファイルから取り除く。キャッシュの zip は残る。
    pub fn remove(&mut self, name: &str) -> Result<()> {
        self.refuse_dir(
            name,
            "展開したフォルダで入っています。フォルダを開いて手で消してください",
        )?;
        for path in self.zips_of(name)? {
            fs_util::remove_file_if_exists(&path)?;
        }
        self.list.remove(name);
        self.save()?;
        self.scan()
    }

    /// 展開したフォルダで入っている Mod ならエラーにする。
    fn refuse_dir(&self, name: &str, message: &str) -> Result<()> {
        match self.get(name) {
            Some(m) if m.is_dir => Err(Error::InvalidMod {
                path: m.path.clone(),
                message: message.to_owned(),
            }),
            _ => Ok(()),
        }
    }

    /// その Mod の zip（すべてのバージョン）。
    fn zips_of(&self, name: &str) -> Result<Vec<PathBuf>> {
        let mut paths = entries(&self.dir)?;
        paths.retain(|path| {
            is_zip(path) && ModInfo::from_zip(path).is_ok_and(|info| info.name == name)
        });
        Ok(paths)
    }

    fn save(&mut self) -> Result<()> {
        self.list.save(&self.dir.join(list::FILE_NAME))?;
        for m in &mut self.mods {
            m.enabled = self.list.is_enabled(&m.info.name);
        }
        Ok(())
    }

    /// その Mod の問題。無効な Mod では、有効にしただけでは解決しないものを返す。
    pub fn problems(&self, installed: &InstalledMod) -> Vec<Problem> {
        let info = &installed.info;
        let mut problems = Vec::new();
        if let Some(factorio) = self.factorio
            && !info::supports(info.factorio_version, factorio)
        {
            problems.push(Problem::FactorioVersion(info.factorio_version));
        }
        problems.extend(
            info.dependencies
                .iter()
                .filter_map(|dep| self.dependency_problem(dep, installed.enabled)),
        );
        problems
    }

    fn dependency_problem(&self, dep: &Dependency, mod_enabled: bool) -> Option<Problem> {
        let name = dep.name.clone();
        let version = self.version_of(&dep.name);
        let both_enabled = mod_enabled && self.is_enabled(&dep.name);
        let wrong_version = match (dep.req, version) {
            (Some(req), Some(installed)) if !req.matches(installed) => {
                Some(Problem::WrongVersion {
                    name: name.clone(),
                    req,
                    installed,
                })
            }
            _ => None,
        };
        match dep.kind {
            DependencyKind::Required | DependencyKind::RequiredNoOrder => {
                if version.is_none() {
                    return Some(Problem::Missing { name, req: dep.req });
                }
                wrong_version.or_else(|| {
                    (mod_enabled && !both_enabled).then_some(Problem::Disabled { name })
                })
            }
            // 任意の依存でも、有効なのにバージョンが合わなければ Factorio は読み込みを拒む
            DependencyKind::Recommended
            | DependencyKind::Optional
            | DependencyKind::HiddenOptional => wrong_version.filter(|_| both_enabled),
            DependencyKind::Incompatible => both_enabled.then_some(Problem::Incompatible { name }),
        }
    }

    /// 問題のある有効な Mod。空なら Factorio は Mod を読み込める。
    pub fn enabled_problems(&self) -> Vec<(&InstalledMod, Vec<Problem>)> {
        self.mods
            .iter()
            .filter(|m| m.enabled)
            .map(|m| (m, self.problems(m)))
            .filter(|(_, problems)| !problems.is_empty())
            .collect()
    }
}

/// 読めなかった zip を 1 行で表す。場所はどれも同じ `mods/` なので、ファイル名だけにする。
fn broken_text(path: &Path, error: &Error) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match error {
        Error::InvalidMod { message, .. } => format!("{name}: {message}"),
        other => other.to_string(),
    }
}

/// フォルダの直下にあるもの。フォルダがなければ空。
fn entries(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).at(dir),
    };
    entries.map(|entry| Ok(entry.at(dir)?.path())).collect()
}

fn is_zip(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        InstallSource,
        mods::{ModCache, cache::test_util::write_mod},
    };

    struct Setup {
        tmp: tempfile::TempDir,
        cache: ModCache,
        install: FactorioInstall,
    }

    impl Setup {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            Self {
                cache: ModCache::new(tmp.path().join("cache")),
                install: FactorioInstall {
                    exe: PathBuf::new(),
                    root: PathBuf::new(),
                    source: InstallSource::Standalone,
                    version: Some(Version::new(2, 1, 25)),
                    expansions: vec!["quality".into()],
                },
                tmp,
            }
        }

        fn mods(&self) -> ProfileMods {
            ProfileMods::load_dir(&self.tmp.path().join("mods"), Some(&self.install)).unwrap()
        }

        fn add(&self, mods: &mut ProfileMods, name: &str, version: &str, deps: &[&str]) {
            let zip = self
                .tmp
                .path()
                .join("src")
                .join(format!("{name}-{version}.zip"));
            write_mod(&zip, name, version, "2.1", deps);
            mods.add(&self.cache.add(&zip).unwrap()).unwrap();
        }
    }

    #[test]
    fn add_update_and_remove() {
        let s = Setup::new();
        let mut mods = s.mods();
        assert!(mods.mods().is_empty());
        s.add(&mut mods, "flib", "0.16.0", &["base"]);
        s.add(&mut mods, "flib", "0.17.2", &["base"]);
        assert_eq!(mods.mods().len(), 1);
        assert_eq!(mods.version_of("flib"), Some(Version::new(0, 17, 2)));
        assert!(!mods.dir().join("flib_0.16.0.zip").exists());
        assert!(
            s.cache.find("flib", Version::new(0, 16, 0)).is_some(),
            "キャッシュには残る"
        );

        mods.remove("flib").unwrap();
        assert!(mods.mods().is_empty());
        assert!(!mods.dir().join("flib_0.17.2.zip").exists());
        assert!(s.cache.find("flib", Version::new(0, 17, 2)).is_some());
        assert!(s.mods().mods().is_empty(), "読み直しても同じ");
    }

    #[test]
    fn enabling_also_enables_required_dependencies() {
        let s = Setup::new();
        let mut mods = s.mods();
        s.add(&mut mods, "lib", "1.0.0", &["base"]);
        s.add(&mut mods, "mid", "1.0.0", &["lib >= 1.0.0"]);
        s.add(&mut mods, "top", "1.0.0", &["~ mid", "? extra", "quality"]);
        mods.set_all_enabled(false).unwrap();
        assert!(mods.is_enabled("base"));
        assert!(!mods.is_enabled("top"));

        let mut also = mods.set_enabled("top", true).unwrap();
        also.sort();
        assert_eq!(also, ["lib", "mid"]);
        assert!(mods.enabled_problems().is_empty());
        // 保存されている
        let reloaded = s.mods();
        assert!(reloaded.is_enabled("lib") && reloaded.is_enabled("top"));
    }

    #[test]
    fn problems_are_detected() {
        let s = Setup::new();
        let mut mods = s.mods();
        s.add(&mut mods, "lib", "1.0.0", &["base >= 2.1.0"]);
        let top = ["lib >= 2.0.0", "nothing >= 1.0.0", "space-age", "! rival"];
        s.add(&mut mods, "top", "1.0.0", &top);
        let opt = ["? lib < 1.0.0", "base > 3.0.0"];
        s.add(&mut mods, "opt", "1.0.0", &opt);
        s.add(&mut mods, "rival", "1.0.0", &[]);

        let texts = |mods: &ProfileMods, name: &str| -> Vec<String> {
            mods.problems(mods.get(name).unwrap())
                .iter()
                .map(ToString::to_string)
                .collect()
        };
        assert!(texts(&mods, "lib").is_empty());
        assert_eq!(
            texts(&mods, "top"),
            [
                "lib 1.0.0（>= 2.0.0 が必要）",
                "nothing >= 1.0.0 がない",
                "space-age がない",
                "rival と併用不可",
            ]
        );
        assert_eq!(
            texts(&mods, "opt"),
            [
                "lib 1.0.0（< 1.0.0 が必要）",
                "base 2.1.25（> 3.0.0 が必要）",
            ]
        );

        // 無効な Mod とは衝突しない
        mods.set_enabled("rival", false).unwrap();
        assert!(!texts(&mods, "top").iter().any(|p| p.contains("rival")));
        mods.set_enabled("opt", false).unwrap();
        assert_eq!(mods.enabled_problems().len(), 1);
    }

    #[test]
    fn disabled_dependency_is_a_problem_only_for_enabled_mods() {
        let s = Setup::new();
        let mut mods = s.mods();
        s.add(&mut mods, "lib", "1.0.0", &[]);
        s.add(&mut mods, "top", "1.0.0", &["lib"]);
        mods.set_enabled("lib", false).unwrap();
        let name = "lib".to_owned();
        assert_eq!(
            mods.problems(mods.get("top").unwrap()),
            [Problem::Disabled { name }]
        );
        mods.set_enabled("top", false).unwrap();
        assert!(mods.problems(mods.get("top").unwrap()).is_empty());
    }

    #[test]
    fn other_factorio_version_is_a_problem() {
        let s = Setup::new();
        let mut mods = s.mods();
        let zip = s.tmp.path().join("old.zip");
        write_mod(&zip, "old", "1.0.0", "2.0", &[]);
        mods.add(&s.cache.add(&zip).unwrap()).unwrap();
        assert_eq!(
            mods.problems(mods.get("old").unwrap()),
            [Problem::FactorioVersion(Version::new(2, 0, 0))]
        );
    }

    #[test]
    fn newest_or_pinned_version_is_used_and_broken_files_are_reported() {
        let s = Setup::new();
        let dir = s.tmp.path().join("mods");
        write_mod(&dir.join("a_1.0.0.zip"), "a", "1.0.0", "2.1", &[]);
        write_mod(&dir.join("a_1.10.0.zip"), "a", "1.10.0", "2.1", &[]);
        fs::write(dir.join("broken_1.0.0.zip"), b"x").unwrap();
        fs::create_dir_all(dir.join("dev")).unwrap();
        fs::write(
            dir.join("dev").join("info.json"),
            r#"{"name":"dev","version":"0.0.1","factorio_version":"2.1"}"#,
        )
        .unwrap();

        let mut mods = s.mods();
        assert_eq!(mods.version_of("a"), Some(Version::new(1, 10, 0)));
        assert_eq!(mods.broken(), ["broken_1.0.0.zip: zip として開けません"]);
        assert!(mods.get("dev").unwrap().is_dir);
        assert!(mods.remove("dev").is_err(), "フォルダの Mod は消さない");

        fs::write(
            dir.join(list::FILE_NAME),
            r#"{"mods":[{"name":"a","enabled":true,"version":"1.0.0"}]}"#,
        )
        .unwrap();
        assert_eq!(s.mods().version_of("a"), Some(Version::new(1, 0, 0)));
    }

    #[test]
    fn enable_only_turns_off_the_rest() {
        let s = Setup::new();
        let mut mods = s.mods();
        s.add(&mut mods, "lib", "1.0.0", &[]);
        s.add(&mut mods, "a", "1.0.0", &["lib"]);
        s.add(&mut mods, "b", "1.0.0", &[]);
        mods.set_enabled("lib", false).unwrap();
        let names = HashSet::from(["a".to_owned()]);
        // 先に調べるだけでは変わらない
        let (on, off) = mods.enable_only_changes(&names);
        assert_eq!(on, ["lib"]);
        assert_eq!(off, ["b", "quality"]);
        assert!(mods.is_enabled("b"));

        mods.enable_only(&names).unwrap();
        assert!(mods.is_enabled("a") && mods.is_enabled("base"));
        assert!(mods.is_enabled("lib"), "依存先は残す");
        assert!(!mods.is_enabled("b") && !mods.is_enabled("quality"));
    }

    #[test]
    fn builtin_names_are_refused() {
        let s = Setup::new();
        let zip = s.tmp.path().join("q.zip");
        write_mod(&zip, "quality", "1.0.0", "2.1", &[]);
        assert!(s.mods().add(&s.cache.add(&zip).unwrap()).is_err());
    }
}
