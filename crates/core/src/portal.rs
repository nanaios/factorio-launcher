//! Mod Portal（`mods.factorio.com`）との通信。
//!
//! 検索の API はログインが要るので使わず、対応する Factorio のバージョンの全 Mod の一覧
//! （圧縮して 1 MB ほど）を取って手元で検索する。一覧は `cache/portal/` に置いて使い回す。

use std::{
    collections::HashMap,
    fmt, fs,
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime},
};

use jiff::Timestamp;
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use sha1::{Digest as _, Sha1};

use crate::{
    DataDir, Error, MainData, Result, Version, error::IoResultExt, factorio, fs_util, mods::info,
    mods::info::Dependency, shared,
};

const BASE_URL: &str = "https://mods.factorio.com";
const ASSETS_URL: &str = "https://assets-mod.factorio.com";
const USER_AGENT: &str = concat!("factorio-launcher/", env!("CARGO_PKG_VERSION"));

/// 一覧の JSON の大きさの上限（今は 5 MB ほど）。
const MAX_JSON: u64 = 100 * 1024 * 1024;
const MAX_THUMBNAIL: u64 = 10 * 1024 * 1024;

/// Mod の 1 つのバージョン。
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Release {
    pub version: Version,
    pub file_name: String,
    pub sha1: String,
    pub released_at: Timestamp,
    download_url: String,
    info_json: ReleaseInfo,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
struct ReleaseInfo {
    factorio_version: Version,
    /// `/full` で取ったときだけ入っている
    #[serde(default)]
    dependencies: Vec<String>,
}

impl Release {
    pub fn factorio_version(&self) -> Version {
        self.info_json.factorio_version
    }

    pub fn supports(&self, factorio: Version) -> bool {
        info::supports(self.info_json.factorio_version, factorio)
    }

    /// 依存関係。[`Portal::details`] で取ったものにだけ入っている。
    pub fn dependencies(&self) -> Vec<Dependency> {
        self.info_json
            .dependencies
            .iter()
            .filter_map(|d| d.parse().ok())
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn for_test(name: &str, version: &str, factorio: &str, deps: &[&str]) -> Self {
        Self {
            version: version.parse().unwrap(),
            file_name: format!("{name}_{version}.zip"),
            sha1: String::new(),
            released_at: Timestamp::UNIX_EPOCH,
            download_url: format!("/download/{name}/{version}"),
            info_json: ReleaseInfo {
                factorio_version: factorio.parse().unwrap(),
                dependencies: deps.iter().map(|d| (*d).to_owned()).collect(),
            },
        }
    }
}

/// 一覧の中の Mod。
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CatalogMod {
    pub name: String,
    pub title: String,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub downloads_count: u64,
    #[serde(default)]
    pub category: Option<String>,
    /// 指定した Factorio で使えるいちばん新しいもの
    pub latest_release: Release,
}

/// Mod の詳細。
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ModDetails {
    pub name: String,
    pub title: String,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub downloads_count: u64,
    #[serde(default)]
    pub thumbnail: Option<String>,
    /// 古い順
    #[serde(default, deserialize_with = "lenient_vec")]
    pub releases: Vec<Release>,
}

impl ModDetails {
    /// その Factorio で使えるいちばん新しいもの。
    pub fn latest_for(&self, factorio: Version) -> Option<&Release> {
        latest_for(&self.releases, factorio)
    }
}

fn latest_for(releases: &[Release], factorio: Version) -> Option<&Release> {
    releases
        .iter()
        .filter(|r| r.supports(factorio))
        .max_by_key(|r| r.version)
}

#[derive(Deserialize)]
struct Page<T: DeserializeOwned> {
    #[serde(deserialize_with = "lenient_vec")]
    results: Vec<T>,
}

#[derive(Deserialize)]
struct NameAndReleases {
    name: String,
    #[serde(default, deserialize_with = "lenient_vec")]
    releases: Vec<Release>,
}

/// 読めない要素だけを飛ばして読む（古い Mod の変わった値で全体が読めなくなるのを防ぐ）。
fn lenient_vec<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    deserializer: D,
) -> Result<Vec<T>, D::Error> {
    let values = Vec::<serde_json::Value>::deserialize(deserializer)?;
    Ok(values
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect())
}

/// Mod Portal の全 Mod の一覧。
#[derive(Clone, Debug)]
pub struct Catalog {
    pub mods: Vec<CatalogMod>,
    pub fetched_at: Option<Timestamp>,
}

/// 検索結果の並べ方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortBy {
    /// 検索語に合うもの順（検索語がなければダウンロード数順）
    #[default]
    Relevance,
    Updated,
    Name,
}

