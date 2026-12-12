//! Factorio 本体の検出とバージョンの読み取り。

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{Error, Result, Version, vdf};

/// Steam での Factorio の App ID。
pub const STEAM_APP_ID: &str = "427520";

/// `data/` の下にある、zip を持たない組み込み Mod のうち拡張（DLC）にあたるもの。
pub const EXPANSION_MODS: [&str; 3] = ["space-age", "quality", "elevated-rails"];

/// 実行ファイルの、インストール先から見た相対パス。
#[cfg(windows)]
const EXE_RELATIVE: &[&str] = &["bin", "x64", "factorio.exe"];
#[cfg(not(windows))]
const EXE_RELATIVE: &[&str] = &["bin", "x64", "factorio"];

/// どこで見つけたか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallSource {
    /// 設定で手動指定した
    Manual,
    Steam,
    /// スタンドアロン版（公式サイトのインストーラーや zip）
    Standalone,
}

impl InstallSource {
    pub fn label(self) -> &'static str {
        match self {
            InstallSource::Manual => "手動指定",
            InstallSource::Steam => "Steam",
            InstallSource::Standalone => "スタンドアロン",
        }
    }
}

/// 見つかった Factorio 本体。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactorioInstall {
    /// `factorio.exe`
    pub exe: PathBuf,
    /// インストール先（`bin` と `data` があるフォルダ）
    pub root: PathBuf,
    pub source: InstallSource,
    /// `data/base/info.json` から読んだバージョン。読めなければ `None`。
    pub version: Option<Version>,
    /// 入っている拡張（`space-age` など）。
    pub expansions: Vec<String>,
}

impl FactorioInstall {
    /// インストール先のフォルダから調べる。実行ファイルがなければ `None`。
    pub fn from_root(root: &Path, source: InstallSource) -> Option<Self> {
        let exe = EXE_RELATIVE
            .iter()
            .fold(root.to_path_buf(), |p, s| p.join(s));
        if !exe.is_file() {
            return None;
        }
        let data = root.join("data");
        Some(Self {
            exe,
            root: root.to_path_buf(),
            source,
            version: read_base_version(&data),
            expansions: EXPANSION_MODS
                .iter()
                .filter(|name| data.join(name).join("info.json").is_file())
                .map(|name| (*name).to_owned())
                .collect(),
        })
    }

    /// 実行ファイルのパスから調べる。`<root>/bin/x64/factorio.exe` の形を前提にする。
    pub fn from_exe(exe: &Path, source: InstallSource) -> Result<Self> {
        let root = exe
            .ancestors()
            .nth(EXE_RELATIVE.len())
            .ok_or_else(|| Error::FactorioNotFound(exe.to_owned()))?;
        match Self::from_root(root, source) {
            Some(install) if same_file(&install.exe, exe) => Ok(install),
            _ => Err(Error::FactorioNotFound(exe.to_owned())),
        }
    }

    /// Steam で配られているビルドか。手動で指定したときも、一緒に入っている DLL で見分ける。
    pub fn is_steam_build(&self) -> bool {
        self.source == InstallSource::Steam || self.exe.with_file_name("steam_api64.dll").is_file()
    }

    pub fn has_expansion(&self, name: &str) -> bool {
        self.expansions.iter().any(|e| e == name)
    }

