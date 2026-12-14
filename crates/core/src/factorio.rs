//! Factorio 本体の検出とバージョンの読み取り。

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{Error, Result, Version, vdf};

/// Steam での Factorio の App ID。
pub const STEAM_APP_ID: &str = "427520";

/// GOG での Factorio の製品 ID。
const GOG_PRODUCT_ID: &str = "1238653230";

/// `data/` の下にある、zip を持たない組み込み Mod のうち拡張（DLC）にあたるもの。
pub const EXPANSION_MODS: [&str; 3] = ["space-age", "quality", "elevated-rails"];

/// Windows での実行ファイルの、インストール先から見た相対パス。
///
/// レジストリの値を読むときにも使う。その処理のテストはどの OS でも動かすので、Windows 以外でも持っておく。
const WINDOWS_EXE_RELATIVE: [&str; 3] = ["bin", "x64", "factorio.exe"];

/// 実行ファイルの、インストール先から見た相対パス。
#[cfg(windows)]
const EXE_RELATIVE: &[&str] = &WINDOWS_EXE_RELATIVE;
#[cfg(not(windows))]
const EXE_RELATIVE: &[&str] = &["bin", "x64", "factorio"];

/// どこで見つけたか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallSource {
    /// 設定で手動指定した
    Manual,
    Steam,
    /// GOG 版（GOG Galaxy や GOG のインストーラーで入れたもの）
    Gog,
    /// スタンドアロン版（公式サイトのインストーラーや zip）
    Standalone,
}

