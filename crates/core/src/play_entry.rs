//! 遊ぶ先。手元のセーブと外部サーバーを、同じ一覧で同じように扱うための型。

use jiff::Timestamp;

use crate::{LaunchTarget, Profile, Result, SaveFile, Server};

/// プロファイルで遊ぶ先の 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayEntry {
    Save(SaveFile),
    Server(Server),
}

impl PlayEntry {
    pub fn name(&self) -> &str {
        match self {
            Self::Save(save) => &save.name,
            Self::Server(server) => &server.name,
        }
    }

    /// 最後に遊んだ日時。セーブは保存した日時、サーバーはつないだ日時（まだなら登録した日時）。
    pub fn time(&self) -> Option<Timestamp> {
        match self {
            Self::Save(save) => save.modified,
            Self::Server(server) => Some(server.time()),
        }
    }

    /// ここから始めるための起動のしかた。
    pub fn target(&self) -> LaunchTarget {
        match self {
            Self::Save(save) => LaunchTarget::Save(save.path.clone()),
            Self::Server(server) => LaunchTarget::Server(server.clone()),
        }
    }
}

impl Profile {
    /// セーブとサーバーを合わせて、最後に遊んだ順に並べる。先頭が「続きから」の始まる先になる。
    pub fn play_entries(&self) -> Result<Vec<PlayEntry>> {
        let mut entries: Vec<PlayEntry> = self.saves()?.into_iter().map(PlayEntry::Save).collect();
        entries.extend(self.meta.servers.iter().cloned().map(PlayEntry::Server));
        entries.sort_by(|a, b| b.time().cmp(&a.time()).then_with(|| a.name().cmp(b.name())));
        Ok(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ProfileStore;
    use std::{
        fs,
        time::{Duration, SystemTime},
    };

    #[test]
    fn saves_and_servers_are_sorted_together() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(tmp.path().join("profiles"));
        let mut profile = store.create("Vanilla").unwrap();
        let now = SystemTime::now();
        let hours_ago = |h: u64| now - Duration::from_secs(h * 3600);
        for (name, hours) in [("new", 1), ("old", 10)] {
            let path = profile.saves_dir().join(format!("{name}.zip"));
            fs::write(&path, b"save").unwrap();
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(hours_ago(hours))
                .unwrap();
        }
        let mut played = Server::new("played", "a.example.com", "").unwrap();
        played.last_played_at = Some(hours_ago(5).try_into().unwrap());
        store.add_server(&mut profile, played).unwrap();
        let names = |profile: &Profile| -> Vec<String> {
            let entries = profile.play_entries().unwrap();
            entries.iter().map(|e| e.name().to_owned()).collect()
        };
        assert_eq!(names(&profile), ["new", "played", "old"]);

        // 登録したばかりのものは先頭に来る
        let added = Server::new("added", "b.example.com", "").unwrap();
        store.add_server(&mut profile, added.clone()).unwrap();
        assert_eq!(names(&profile), ["added", "new", "played", "old"]);
        let entries = profile.play_entries().unwrap();
        assert_eq!(entries[0].target(), LaunchTarget::Server(added));
        assert!(
            matches!(entries[1].target(), LaunchTarget::Save(path) if path.ends_with("new.zip"))
        );
    }
}
