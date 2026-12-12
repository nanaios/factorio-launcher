//! ランチャー自身の更新の確認（GitHub Releases）。

use serde::Deserialize;

use crate::{Result, Version, portal};

const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/nanaios/factorio-launcher/releases/latest";

/// 公開されている新しいバージョン。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppUpdate {
    pub version: Version,
    /// リリースのページ
    pub url: String,
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
}

/// いま動いているバージョン。
pub fn current_version() -> Version {
    env!("CARGO_PKG_VERSION")
        .parse()
        .unwrap_or(Version::new(0, 0, 0))
}

/// 新しいバージョンが公開されていれば返す。まだ 1 つも公開されていないときは `None`。
pub fn check() -> Result<Option<AppUpdate>> {
    let what = "更新の確認";
    match portal::get_bytes(&portal::agent(), LATEST_RELEASE_API, what, 1024 * 1024) {
        Ok(bytes) => Ok(newer_than(
            current_version(),
            portal::parse_json(&bytes, what)?,
        )),
        Err(e) if portal::is_not_found(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

fn newer_than(current: Version, release: GitHubRelease) -> Option<AppUpdate> {
    let version: Version = release.tag_name.trim_start_matches('v').parse().ok()?;
    (version > current).then_some(AppUpdate {
        version,
        url: release.html_url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> GitHubRelease {
        GitHubRelease {
            tag_name: tag.into(),
            html_url: "https://example.com".into(),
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
}