    /// 画面に出す短い説明（例: `2.0.72（Steam）`）。
    pub fn summary(&self) -> String {
        let version = self
            .version
            .map_or_else(|| "バージョン不明".to_owned(), |v| v.to_string());
        format!("{version}（{}）", self.source.label())
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

#[derive(Deserialize)]
struct InfoJson {
    version: String,
}

/// `data/base/info.json` の `version` を読む。
fn read_base_version(data_dir: &Path) -> Option<Version> {
    let text = std::fs::read_to_string(data_dir.join("base").join("info.json")).ok()?;
    let info: InfoJson = serde_json::from_str(&text).ok()?;
    info.version.parse().ok()
}

/// Factorio を探す。見つかった順（手動指定 → Steam → スタンドアロン）に並べ、同じものは 1 つにまとめる。
pub fn detect(manual_exe: Option<&Path>) -> Vec<FactorioInstall> {
    let manual =
        manual_exe.and_then(|exe| FactorioInstall::from_exe(exe, InstallSource::Manual).ok());
    let mut found: Vec<FactorioInstall> = manual.into_iter().collect();
    push_unique(&mut found, detect_auto());
    found
}

/// 手動指定を除き、Steam → スタンドアロンの順に自動で探す。
pub fn detect_auto() -> Vec<FactorioInstall> {
    let mut found = Vec::new();
    let steam = steam_factorio_roots()
        .into_iter()
        .filter_map(|root| FactorioInstall::from_root(&root, InstallSource::Steam));
    let standalone = standalone_roots()
        .into_iter()
        .filter_map(|root| FactorioInstall::from_root(&root, InstallSource::Standalone));
    push_unique(&mut found, steam.chain(standalone));
    found
}

/// 同じ実行ファイルを重ねずに足す。
fn push_unique(
    found: &mut Vec<FactorioInstall>,
    installs: impl IntoIterator<Item = FactorioInstall>,
) {
    for install in installs {
        if !found.iter().any(|f| same_file(&f.exe, &install.exe)) {
            found.push(install);
        }
    }
}

/// Steam ライブラリの中にある Factorio のインストール先の候補。
fn steam_factorio_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for steam in steam_install_dirs() {
        let vdf_path = steam.join("steamapps").join("libraryfolders.vdf");
        let libraries = std::fs::read_to_string(&vdf_path)
            .ok()
            .map(|text| library_paths(&text))
            .unwrap_or_default();
        // libraryfolders.vdf が読めなくても Steam 本体のフォルダはライブラリになっている
        for library in std::iter::once(steam.clone()).chain(libraries) {
            let root = library.join("steamapps").join("common").join("Factorio");
            if !roots.contains(&root) {
                roots.push(root);
            }
        }
    }
    roots
}

/// `libraryfolders.vdf` からライブラリのフォルダを取り出す。
fn library_paths(vdf_text: &str) -> Vec<PathBuf> {
    let Ok(root) = vdf::parse(vdf_text) else {
        return Vec::new();
    };
    let Some(folders) = root.get("libraryfolders") else {
        return Vec::new();
    };
    folders
        .entries()
        .iter()
        .filter_map(|(_, lib)| lib.get("path")?.as_str())
        .map(PathBuf::from)
        .collect()
}

/// Steam のインストール先の候補。
fn steam_install_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(windows)]
    {
        // 既定の場所を先に並べる。レジストリの SteamPath は `c:/program files (x86)/steam` のように
        // 小文字・スラッシュ区切りで入っているので、同じ場所なら見た目のよい既定のパスを残す
        dirs.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
        dirs.push(PathBuf::from(r"C:\Program Files\Steam"));
        if let Ok(key) = winreg::HKCU.open_subkey(r"Software\Valve\Steam")
            && let Ok(path) = key.get_value::<String, _>("SteamPath")
        {
            dirs.push(PathBuf::from(path.replace('/', r"\")));
        }
    }
    #[cfg(target_os = "linux")]
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".steam").join("steam"));
        dirs.push(home.join(".local").join("share").join("Steam"));
    }
    #[cfg(target_os = "macos")]
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join("Library/Application Support/Steam"));
    }

    // 同じフォルダを区切り文字や大文字小文字の違いで重複させない
    let mut unique: Vec<PathBuf> = Vec::new();
    for dir in dirs {
        if dir.is_dir() && !unique.iter().any(|u| same_file(u, &dir)) {
            unique.push(dir);
        }
    }
    unique
}

/// Steam Cloud と同期する `player-data.json` の候補（Steam のアカウントごとに 1 つ）。
///
/// Steam Cloud が有効だと、Factorio はログイン情報をデータフォルダではなくこちらに書く。
pub(crate) fn steam_cloud_player_data() -> Vec<PathBuf> {
    steam_install_dirs()
        .iter()
        .filter_map(|steam| std::fs::read_dir(steam.join("userdata")).ok())
        .flatten()
        .flatten()
        .map(|user| {
            user.path()
                .join(STEAM_APP_ID)
                .join("remote")
                .join(crate::shared::PLAYER_DATA)
        })
        .filter(|path| path.is_file())
        .collect()
}