impl Catalog {
    /// 検索して、結果の添字を並べる。空白で区切った語をすべて含むものに絞る。
    pub fn search(&self, query: &str, category: Option<&str>, sort: SortBy) -> Vec<usize> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let mut hits: Vec<(u32, usize)> = self
            .mods
            .iter()
            .enumerate()
            .filter(|(_, m)| category.is_none_or(|c| m.category.as_deref() == Some(c)))
            .filter_map(|(i, m)| Some((match_score(m, &words)?, i)))
            .collect();
        let get = |i: usize| &self.mods[i];
        match sort {
            SortBy::Relevance => hits.sort_by(|(sa, a), (sb, b)| {
                sb.cmp(sa)
                    .then_with(|| get(*b).downloads_count.cmp(&get(*a).downloads_count))
            }),
            SortBy::Updated => {
                hits.sort_by_key(|(_, i)| std::cmp::Reverse(get(*i).latest_release.released_at))
            }
            SortBy::Name => hits.sort_by_cached_key(|(_, i)| get(*i).title.to_lowercase()),
        }
        hits.into_iter().map(|(_, i)| i).collect()
    }
}

/// 検索語との合い具合。どれかの語がどこにもなければ `None`。
fn match_score(m: &CatalogMod, words: &[String]) -> Option<u32> {
    if words.is_empty() {
        return Some(0);
    }
    let title = m.title.to_lowercase();
    let name = m.name.to_lowercase();
    let owner = m.owner.to_lowercase();
    let summary = m.summary.to_lowercase();
    let mut score = 0;
    for word in words {
        score += if title == *word || name == *word {
            100
        } else if title.starts_with(word) || name.starts_with(word) {
            40
        } else if title.contains(word) || name.contains(word) {
            20
        } else if owner.contains(word) {
            5
        } else if summary.contains(word) {
            1
        } else {
            return None;
        };
    }
    // 「krastorio 2」と「Krastorio 2」のように、語を分けても全体が一致するもの
    if title == words.join(" ") {
        score += 100;
    }
    Some(score)
}

/// Mod Portal のログイン情報。`player-data.json` にあるトークンで、パスワードではない。
#[derive(Clone, PartialEq, Eq)]
pub struct Credentials {
    pub username: String,
    token: String,
}

impl fmt::Debug for Credentials {
    /// トークンをログやエラーに出さない。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credentials")
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

impl Credentials {
    /// Factorio が書いた `player-data.json` のうち、新しいものから順に探す。
    pub fn find(data_dir: &DataDir, main: Option<&MainData>) -> Option<Self> {
        let mut files = vec![data_dir.shared_dir().join(shared::PLAYER_DATA)];
        files.extend(main.map(|m| m.dir().join(shared::PLAYER_DATA)));
        files.extend(factorio::steam_cloud_player_data());
        Self::find_in(files)
    }

    fn find_in(mut files: Vec<PathBuf>) -> Option<Self> {
        let modified = |p: &PathBuf| fs::metadata(p).and_then(|m| m.modified()).ok();
        files.sort_by_cached_key(|p| std::cmp::Reverse(modified(p)));
        files.iter().find_map(|p| Self::read(p))
    }

    fn read(path: &Path) -> Option<Self> {
        #[derive(Deserialize)]
        struct PlayerData {
            #[serde(rename = "service-username")]
            username: String,
            #[serde(rename = "service-token")]
            token: String,
        }
        let data: PlayerData = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        (!data.username.is_empty() && !data.token.is_empty()).then_some(Self {
            username: data.username,
            token: data.token,
        })
    }
}

/// Mod Portal のクライアント。複製しても接続は共有される。
#[derive(Clone, Debug)]
pub struct Portal {
    agent: ureq::Agent,
    base: String,
    assets: String,
    cache_dir: PathBuf,
}

impl Portal {
    pub fn new(cache_dir: impl Into<PathBuf>) -> Self {
        Self::with_urls(cache_dir, BASE_URL, ASSETS_URL)
    }

    fn with_urls(cache_dir: impl Into<PathBuf>, base: &str, assets: &str) -> Self {
        Self {
            agent: agent(),
            base: base.to_owned(),
            assets: assets.to_owned(),
            cache_dir: cache_dir.into(),
        }
    }

