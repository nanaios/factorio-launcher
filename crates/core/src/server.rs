//! 外部サーバー（ほかの人や自分が立てているマルチプレイのサーバー）の登録。
//!
//! サーバーも Mod の構成と組になるので、セーブと同じくプロファイルごとに持つ（`profile.toml` の `[[servers]]`）。
//! つなぐときは `--mp-connect` を渡す（`launch.rs`）。Mod が違うときは Factorio がつなぐときに気付いて、
//! サーバーに合わせるかどうかを聞くので、ここでは Mod を扱わない。

use std::{fmt, fs, net::Ipv6Addr, path::PathBuf};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{DataDir, Error, MainData, Profile, ProfileStore, Result, profile, shared};

/// 登録したサーバー。プロファイルの中ではアドレスで見分ける。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub name: String,
    /// `ホスト` か `ホスト:ポート`。ポートを省くと Factorio が既定の 34197 を使う
    pub address: String,
    /// サーバーのパスワード（factorio.com のものではない）。なければ空
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub password: String,
    pub added_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_played_at: Option<Timestamp>,
}

impl fmt::Debug for Server {
    /// パスワードをログやエラーに出さない。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Server")
            .field("name", &self.name)
            .field("address", &self.address)
            .field("has_password", &!self.password.is_empty())
            .finish_non_exhaustive()
    }
}

impl Server {
    /// 入力を確かめて作る。名前が空ならアドレスを名前にする。
    pub fn new(name: &str, address: &str, password: &str) -> Result<Self> {
        let address = validate_address(address)?;
        let name = if name.trim().is_empty() {
            address.clone()
        } else {
            profile::validate_name(name)?
        };
        Ok(Self {
            name,
            address,
            password: password.to_owned(),
            added_at: Timestamp::now(),
            last_played_at: None,
        })
    }

    /// ほかのプロファイルに登録するためのコピー。つないだ日時は引き継がない。
    pub fn copy(&self) -> Result<Self> {
        Self::new(&self.name, &self.address, &self.password)
    }

    /// 一覧での並び順に使う日時。つないだことがなければ、登録した日時。
    pub fn time(&self) -> Timestamp {
        self.last_played_at.unwrap_or(self.added_at)
    }

    fn is_at(&self, address: &str) -> bool {
        self.address.eq_ignore_ascii_case(address)
    }
}

/// アドレスの形を確かめ、前後の空白を取る。つながるかどうかは確かめない。
pub fn validate_address(address: &str) -> Result<String> {
    let address = address.trim();
    is_valid_address(address)
        .then(|| address.to_owned())
        .ok_or_else(|| Error::InvalidServerAddress(address.to_owned()))
}

fn is_valid_address(address: &str) -> bool {
    // ポートのない IPv6
    if address.parse::<Ipv6Addr>().is_ok() {
        return true;
    }
    // [IPv6] か [IPv6]:ポート
    if let Some(rest) = address.strip_prefix('[') {
        return rest.split_once(']').is_some_and(|(host, port)| {
            host.parse::<Ipv6Addr>().is_ok()
                && (port.is_empty() || port.strip_prefix(':').is_some_and(is_valid_port))
        });
    }
    let (host, port) = match address.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (address, None),
    };
    // `-` で始まるものは、Factorio にほかの引数として読まれかねないので弾く
    !host.is_empty()
        && !host.starts_with('-')
        && host
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '.' | '_'))
        && port.is_none_or(is_valid_port)
}

fn is_valid_port(port: &str) -> bool {
    port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|n| n != 0)
}

impl ProfileStore {
    /// サーバーを登録する。同じアドレスのものがあればエラーにする。
    pub fn add_server(&self, profile: &mut Profile, server: Server) -> Result<()> {
        if let Some(existing) = find(profile, &server.address) {
            return Err(Error::ServerExists(existing.name.clone()));
        }
        profile.meta.servers.push(server);
        profile.save_meta()
    }

    /// `address` のサーバーの名前・アドレス・パスワードを変える。つないだ日時は残す。
    pub fn update_server(
        &self,
        profile: &mut Profile,
        address: &str,
        changed: Server,
    ) -> Result<()> {
        if !changed.is_at(address)
            && let Some(existing) = find(profile, &changed.address)
        {
            return Err(Error::ServerExists(existing.name.clone()));
        }
        let server =
            find_mut(profile, address).ok_or_else(|| Error::ServerNotFound(address.to_owned()))?;
        *server = Server {
            added_at: server.added_at,
            last_played_at: server.last_played_at,
            ..changed
        };
        profile.save_meta()
    }

    /// 登録を消す。
    pub fn remove_server(&self, profile: &mut Profile, address: &str) -> Result<()> {
        profile.meta.servers.retain(|s| !s.is_at(address));
        profile.save_meta()
    }
}

fn find<'a>(profile: &'a Profile, address: &str) -> Option<&'a Server> {
    profile.meta.servers.iter().find(|s| s.is_at(address))
}

pub(crate) fn find_mut<'a>(profile: &'a mut Profile, address: &str) -> Option<&'a mut Server> {
    profile.meta.servers.iter_mut().find(|s| s.is_at(address))
}