impl InstallSource {
    pub fn label(self) -> &'static str {
        match self {
            InstallSource::Manual => "手動指定",
            InstallSource::Steam => "Steam",
            InstallSource::Gog => "GOG",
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

/// Factorio を探す。見つかった順（手動指定 → Steam → レジストリ → 既定の場所）に並べ、同じものは 1 つにまとめる。
pub fn detect(manual_exe: Option<&Path>) -> Vec<FactorioInstall> {
    let manual =
        manual_exe.and_then(|exe| FactorioInstall::from_exe(exe, InstallSource::Manual).ok());
    let mut found: Vec<FactorioInstall> = manual.into_iter().collect();
    push_unique(&mut found, detect_auto());
    found
}

/// 手動指定を除き、Steam → レジストリのアンインストール情報 → スタンドアロン版の既定の場所の順に自動で探す。
pub fn detect_auto() -> Vec<FactorioInstall> {
    let mut found = Vec::new();
    let steam = steam_factorio_roots()
        .into_iter()
        .filter_map(|root| FactorioInstall::from_root(&root, InstallSource::Steam));
    let registry = installs_from_uninstall_entries(&uninstall_entries());
    let standalone = standalone_roots()
        .into_iter()
        .filter_map(|root| FactorioInstall::from_root(&root, InstallSource::Standalone));
    push_unique(&mut found, steam.chain(registry).chain(standalone));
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
pub(crate) fn steam_install_dirs() -> Vec<PathBuf> {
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

/// Windows の「インストールされているアプリ」に並ぶ、アンインストール情報の 1 件
/// （`...\CurrentVersion\Uninstall\<キー>`）。使う値だけを持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct UninstallEntry {
    /// キーの名前（例: `Factorio_is1`、`Steam App 427520`）
    key: String,
    display_name: Option<String>,
    install_location: Option<String>,
    /// Inno Setup が書く `Inno Setup: App Path`（インストール先）
    app_path: Option<String>,
    /// アイコンにする実行ファイル（例: `"C:\...\Factorio.exe",0`）
    display_icon: Option<String>,
}

impl UninstallEntry {
    /// Factorio のものらしいか。キーか表示名に `Factorio` が入っているものを拾う。
    ///
    /// 公式のインストーラーは表示名を `Factorio version 2.1.23` のようにし、発行元（`Publisher`）を書かないので、
    /// 発行元では見分けない。ランチャー自身（`Factorio Launcher`）なども拾うが、
    /// [`FactorioInstall::from_root`] が実行ファイルを確かめるところで外れる。
    fn is_factorio(key: &str, display_name: Option<&str>) -> bool {
        [Some(key), display_name]
            .into_iter()
            .flatten()
            .any(|text| text.to_ascii_lowercase().contains("factorio"))
    }

    /// どこから入れたものか。キーの名前で見分ける。
    fn source(&self) -> InstallSource {
        if self.key == format!("Steam App {STEAM_APP_ID}") {
            InstallSource::Steam
        } else if self.key == format!("{GOG_PRODUCT_ID}_is1") {
            InstallSource::Gog
        } else {
            InstallSource::Standalone
        }
    }

    /// インストール先の候補。インストール先そのものの値を先に、アイコンから出したものを後に並べる。
    fn root_candidates(&self) -> Vec<PathBuf> {
        let dirs = [&self.install_location, &self.app_path]
            .into_iter()
            .flatten()
            .filter_map(|value| registry_dir(value));
        let from_icon = self
            .display_icon
            .as_deref()
            .and_then(root_from_display_icon);
        let mut roots: Vec<PathBuf> = Vec::new();
        for root in dirs.chain(from_icon) {
            if !roots.contains(&root) {
                roots.push(root);
            }
        }
        roots
    }
}

/// アンインストール情報から Factorio を拾う。候補のうち、実行ファイルがある最初のものを使う。
fn installs_from_uninstall_entries(entries: &[UninstallEntry]) -> Vec<FactorioInstall> {
    entries
        .iter()
        .filter(|entry| UninstallEntry::is_factorio(&entry.key, entry.display_name.as_deref()))
        .filter_map(|entry| {
            entry
                .root_candidates()
                .iter()
                .find_map(|root| FactorioInstall::from_root(root, entry.source()))
        })
        .collect()
}

/// レジストリに書かれたフォルダのパスを整える。前後の空白と引用符、末尾の区切り（`C:\` のようなドライブを除く）を落とす。
fn registry_dir(value: &str) -> Option<PathBuf> {
    let value = value.trim().trim_matches('"');
    let trimmed = value.trim_end_matches(['\\', '/']);
    let dir = if trimmed.is_empty() || trimmed.ends_with(':') {
        value
    } else {
        trimmed
    };
    (!dir.is_empty()).then(|| PathBuf::from(dir))
}

/// `DisplayIcon` の値（`"C:\Factorio\bin\x64\Factorio.exe",0` など）から、インストール先を出す。
/// Factorio の実行ファイルでなければ `None`。
///
/// 区切りは `\` と `/` のどちらでもよい。Windows 以外で動かすテストでも同じに扱うため、[`Path`] ではなく文字列で切る。
fn root_from_display_icon(value: &str) -> Option<PathBuf> {
    let value = value.trim();
    // 末尾の `,0` はアイコンの番号
    let exe = match value.rsplit_once(',') {
        Some((path, index)) if index.trim().parse::<i32>().is_ok() => path.trim_end(),
        _ => value,
    };
    let mut root = exe.trim_matches('"');
    for expected in WINDOWS_EXE_RELATIVE.iter().rev() {
        let (parent, name) = root.rsplit_once(['\\', '/'])?;
        if !name.eq_ignore_ascii_case(expected) {
            return None;
        }
        root = parent;
    }
    registry_dir(root)
}

/// レジストリのアンインストール情報。公式サイトのインストーラー（Inno Setup）と GOG は、ここにインストール先を書く。
///
/// 64 ビットのインストーラーは HKLM の 64 ビット側に、32 ビットのものは 32 ビット側（`WOW6432Node`）に、
/// 管理者の権限なしで入れたものは HKCU に書く。HKCU のこのキーは 32 ビットと 64 ビットで分かれていない。
#[cfg(windows)]
fn uninstall_entries() -> Vec<UninstallEntry> {
    use winreg::enums::{KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};
    use winreg::{HKCU, HKLM};

    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    [(HKLM, KEY_WOW64_64KEY), (HKLM, KEY_WOW64_32KEY), (HKCU, 0)]
        .into_iter()
        .filter_map(|(hive, view)| {
            let key = hive
                .open_subkey_with_flags(UNINSTALL, KEY_READ | view)
                .ok()?;
            Some(read_uninstall_entries(&key, view))
        })
        .flatten()
        .collect()
}

#[cfg(not(windows))]
fn uninstall_entries() -> Vec<UninstallEntry> {
    Vec::new()
}

/// `Uninstall` のキーの下から、Factorio のものらしい項目を読む。`view` は 32 ビットか 64 ビットかの指定。
#[cfg(windows)]
fn read_uninstall_entries(uninstall: &winreg::RegKey, view: u32) -> Vec<UninstallEntry> {
    use winreg::enums::KEY_READ;

    uninstall
        .enum_keys()
        .flatten()
        .filter_map(|key| {
            let item = uninstall
                .open_subkey_with_flags(&key, KEY_READ | view)
                .ok()?;
            let get = |name: &str| item.get_value::<String, _>(name).ok();
            // 何百とあるので、Factorio のものでなければほかの値は読まない
            let display_name = get("DisplayName");
            if !UninstallEntry::is_factorio(&key, display_name.as_deref()) {
                return None;
            }
            Some(UninstallEntry {
                display_name,
                install_location: get("InstallLocation"),
                app_path: get("Inno Setup: App Path"),
                display_icon: get("DisplayIcon"),
                key,
            })
        })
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

    fn entry(key: &str, display_name: &str) -> UninstallEntry {
        UninstallEntry {
            key: key.to_owned(),
            display_name: Some(display_name.to_owned()),
            ..UninstallEntry::default()
        }
    }

    #[test]
    fn registry_dir_trims_quotes_and_separators() {
        let dir = |value: &str| registry_dir(value).map(|p| p.to_string_lossy().into_owned());
        // Inno Setup の InstallLocation は末尾に区切りが付く
        assert_eq!(
            dir(r"C:\Program Files\Factorio\").as_deref(),
            Some(r"C:\Program Files\Factorio")
        );
        assert_eq!(
            dir(r#" "D:\Games\Factorio" "#).as_deref(),
            Some(r"D:\Games\Factorio")
        );
        assert_eq!(dir("/opt/factorio/").as_deref(), Some("/opt/factorio"));
        // ドライブそのものは `C:` にすると意味が変わるので、区切りを残す
        assert_eq!(dir(r"E:\").as_deref(), Some(r"E:\"));
        assert_eq!(dir(""), None);
        assert_eq!(dir(r#" "" "#), None);
    }

    #[test]
    fn root_from_display_icon_values() {
        let root =
            |value: &str| root_from_display_icon(value).map(|p| p.to_string_lossy().into_owned());
        // 公式のインストーラーが書く形（`{app}\bin\x64\Factorio.exe`）
        assert_eq!(
            root(r"C:\Program Files\Factorio\bin\x64\Factorio.exe").as_deref(),
            Some(r"C:\Program Files\Factorio")
        );
        // 引用符とアイコンの番号が付いた形
        assert_eq!(
            root(r#""D:\Games\Factorio, 2.0\bin\x64\factorio.exe",0"#).as_deref(),
            Some(r"D:\Games\Factorio, 2.0")
        );
        assert_eq!(
            root(r"D:\Factorio\bin\x64\factorio.exe,-1").as_deref(),
            Some(r"D:\Factorio")
        );
        // Factorio の実行ファイルでないもの
        assert_eq!(
            root(r"C:\Program Files (x86)\Steam\steam\games\bcbf4ca8.ico"),
            None
        );
        assert_eq!(root(r"C:\Factorio\bin\Win32\factorio.exe"), None);
        assert_eq!(
            root(r"C:\Tools\Factorio Launcher\factorio-launcher.exe"),
            None
        );
        assert_eq!(root(r"bin\x64\factorio.exe"), None);
        assert_eq!(root(""), None);
    }

    #[test]
    fn uninstall_entry_source_from_key() {
        assert_eq!(
            entry("Steam App 427520", "Factorio").source(),
            InstallSource::Steam
        );
        assert_eq!(
            entry("1238653230_is1", "Factorio").source(),
            InstallSource::Gog
        );
        assert_eq!(
            entry("Factorio_is1", "Factorio version 2.1.23").source(),
            InstallSource::Standalone
        );
        // 別の Steam のゲームや GOG の製品は、Factorio の ID と完全に同じときだけ
        assert_eq!(
            entry("Steam App 4275200", "Factorio").source(),
            InstallSource::Standalone
        );
        assert_eq!(
            entry("12386532300_is1", "Factorio").source(),
            InstallSource::Standalone
        );
    }

    #[test]
    fn uninstall_entry_matches_factorio_by_name() {
        assert!(UninstallEntry::is_factorio("Factorio_is1", None));
        assert!(UninstallEntry::is_factorio(
            "{7A1C...}_is1",
            Some("Factorio version 2.1.23")
        ));
        assert!(UninstallEntry::is_factorio(
            "Steam App 427520",
            Some("FACTORIO")
        ));
        assert!(!UninstallEntry::is_factorio("Steam App 427520", None));
        assert!(!UninstallEntry::is_factorio(
            "7-Zip",
            Some("7-Zip 24.09 (x64)")
        ));
    }

    #[test]
    fn uninstall_entry_root_candidates_in_order() {
        let mut e = entry("Factorio_is1", "Factorio version 2.1.23");
        e.install_location = Some(r"C:\Program Files\Factorio\".to_owned());
        e.app_path = Some(r"C:\Program Files\Factorio".to_owned());
        e.display_icon = Some(r"D:\Other\bin\x64\Factorio.exe".to_owned());
        assert_eq!(
            e.root_candidates(),
            [
                PathBuf::from(r"C:\Program Files\Factorio"),
                PathBuf::from(r"D:\Other")
            ]
        );
        // Steam のアンインストール情報は InstallLocation が空で、アイコンも Steam のもの
        let mut steam = entry("Steam App 427520", "Factorio");
        steam.install_location = Some(String::new());
        steam.display_icon = Some(r"C:\Program Files (x86)\Steam\steam\games\x.ico".to_owned());
        assert!(steam.root_candidates().is_empty());
    }

    #[test]
    fn finds_installs_from_uninstall_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let installer = tmp.path().join("installer");
        let gog = tmp.path().join("gog");
        let icon_only = tmp.path().join("icon-only");
        let launcher = tmp.path().join("launcher");
        let other = tmp.path().join("other");
        fake_install(&installer, "2.1.23", &["space-age"]);
        fake_install(&gog, "2.0.72", &[]);
        fake_install(&icon_only, "2.0.60", &[]);
        fake_install(&other, "2.0.55", &[]);
        fs::create_dir_all(&launcher).unwrap();
        let exe_of = |root: &Path| {
            WINDOWS_EXE_RELATIVE
                .iter()
                .fold(root.to_path_buf(), |p, s| p.join(s))
                .to_string_lossy()
                .into_owned()
        };
        let mut entries = Vec::new();

        // 公式のインストーラー: InstallLocation の末尾に区切りが付く
        let mut e = entry("Factorio_is1", "Factorio version 2.1.23");
        e.install_location = Some(format!(
            "{}{}",
            installer.display(),
            std::path::MAIN_SEPARATOR
        ));
        entries.push(e);
        // GOG
        let mut e = entry("1238653230_is1", "Factorio");
        e.app_path = Some(gog.display().to_string());
        entries.push(e);
        // InstallLocation が古い場所を指していても、アイコンの場所で見つける
        let mut e = entry("{0F4D...}_is1", "Factorio");
        e.install_location = Some(tmp.path().join("moved").display().to_string());
        e.display_icon = Some(format!("\"{}\",0", exe_of(&icon_only)));
        entries.push(e);
        // ランチャー自身は Factorio の名前が入っているが、実行ファイルがないので外れる
        let mut e = entry(
            "{469366DE-2ECB-42B1-BD2B-A63709C17DAB}_is1",
            "Factorio Launcher",
        );
        e.install_location = Some(launcher.display().to_string());
        entries.push(e);
        // Factorio のものでない項目は、Factorio の入ったフォルダを指していても拾わない
        let mut e = entry("SomeTool", "Some Tool");
        e.install_location = Some(other.display().to_string());
        entries.push(e);

        let found = installs_from_uninstall_entries(&entries);
        let summary: Vec<_> = found.iter().map(|f| (f.root.clone(), f.source)).collect();
        assert_eq!(
            summary,
            [
                (installer.clone(), InstallSource::Standalone),
                (gog, InstallSource::Gog),
                (icon_only, InstallSource::Standalone),
            ]
        );
        assert_eq!(found[0].version, Some(Version::new(2, 1, 23)));
        assert!(found[0].has_expansion("space-age"));
    }

    /// 本物のレジストリから読めるか。HKCU に一時的なキーを作って確かめ、最後に消す。
    #[cfg(windows)]
    #[test]
    fn reads_uninstall_entries_from_registry() {
        use winreg::HKCU;

        struct TempKey(String);
        impl Drop for TempKey {
            fn drop(&mut self) {
                let _ = HKCU.delete_subkey_all(&self.0);
            }
        }

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp = TempKey(format!(
            r"Software\factorio-launcher-tests\uninstall-{}-{nanos}",
            std::process::id()
        ));
        let (uninstall, _) = HKCU.create_subkey(&temp.0).unwrap();
        let (factorio, _) = uninstall.create_subkey("Factorio_is1").unwrap();
        factorio
            .set_value("DisplayName", &"Factorio version 2.1.23")
            .unwrap();
        factorio
            .set_value("InstallLocation", &r"C:\Program Files\Factorio\")
            .unwrap();
        factorio
            .set_value("Inno Setup: App Path", &r"C:\Program Files\Factorio")
            .unwrap();
        factorio
            .set_value(
                "DisplayIcon",
                &r"C:\Program Files\Factorio\bin\x64\Factorio.exe",
            )
            .unwrap();
        let (other, _) = uninstall.create_subkey("SomeTool").unwrap();
        other.set_value("DisplayName", &"Some Tool").unwrap();
        other.set_value("InstallLocation", &r"C:\Tools").unwrap();

        let entries = read_uninstall_entries(&uninstall, 0);
        assert_eq!(
            entries,
            [UninstallEntry {
                key: "Factorio_is1".to_owned(),
                display_name: Some("Factorio version 2.1.23".to_owned()),
                install_location: Some(r"C:\Program Files\Factorio\".to_owned()),
                app_path: Some(r"C:\Program Files\Factorio".to_owned()),
                display_icon: Some(r"C:\Program Files\Factorio\bin\x64\Factorio.exe".to_owned()),
            }]
        );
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