    /// Mod の詳細ページの URL。
    pub fn web_url(name: &str) -> String {
        format!("{BASE_URL}/mod/{}", encode(name))
    }

    /// その Factorio で使える Mod の一覧。`max_age` より新しいキャッシュがあればそれを使う。
    pub fn catalog(&self, factorio: Version, max_age: Duration) -> Result<Catalog> {
        let (major, minor) = factorio.major_minor();
        let file = self.cache_dir.join(format!("mods-{major}.{minor}.json"));
        let modified = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
        let is_fresh = modified(&file)
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age < max_age);
        if is_fresh
            && let Ok(bytes) = fs::read(&file)
            && let Ok(page) = serde_json::from_slice::<Page<CatalogMod>>(&bytes)
        {
            return Ok(Catalog {
                mods: page.results,
                fetched_at: modified(&file).and_then(|t| Timestamp::try_from(t).ok()),
            });
        }

        let what = "Mod の一覧の取得";
        let url = format!(
            "{}/api/mods?page_size=max&hide_deprecated=true&version={major}.{minor}",
            self.base
        );
        let bytes = self.get_bytes(&url, what, MAX_JSON)?;
        let page: Page<CatalogMod> = parse_json(&bytes, what)?;
        fs_util::write_atomic(&file, &bytes)?;
        Ok(Catalog {
            mods: page.results,
            fetched_at: Some(Timestamp::now()),
        })
    }

    /// Mod の詳細（すべてのリリースと依存関係）。
    pub fn details(&self, name: &str) -> Result<ModDetails> {
        let what = format!("{name} の情報の取得");
        let url = format!("{}/api/mods/{}/full", self.base, encode(name));
        let bytes = self.get_bytes(&url, &what, MAX_JSON).map_err(|e| {
            if is_not_found(&e) {
                Error::ModNotFound(name.to_owned())
            } else {
                e
            }
        })?;
        parse_json(&bytes, &what)
    }

    /// まとめて、その Factorio で使えるいちばん新しいバージョンを調べる。
    /// Mod Portal にないもの（自作の Mod など）は結果に入らない。
    pub fn latest_releases(
        &self,
        names: &[String],
        factorio: Version,
    ) -> Result<HashMap<String, Release>> {
        let what = "Mod の更新の確認";
        let mut latest = HashMap::new();
        // URL が長くなりすぎないよう分けて聞く
        for chunk in names.chunks(50) {
            let list: Vec<String> = chunk.iter().map(|n| encode(n)).collect();
            let url = format!(
                "{}/api/mods?page_size=max&namelist={}",
                self.base,
                list.join(",")
            );
            let bytes = self.get_bytes(&url, what, MAX_JSON)?;
            let page: Page<NameAndReleases> = parse_json(&bytes, what)?;
            latest.extend(page.results.into_iter().filter_map(|m| {
                let release = latest_for(&m.releases, factorio)?.clone();
                Some((m.name, release))
            }));
        }
        Ok(latest)
    }

    /// サムネイルの画像（PNG）。`path` は [`ModDetails::thumbnail`]。
    pub fn thumbnail(&self, path: &str) -> Result<Vec<u8>> {
        let url = format!("{}{path}", self.assets);
        self.get_bytes(&url, "サムネイルの取得", MAX_THUMBNAIL)
    }

    /// zip をダウンロードして SHA-1 を確かめ、`dest` に置く。
    ///
    /// `progress` には（受け取ったバイト数, 全体のバイト数）を渡す。`cancel` が真になったら中止する。
    pub fn download(
        &self,
        release: &Release,
        credentials: &Credentials,
        dest: &Path,
        progress: &dyn Fn(u64, Option<u64>),
        cancel: &AtomicBool,
    ) -> Result<()> {
        let what = format!("{} のダウンロード", release.file_name);
        let url = format!(
            "{}{}?username={}&token={}",
            self.base,
            release.download_url,
            encode(&credentials.username),
            encode(&credentials.token)
        );
        let response = self.agent.get(&url).call().map_err(|e| match e {
            ureq::Error::StatusCode(401 | 403) => Error::LoginRejected,
            e => network_error(&what, &e),
        })?;
        // トークンが無効だと、エラーではなくログイン画面の HTML が返ってくることがある
        let is_html = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("text/html"));
        if is_html {
            return Err(Error::LoginRejected);
        }