/// Factorio で最近つないだサーバーのアドレス。登録するときの候補にする。
pub fn recent_addresses(data_dir: &DataDir, main: Option<&MainData>) -> Vec<String> {
    recent_in(shared::player_data_files(data_dir, main))
}

/// 新しい `player-data.json` のものから順に、重なりを除いて並べる。
fn recent_in(mut files: Vec<PathBuf>) -> Vec<String> {
    #[derive(Deserialize)]
    struct PlayerData {
        #[serde(default, rename = "latest-multiplayer-connections")]
        connections: Vec<Connection>,
    }
    #[derive(Deserialize)]
    struct Connection {
        address: String,
    }

    shared::sort_newest_first(&mut files);
    let mut addresses: Vec<String> = Vec::new();
    let connections = files
        .iter()
        .filter_map(|path| serde_json::from_slice::<PlayerData>(&fs::read(path).ok()?).ok())
        .flat_map(|data| data.connections);
    for connection in connections {
        // ほかの形（Steam のフレンドのゲームなど）が入っていても、登録できるものだけを出す
        if let Ok(address) = validate_address(&connection.address)
            && !addresses.iter().any(|a| a.eq_ignore_ascii_case(&address))
        {
            addresses.push(address);
        }
    }
    addresses
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, ProfileStore) {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(tmp.path().join("profiles"));
        (tmp, store)
    }

    #[test]
    fn addresses() {
        for ok in [
            "example.com",
            " example.com:34197 ",
            "192.168.0.10:34198",
            "my_server-1.local",
            "::1",
            "[2001:db8::1]",
            "[2001:db8::1]:34197",
        ] {
            assert_eq!(validate_address(ok).unwrap(), ok.trim(), "{ok}");
        }
        for bad in [
            "",
            "  ",
            ":34197",
            "example.com:",
            "example.com:0",
            "example.com:70000",
            "example.com:+80",
            "example.com:34197:1",
            "http://example.com",
            "my server",
            "--rcon-port",
            "[2001:db8::1",
            "[example.com]:1",
        ] {
            assert!(
                matches!(validate_address(bad), Err(Error::InvalidServerAddress(_))),
                "{bad}"
            );
        }
    }

    #[test]
    fn name_defaults_to_address_and_password_is_hidden() {
        let server = Server::new(" ", "example.com:34197", "hunter2").unwrap();
        assert_eq!(server.name, "example.com:34197");
        assert!(!format!("{server:?}").contains("hunter2"));
        assert!(Server::new(&"あ".repeat(100), "example.com", "").is_err());
    }

    #[test]
    fn add_update_and_remove() {
        let (_tmp, store) = store();
        let mut profile = store.create("Vanilla").unwrap();
        let server = |name: &str, address: &str| Server::new(name, address, "pw").unwrap();
        store
            .add_server(&mut profile, server("A", "a.example.com"))
            .unwrap();
        store
            .add_server(&mut profile, server("B", "b.example.com"))
            .unwrap();
        assert!(matches!(
            store.add_server(&mut profile, server("A2", "A.Example.com")),
            Err(Error::ServerExists(name)) if name == "A"
        ));

        let played = Timestamp::now();
        find_mut(&mut profile, "a.example.com")
            .unwrap()
            .last_played_at = Some(played);
        store
            .update_server(
                &mut profile,
                "a.example.com",
                server("A!", "a.example.com:1"),
            )
            .unwrap();
        assert!(matches!(
            store.update_server(
                &mut profile,
                "a.example.com:1",
                server("A", "b.example.com")
            ),
            Err(Error::ServerExists(_))
        ));
        assert!(matches!(
            store.update_server(&mut profile, "c.example.com", server("C", "c.example.com")),
            Err(Error::ServerNotFound(_))
        ));

        // ファイルから読み直しても同じ
        let loaded = store.get(&profile.id).unwrap();
        assert_eq!(loaded.meta.servers, profile.meta.servers);
        assert_eq!(loaded.meta.servers[0].name, "A!");
        assert_eq!(loaded.meta.servers[0].password, "pw");
        assert_eq!(loaded.meta.servers[0].last_played_at, Some(played));

        store
            .remove_server(&mut profile, "a.example.com:1")
            .unwrap();
        let servers = store.get(&profile.id).unwrap().meta.servers;
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].name, "B");
    }

    #[test]
    fn recent_addresses_are_merged() {
        let tmp = tempfile::tempdir().unwrap();
        let write = |name: &str, json: &str, age: u64| {
            let path = tmp.path().join(name);
            fs::write(&path, json).unwrap();
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(age))
                .unwrap();
            path
        };
        let old = r#"{"latest-multiplayer-connections":[{"address":"old:1"},{"address":"B:2"}]}"#;
        let new = r#"{"latest-multiplayer-connections":[{"address":"a:1"},{"address":"b:2"},{"address":"not valid"}]}"#;
        let files = vec![
            write("old", old, 100),
            write("new", new, 50),
            write("none", r#"{"tips":{}}"#, 10),
            tmp.path().join("missing"),
        ];
        assert_eq!(recent_in(files), ["a:1", "b:2", "old:1"]);
    }
}
