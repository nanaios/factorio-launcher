//! `mod-list.json`（Mod の有効/無効）の読み書き。

use std::{fs, path::Path};

use serde::{Deserialize, Serialize};

use crate::{Error, Result, error::IoResultExt, fs_util};

pub const FILE_NAME: &str = "mod-list.json";

/// `mod-list.json` の中身。知らない項目は残して書き戻す。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModList {
    #[serde(default)]
    mods: Vec<Entry>,
    #[serde(flatten)]
    other: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Entry {
    name: String,
    enabled: bool,
    /// 同じ Mod の複数のバージョンが入っているときに、使うものを指す。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    version: Option<String>,
    #[serde(flatten)]
    other: serde_json::Map<String, serde_json::Value>,
}

impl ModList {
    /// ファイルがなければ空。
    pub fn load(path: &Path) -> Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e).at(path),
        };
        serde_json::from_str(&text).map_err(|e| Error::Parse {
            path: path.to_owned(),
            message: e.to_string(),
        })
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let mut text = serde_json::to_string_pretty(self).map_err(|e| Error::Parse {
            path: path.to_owned(),
            message: e.to_string(),
        })?;
        text.push('\n');
        fs_util::write_atomic(path, text.as_bytes())
    }

    /// 有効か。載っていない Mod は、Factorio が次の起動で有効として足すので `true`。
    pub fn is_enabled(&self, name: &str) -> bool {
        self.entry(name).is_none_or(|e| e.enabled)
    }

    pub fn set_enabled(&mut self, name: &str, enabled: bool) {
        match self.mods.iter_mut().find(|e| e.name == name) {
            Some(entry) => entry.enabled = enabled,
            None => self.mods.push(Entry {
                name: name.to_owned(),
                enabled,
                version: None,
                other: serde_json::Map::new(),
            }),
        }
    }

    /// 使うバージョンの指定。
    pub fn pinned_version(&self, name: &str) -> Option<&str> {
        self.entry(name)?.version.as_deref()
    }

    pub fn clear_pinned_version(&mut self, name: &str) {
        if let Some(entry) = self.mods.iter_mut().find(|e| e.name == name) {
            entry.version = None;
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.mods.retain(|e| e.name != name);
    }

    fn entry(&self, name: &str) -> Option<&Entry> {
        self.mods.iter().find(|e| e.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_unknown_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(FILE_NAME);
        fs::write(
            &path,
            r#"{"mods":[{"name":"base","enabled":true},
                {"name":"flib","enabled":false,"version":"0.16.0","future":1}],"x":2}"#,
        )
        .unwrap();
        let mut list = ModList::load(&path).unwrap();
        assert!(list.is_enabled("base"));
        assert!(!list.is_enabled("flib"));
        assert!(list.is_enabled("not-listed"));
        assert_eq!(list.pinned_version("flib"), Some("0.16.0"));

        list.set_enabled("flib", true);
        list.set_enabled("new", false);
        list.clear_pinned_version("flib");
        list.save(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"future\": 1") && text.contains("\"x\": 2"));
        let loaded = ModList::load(&path).unwrap();
        assert_eq!(loaded, list);
        assert!(loaded.is_enabled("flib") && !loaded.is_enabled("new"));
    }

    #[test]
    fn missing_and_broken_files() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(FILE_NAME);
        assert_eq!(ModList::load(&path).unwrap(), ModList::default());
        fs::write(&path, "{").unwrap();
        assert!(matches!(ModList::load(&path), Err(Error::Parse { .. })));
    }
}