        let body = response.into_body();
        let total = body.content_length();
        let part = dest.with_added_extension(crate::mods::cache::PART_EXTENSION);
        if let Some(parent) = part.parent() {
            fs::create_dir_all(parent).at(parent)?;
        }
        let result = save_body(body, &part, total, progress, cancel, &what);
        let verified = result.and_then(|sha1| {
            if release.sha1.eq_ignore_ascii_case(&sha1) {
                fs::rename(&part, dest).at(dest)
            } else {
                Err(Error::ChecksumMismatch(release.file_name.clone()))
            }
        });
        if verified.is_err() {
            let _ = fs_util::remove_file_if_exists(&part);
        }
        verified
    }

    fn get_bytes(&self, url: &str, what: &str, limit: u64) -> Result<Vec<u8>> {
        get_bytes(&self.agent, url, what, limit)
    }
}

/// 見つからないときのメッセージ（[`is_not_found`] で見分けるのにも使う）。
const NOT_FOUND: &str = "見つかりません（404）";

/// [`get_bytes`] のエラーが 404 か。
pub(crate) fn is_not_found(error: &Error) -> bool {
    matches!(error, Error::Network { message, .. } if message == NOT_FOUND)
}

pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .build()
        .into()
}

pub(crate) fn get_bytes(agent: &ureq::Agent, url: &str, what: &str, limit: u64) -> Result<Vec<u8>> {
    agent
        .get(url)
        .call()
        .and_then(|response| {
            response
                .into_body()
                .into_with_config()
                .limit(limit)
                .read_to_vec()
        })
        .map_err(|e| network_error(what, &e))
}

pub(crate) fn parse_json<T: DeserializeOwned>(bytes: &[u8], what: &str) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|e| Error::Network {
        what: what.to_owned(),
        message: format!("応答を読み取れません（{e}）"),
    })
}

/// 通信のエラーを見せられる文にする。URL にはトークンが入ることがあるので、URL は載せない。
fn network_error(what: &str, error: &ureq::Error) -> Error {
    let message = match error {
        ureq::Error::StatusCode(404) => NOT_FOUND.to_owned(),
        ureq::Error::StatusCode(code) => format!("サーバーがエラーを返しました（{code}）"),
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => {
            "サーバーに接続できません。ネットワークを確認してください".to_owned()
        }
        ureq::Error::Timeout(_) => "時間内に応答がありませんでした".to_owned(),
        ureq::Error::Io(e) => e.to_string(),
        _ => "通信に失敗しました".to_owned(),
    };
    Error::Network {
        what: what.to_owned(),
        message,
    }
}

/// 本文をファイルに書きながら SHA-1 を計算する。
fn save_body(
    body: ureq::Body,
    part: &Path,
    total: Option<u64>,
    progress: &dyn Fn(u64, Option<u64>),
    cancel: &AtomicBool,
    what: &str,
) -> Result<String> {
    let mut reader = body.into_reader();
    let mut file = fs::File::create(part).at(part)?;
    let mut hasher = Sha1::new();
    let mut received = 0;
    let mut buffer = vec![0; 64 * 1024];
    progress(0, total);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let n = reader.read(&mut buffer).map_err(|e| Error::Network {
            what: what.to_owned(),
            message: e.to_string(),
        })?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        file.write_all(&buffer[..n]).at(part)?;
        received += n as u64;
        progress(received, total);
    }
    Ok(hex(&hasher.finalize()))
}

