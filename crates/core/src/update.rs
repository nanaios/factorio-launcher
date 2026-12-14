//! ランチャー自身の更新（GitHub Releases）。
//!
//! 公開されている最新版を見て、新しければ知らせる。インストーラーで入れたものなら、そのリリースのインストーラーを
//! 落として SHA-256 を確かめ、何も聞かずに動かして入れ替える。zip で使っているものは、リリースのページを開くだけ
//! （DESIGN.md の 11 章）。

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
};

use serde::Deserialize;
use sha2::Sha256;

use crate::{
    Error, Result, Version, error::IoResultExt, fs_util, mods::cache::PART_EXTENSION, portal,
};

const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/nanaios/factorio-launcher/releases/latest";

/// 最新版を調べる先を上書きする環境変数。GitHub API の `releases/latest` と同じ形の JSON を返す場所に向けて、
/// 公開せずに更新を試すのに使う。
pub const UPDATE_URL_ENV: &str = "FACTORIO_LAUNCHER_UPDATE_URL";

/// インストーラーのファイル名の頭と終わり（`release.yml` と `installer/factorio-launcher.iss` が付ける）。
const INSTALLER_PREFIX: &str = "factorio-launcher-";
const INSTALLER_SUFFIX: &str = "-setup.exe";

/// インストーラーが入れるアンインストーラー。実行ファイルの隣にあれば、インストーラーで入れたもの。
const UNINSTALLER: &str = "unins000.exe";

/// 落としたインストーラーを置くフォルダ（一時フォルダの下）。
const DOWNLOAD_DIR: &str = "factorio-launcher-update";

/// インストーラーのログ（一時フォルダの下）。うまく入れ替わらなかったときに見る。
const INSTALLER_LOG: &str = "factorio-launcher-update.log";

/// 公開されている新しいバージョン。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppUpdate {
    pub version: Version,
    /// リリースのページ（変更点が書いてある）
    pub url: String,
    /// そのリリースのインストーラー。見つからないか、SHA-256 が分からなければ `None`
    pub installer: Option<Installer>,
}

/// リリースに上がっているインストーラー。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installer {
    pub name: String,
    pub url: String,
    /// バイト数。分からなければ 0
    pub size: u64,
    /// SHA-256（16 進の小文字）
    pub sha256: String,
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    /// `sha256:<16 進>`。GitHub が上げたときに計算する（2025 年 6 月より前に上げたものにはない）
    #[serde(default)]
    digest: Option<String>,
}

/// いま動いているバージョン。
pub fn current_version() -> Version {
    env!("CARGO_PKG_VERSION")
        .parse()
        .unwrap_or(Version::new(0, 0, 0))
}

/// 新しいバージョンが公開されていれば返す。まだ 1 つも公開されていないときは `None`。
pub fn check() -> Result<Option<AppUpdate>> {
    let url = std::env::var(UPDATE_URL_ENV)
        .ok()
        .filter(|url| !url.is_empty())
        .unwrap_or_else(|| LATEST_RELEASE_API.to_owned());
    check_at(&url, current_version())
}