/// スタンドアロン版のインストール先の候補。
fn standalone_roots() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let mut roots = vec![PathBuf::from(r"C:\Program Files\Factorio")];
        if let Some(program_files) = std::env::var_os("ProgramFiles") {
            let root = PathBuf::from(program_files).join("Factorio");
            if !roots.contains(&root) {
                roots.push(root);
            }
        }
        roots
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// テスト用に Factorio のインストール先らしきフォルダを作る。
    fn fake_install(root: &Path, version: &str, expansions: &[&str]) {
        let exe = EXE_RELATIVE
            .iter()
            .fold(root.to_path_buf(), |p, s| p.join(s));
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"").unwrap();
        let base = root.join("data").join("base");
        fs::create_dir_all(&base).unwrap();
        fs::write(
            base.join("info.json"),
            format!(r#"{{"name": "base", "version": "{version}", "title": "Base Mod"}}"#),
        )
        .unwrap();
        for name in expansions {
            let dir = root.join("data").join(name);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("info.json"), "{}").unwrap();
        }
    }

    #[test]
    fn reads_version_and_expansions() {
        let tmp = tempfile::tempdir().unwrap();
        fake_install(tmp.path(), "2.0.72", &["space-age", "quality"]);
        let install = FactorioInstall::from_root(tmp.path(), InstallSource::Steam).unwrap();
        assert_eq!(install.version, Some(Version::new(2, 0, 72)));
        assert!(install.has_expansion("space-age"));
        assert!(install.has_expansion("quality"));
        assert!(!install.has_expansion("elevated-rails"));
        assert_eq!(install.summary(), "2.0.72（Steam）");
    }

    #[test]
    fn missing_exe_is_not_an_install() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(FactorioInstall::from_root(tmp.path(), InstallSource::Standalone).is_none());
    }

    #[test]
    fn from_exe_finds_root() {
        let tmp = tempfile::tempdir().unwrap();
        fake_install(tmp.path(), "1.1.110", &[]);
        let exe = EXE_RELATIVE
            .iter()
            .fold(tmp.path().to_path_buf(), |p, s| p.join(s));
        let install = FactorioInstall::from_exe(&exe, InstallSource::Manual).unwrap();
        assert_eq!(install.root, tmp.path());
        assert_eq!(install.version, Some(Version::new(1, 1, 110)));
    }

    #[test]
    fn from_exe_rejects_other_files() {
        let tmp = tempfile::tempdir().unwrap();
        fake_install(tmp.path(), "2.0.72", &[]);
        let not_exe = tmp.path().join("data").join("base").join("info.json");
        assert!(FactorioInstall::from_exe(&not_exe, InstallSource::Manual).is_err());
    }

    #[test]
    fn unreadable_version_is_none() {
        let tmp = tempfile::tempdir().unwrap();
        fake_install(tmp.path(), "not-a-version", &[]);
        let install = FactorioInstall::from_root(tmp.path(), InstallSource::Steam).unwrap();
        assert_eq!(install.version, None);
        assert_eq!(install.summary(), "バージョン不明（Steam）");
    }

    #[test]
    fn manual_install_comes_first() {
        let tmp = tempfile::tempdir().unwrap();
        fake_install(tmp.path(), "2.0.72", &[]);
        let exe = EXE_RELATIVE
            .iter()
            .fold(tmp.path().to_path_buf(), |p, s| p.join(s));
        let found = detect(Some(&exe));
        assert_eq!(found[0].source, InstallSource::Manual);
        assert_eq!(found[0].root, tmp.path());
    }

    #[test]
    fn library_paths_from_vdf() {
        let text = r#""libraryfolders" { "0" { "path" "C:\\Steam" } "1" { "path" "E:\\Lib" } }"#;
        assert_eq!(
            library_paths(text),
            [PathBuf::from(r"C:\Steam"), PathBuf::from(r"E:\Lib")]
        );
        assert!(library_paths("broken {").is_empty());
    }
}