/// ファイルの SHA-1（16 進）。
pub(crate) fn file_sha1(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).at(path)?;
    let mut hasher = Sha1::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let n = file.read(&mut buffer).at(path)?;
        if n == 0 {
            return Ok(hex(&hasher.finalize()));
        }
        hasher.update(&buffer[..n]);
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// URL の一部として使えるよう、英数字と `-_.~` 以外を `%XX` にする。
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod test_server {
    use std::{
        io::{BufRead as _, BufReader, Write as _},
        net::TcpListener,
        sync::{Arc, Mutex},
    };

    /// 決まったパスに決まった応答を返すだけの HTTP サーバー。
    pub struct TestServer {
        pub url: String,
        /// 受け取ったリクエストのパス
        pub requests: Arc<Mutex<Vec<String>>>,
    }

    impl TestServer {
        /// `routes` は（パスの先頭, ステータス, Content-Type, 本文）。
        pub fn start(routes: Vec<(String, u16, &'static str, Vec<u8>)>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let requests = Arc::new(Mutex::new(Vec::new()));
            let log = Arc::clone(&requests);
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { continue };
                    let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                    let Some(Ok(request)) = lines.next() else {
                        continue;
                    };
                    for line in lines.by_ref() {
                        if line.is_ok_and(|l| l.is_empty()) {
                            break;
                        }
                    }
                    let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
                    let (status, kind, body) = routes
                        .iter()
                        .find(|(prefix, ..)| path.starts_with(prefix.as_str()))
                        .map_or((404, "text/plain", &[][..]), |(_, s, k, b)| {
                            (*s, *k, b.as_slice())
                        });
                    log.lock().unwrap().push(path);
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(body);
                }
            });
            Self { url, requests }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{test_server::TestServer, *};
    use std::sync::Mutex;

    const V21: Version = Version::new(2, 1, 25);

    fn release_json(name: &str, version: &str, factorio: &str) -> serde_json::Value {
        serde_json::json!({
            "version": version, "file_name": format!("{name}_{version}.zip"),
            "sha1": "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d",
            "released_at": "2026-10-15T18:51:40.968000Z",
            "download_url": format!("/download/{name}/0123"),
            "info_json": { "factorio_version": factorio },
        })
    }

    fn catalog_mod(name: &str, title: &str, downloads: u64) -> CatalogMod {
        CatalogMod {
            name: name.into(),
            title: title.into(),
            owner: "someone".into(),
            summary: format!("{title} adds belts"),
            downloads_count: downloads,
            category: Some("content".into()),
            latest_release: Release::for_test(name, "1.0.0", "2.1", &[]),
        }
    }

    fn portal(server: &TestServer, dir: &Path) -> Portal {
        Portal::with_urls(dir, &server.url, &server.url)
    }

    #[test]
    fn search_ranks_title_matches_first() {
        let catalog = Catalog {
            mods: vec![
                catalog_mod("Krastorio2Assets", "Krastorio 2 Assets", 900),
                catalog_mod("Krastorio2", "Krastorio 2", 100),
                catalog_mod("other", "Other", 5000),
            ],
            fetched_at: None,
        };
        let names = |q: &str, sort| -> Vec<&str> {
            catalog
                .search(q, None, sort)
                .into_iter()
                .map(|i| catalog.mods[i].name.as_str())
                .collect()
        };
        assert_eq!(
            names("krastorio 2", SortBy::Relevance),
            ["Krastorio2", "Krastorio2Assets"]
        );
        // 検索語がなければダウンロード数順
        assert_eq!(names("", SortBy::Relevance)[0], "other");
        assert_eq!(names("belts", SortBy::Name)[0], "Krastorio2");
        assert!(names("krastorio nothing", SortBy::Relevance).is_empty());
        assert!(
            catalog
                .search("", Some("overhaul"), SortBy::Name)
                .is_empty()
        );
    }

    #[test]
    fn catalog_is_cached_and_bad_entries_are_skipped() {
        let body = serde_json::json!({ "results": [
            { "name": "flib", "title": "Factorio Library", "owner": "raiguard", "summary": "",
              "downloads_count": 3, "category": "internal",
              "latest_release": release_json("flib", "0.17.2", "2.1") },
            { "name": "broken", "title": "Broken", "latest_release": null },
        ]});
        let server = TestServer::start(vec![(
            "/api/mods?".into(),
            200,
            "application/json",
            body.to_string().into_bytes(),
        )]);
        let tmp = tempfile::tempdir().unwrap();
        let portal = portal(&server, tmp.path());
        let hour = Duration::from_secs(3600);
        for _ in 0..2 {
            let catalog = portal.catalog(V21, hour).unwrap();
            assert_eq!(catalog.mods.len(), 1);
            assert_eq!(catalog.mods[0].name, "flib");
        }
        assert_eq!(server.requests.lock().unwrap().len(), 1, "2 回目は読み直し");
        portal.catalog(V21, Duration::ZERO).unwrap();
        let requests = server.requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].contains("version=2.1"));
    }

    #[test]
    fn latest_release_matches_factorio_version() {
        let body = serde_json::json!({ "results": [{ "name": "flib", "releases": [
            release_json("flib", "0.16.0", "2.0"),
            release_json("flib", "0.17.10", "2.1"),
            release_json("flib", "0.17.2", "2.1"),
            release_json("flib", "0.18.0", "2.2"),
        ]}]});
        let server = TestServer::start(vec![(
            "/api/mods?".into(),
            200,
            "application/json",
            body.to_string().into_bytes(),
        )]);
        let tmp = tempfile::tempdir().unwrap();
        let latest = portal(&server, tmp.path())
            .latest_releases(&["flib".into(), "Flow Control".into()], V21)
            .unwrap();
        assert_eq!(latest.len(), 1);
        assert_eq!(latest["flib"].version, Version::new(0, 17, 10));
        assert!(server.requests.lock().unwrap()[0].contains("namelist=flib,Flow%20Control"));
    }

    #[test]
    fn unknown_mod_is_not_found() {
        let server = TestServer::start(Vec::new());
        let tmp = tempfile::tempdir().unwrap();
        assert!(matches!(
            portal(&server, tmp.path()).details("nothing"),
            Err(Error::ModNotFound(name)) if name == "nothing"
        ));
    }

    fn credentials() -> Credentials {
        Credentials {
            username: "test user".into(),
            token: "secret".into(),
        }
    }

    #[test]
    fn download_verifies_sha1() {
        let server = TestServer::start(vec![
            (
                "/download/good".into(),
                200,
                "application/zip",
                b"hello".to_vec(),
            ),
            (
                "/download/bad".into(),
                200,
                "application/zip",
                b"broken".to_vec(),
            ),
            (
                "/download/login".into(),
                200,
                "text/html; charset=utf-8",
                b"<html>".to_vec(),
            ),
            (
                "/download/denied".into(),
                403,
                "application/json",
                b"{}".to_vec(),
            ),
        ]);
        let tmp = tempfile::tempdir().unwrap();
        let portal = portal(&server, tmp.path());
        let run = |name: &str, cancel: bool| {
            let release: Release =
                serde_json::from_value(release_json(name, "1.0.0", "2.1")).unwrap();
            let dest = tmp.path().join(&release.file_name);
            let seen = Mutex::new(Vec::new());
            let result = portal.download(
                &release,
                &credentials(),
                &dest,
                &|n, total| seen.lock().unwrap().push((n, total)),
                &AtomicBool::new(cancel),
            );
            assert!(!tmp.path().join(format!("{name}_1.0.0.zip.part")).exists());
            (result, dest, seen.into_inner().unwrap())
        };

        let (result, dest, seen) = run("good", false);
        result.unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"hello");
        assert_eq!(
            file_sha1(&dest).unwrap(),
            "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d"
        );
        assert_eq!(seen.last(), Some(&(5, Some(5))));
        assert!(server.requests.lock().unwrap()[0].ends_with("?username=test%20user&token=secret"));

        let (result, dest, _) = run("bad", false);
        assert!(matches!(result, Err(Error::ChecksumMismatch(_))));
        assert!(!dest.exists());
        assert!(matches!(run("login", false).0, Err(Error::LoginRejected)));
        assert!(matches!(run("denied", false).0, Err(Error::LoginRejected)));
        assert!(matches!(run("good", true).0, Err(Error::Cancelled)));
        // 失敗の説明にトークンを出さない
        let error = run("missing", false).0.unwrap_err();
        assert!(!format!("{error} {error:?}").contains("secret"));
    }

    #[test]
    fn credentials_come_from_the_newest_file_with_a_token() {
        let tmp = tempfile::tempdir().unwrap();
        let write = |name: &str, json: &str, age: u64| {
            let path = tmp.path().join(name);
            fs::write(&path, json).unwrap();
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(SystemTime::now() - Duration::from_secs(age))
                .unwrap();
            path
        };
        let old = r#"{"service-username":"old","service-token":"t1"}"#;
        let new = r#"{"service-username":"new","service-token":"t2"}"#;
        let files = vec![
            write("a", old, 100),
            write("b", new, 50),
            write("c", r#"{"service-username":"","service-token":""}"#, 10),
            write("d", r#"{"tips":{}}"#, 5),
            tmp.path().join("none"),
        ];
        let found = Credentials::find_in(files).unwrap();
        assert_eq!(found.username, "new");
        assert!(!format!("{found:?}").contains("t2"));
        assert!(Credentials::find_in(Vec::new()).is_none());
    }

    #[test]
    fn encode_for_urls() {
        assert_eq!(encode("Flow Control"), "Flow%20Control");
        assert_eq!(encode("a&b/é"), "a%26b%2F%C3%A9");
    }
}