fn check_at(url: &str, current: Version) -> Result<Option<AppUpdate>> {
    let what = "更新の確認";
    match portal::get_bytes(&portal::agent(), url, what, 1024 * 1024) {
        Ok(bytes) => Ok(newer_than(current, portal::parse_json(&bytes, what)?)),
        Err(e) if portal::is_not_found(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

fn newer_than(current: Version, release: GitHubRelease) -> Option<AppUpdate> {
    let version: Version = release.tag_name.trim_start_matches('v').parse().ok()?;
    (version > current).then(|| AppUpdate {
        version,
        url: release.html_url,
        installer: release.assets.into_iter().find_map(installer),
    })
}

/// インストーラーとして使えるものなら返す。
fn installer(asset: GitHubAsset) -> Option<Installer> {
    // 一時フォルダにこの名前で置くので、パスの区切りなどが入っていないことも確かめる
    let safe = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    let is_installer = asset.name.starts_with(INSTALLER_PREFIX)
        && asset.name.ends_with(INSTALLER_SUFFIX)
        && asset.name.chars().all(safe);
    let sha256 = asset.digest?.strip_prefix("sha256:")?.to_ascii_lowercase();
    let is_sha256 = sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit());
    (is_installer && is_sha256).then_some(Installer {
        name: asset.name,
        url: asset.browser_download_url,
        size: asset.size,
        sha256,
    })
}

/// インストーラーで入れたものか。zip から出して使っているものは、インストーラーでは入れ替えられない。
pub fn installed_with_setup() -> bool {
    let exe = std::env::current_exe().ok();
    let dir = exe.as_deref().and_then(Path::parent);
    cfg!(windows) && dir.is_some_and(|dir| dir.join(UNINSTALLER).is_file())
}

/// インストーラーを一時フォルダに落とし、SHA-256 を確かめる。置いた場所を返す。
///
/// `progress` には（受け取ったバイト数, 全体のバイト数）を渡す。`cancel` が真になったら中止する。
pub fn download(
    installer: &Installer,
    progress: &dyn Fn(u64, Option<u64>),
    cancel: &AtomicBool,
) -> Result<PathBuf> {
    download_to(installer, &download_dir(), progress, cancel)
}

fn download_to(
    installer: &Installer,
    dir: &Path,
    progress: &dyn Fn(u64, Option<u64>),
    cancel: &AtomicBool,
) -> Result<PathBuf> {
    let what = "更新のダウンロード";
    let response = portal::agent()
        .get(&installer.url)
        .call()
        .map_err(|e| portal::network_error(what, &e))?;
    let body = response.into_body();
    let total = body
        .content_length()
        .or((installer.size > 0).then_some(installer.size));
    fs::create_dir_all(dir).at(dir)?;
    let dest = dir.join(&installer.name);
    let part = dest.with_added_extension(PART_EXTENSION);
    let result = portal::save_body::<Sha256>(body, &part, total, progress, cancel, what);
    let verified = result.and_then(|sha256| {
        if sha256 == installer.sha256 {
            fs::rename(&part, &dest).at(&dest)
        } else {
            Err(Error::ChecksumMismatch(installer.name.clone()))
        }
    });
    if verified.is_err() {
        let _ = fs_util::remove_file_if_exists(&part);
    }
    verified.map(|()| dest)
}

/// 落としたインストーラーを、何も聞かずに動かす。進み具合の窓だけが出て、入れ替えた後にランチャーを起動し直す。
///
/// 動いている実行ファイルは置き換えられないので、呼んだ側はすぐに終わる。終わり損ねても、インストーラーが
/// 入れ替えの前に `--quit` で終わらせる。
pub fn run_installer(installer: &Path) -> Result<()> {
    let mut log = OsString::from("/LOG=");
    log.push(std::env::temp_dir().join(INSTALLER_LOG));
    Command::new(installer)
        .args([
            "/SILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/CLOSEAPPLICATIONS",
        ])
        .arg(log)
        .spawn()
        .at(installer)?;
    Ok(())
}

/// 前の更新で落としたインストーラーを消す。動いているもの（入れ替えの途中）は消せないので、次の機会に回す。
pub fn remove_downloads() {
    let _ = fs::remove_dir_all(download_dir());
}

fn download_dir() -> PathBuf {
    std::env::temp_dir().join(DOWNLOAD_DIR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portal::test_server::TestServer;

    const SHA256_OF_HELLO: &str =
        "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

    fn release(tag: &str) -> GitHubRelease {
        GitHubRelease {
            tag_name: tag.into(),
            html_url: "https://example.com".into(),
            assets: Vec::new(),
        }
    }

    fn asset(name: &str, digest: Option<&str>) -> GitHubAsset {
        GitHubAsset {
            name: name.into(),
            browser_download_url: format!("https://example.com/{name}"),
            size: 5,
            digest: digest.map(Into::into),
        }
    }

    #[test]
    fn only_newer_versions_are_reported() {
        let current = Version::new(0, 2, 0);
        assert!(newer_than(current, release("v0.3.0")).is_some());
        assert!(newer_than(current, release("v0.2.0")).is_none());
        assert!(newer_than(current, release("v0.1.9")).is_none());
        assert!(newer_than(current, release("nightly")).is_none());
        assert_ne!(current_version(), Version::new(0, 0, 0));
    }

    #[test]
    fn installer_needs_its_sha256() {
        let digest = format!("sha256:{}", SHA256_OF_HELLO.to_uppercase());
        let setup = "factorio-launcher-v0.4.0-windows-x64-setup.exe";
        let found = installer(asset(setup, Some(&digest))).unwrap();
        assert_eq!(found.name, setup);
        assert_eq!(found.sha256, SHA256_OF_HELLO);

        assert!(installer(asset(setup, None)).is_none());
        assert!(installer(asset(setup, Some("sha1:abc"))).is_none());
        assert!(installer(asset(setup, Some("sha256:abc"))).is_none());
        let zip = "factorio-launcher-v0.4.0-windows-x64.zip";
        assert!(installer(asset(zip, Some(&digest))).is_none());
        let renamed = "factorio-launcher-v0.4.0 (1)-setup.exe";
        assert!(installer(asset(renamed, Some(&digest))).is_none());
        let outside = "factorio-launcher-..\\..\\x-setup.exe";
        assert!(installer(asset(outside, Some(&digest))).is_none());
    }

    #[test]
    fn check_reads_the_installer_from_the_release() {
        let json = serde_json::json!({
            "tag_name": "v9.0.0",
            "html_url": "https://github.com/nanaios/factorio-launcher/releases/tag/v9.0.0",
            "assets": [
                {
                    "name": "factorio-launcher-v9.0.0-windows-x64.zip",
                    "browser_download_url": "https://example.com/zip",
                    "size": 10,
                    "digest": format!("sha256:{SHA256_OF_HELLO}"),
                },
                {
                    "name": "factorio-launcher-v9.0.0-windows-x64-setup.exe",
                    "browser_download_url": "https://example.com/setup",
                    "size": 5,
                    "digest": format!("sha256:{SHA256_OF_HELLO}"),
                },
            ],
        });
        let server = TestServer::start(vec![
            (
                "/latest".into(),
                200,
                "application/json",
                json.to_string().into_bytes(),
            ),
            (
                "/old".into(),
                200,
                "application/json",
                br#"{"tag_name": "v0.0.1", "html_url": "x"}"#.to_vec(),
            ),
        ]);
        let current = Version::new(0, 4, 0);
        let update = check_at(&format!("{}/latest", server.url), current)
            .unwrap()
            .unwrap();
        assert_eq!(update.version, Version::new(9, 0, 0));
        let installer = update.installer.unwrap();
        assert_eq!(installer.url, "https://example.com/setup");
        assert_eq!(installer.size, 5);

        // 古いものしかない、まだ何も公開していない
        assert!(matches!(
            check_at(&format!("{}/old", server.url), current),
            Ok(None)
        ));
        assert!(matches!(
            check_at(&format!("{}/none", server.url), current),
            Ok(None)
        ));
    }

    #[test]
    fn download_verifies_sha256() {
        let server = TestServer::start(vec![
            (
                "/good".into(),
                200,
                "application/octet-stream",
                b"hello".to_vec(),
            ),
            (
                "/bad".into(),
                200,
                "application/octet-stream",
                b"broken".to_vec(),
            ),
        ]);
        let tmp = tempfile::tempdir().unwrap();
        let run = |path: &str, cancel: bool| {
            let installer = Installer {
                name: "factorio-launcher-v9.0.0-windows-x64-setup.exe".into(),
                url: format!("{}{path}", server.url),
                size: 5,
                sha256: SHA256_OF_HELLO.into(),
            };
            let seen = std::sync::Mutex::new(Vec::new());
            let result = download_to(
                &installer,
                tmp.path(),
                &|n, total| seen.lock().unwrap().push((n, total)),
                &AtomicBool::new(cancel),
            );
            let part = tmp.path().join(format!("{}.part", installer.name));
            assert!(!part.exists());
            (result, seen.into_inner().unwrap())
        };

        let (result, seen) = run("/good", false);
        let path = result.unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"hello");
        assert_eq!(seen.last(), Some(&(5, Some(5))));
        fs::remove_file(&path).unwrap();

        assert!(matches!(
            run("/bad", false).0,
            Err(Error::ChecksumMismatch(_))
        ));
        assert!(matches!(run("/good", true).0, Err(Error::Cancelled)));
        assert!(matches!(
            run("/missing", false).0,
            Err(Error::Network { .. })
        ));
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
    }
}
