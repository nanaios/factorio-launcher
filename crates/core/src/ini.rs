//! Factorio の `config.ini` を、コメントや知らない項目を残したまま書き換える。
//!
//! Factorio の ini は `[section]` と `key=value`、行頭が `;` か `#` のコメントだけでできている。

/// 行のまま持った ini。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Ini {
    lines: Vec<String>,
}

impl Ini {
    pub fn parse(text: &str) -> Self {
        Self {
            lines: text
                .trim_start_matches('\u{feff}')
                .lines()
                .map(str::to_owned)
                .collect(),
        }
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        let range = self.section_range(section)?;
        self.lines[range].iter().find_map(|line| {
            let (k, v) = split_entry(line)?;
            (k == key).then_some(v)
        })
    }

    /// 値を書き換える。項目がなければセクションの先頭に、セクションがなければ末尾に足す。
    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let entry = format!("{key}={value}");
        let Some(range) = self.section_range(section) else {
            if self.lines.last().is_some_and(|l| !l.trim().is_empty()) {
                self.lines.push(String::new());
            }
            self.lines.push(format!("[{section}]"));
            self.lines.push(entry);
            return;
        };
        match self.find_entry(range.clone(), key) {
            Some(i) => self.lines[i] = entry,
            None => self.lines.insert(range.start, entry),
        }
    }

    pub fn remove(&mut self, section: &str, key: &str) {
        if let Some(range) = self.section_range(section)
            && let Some(i) = self.find_entry(range, key)
        {
            self.lines.remove(i);
        }
    }

    /// セクションの中身（見出しの次の行から、次の見出しの前まで）。
    fn section_range(&self, section: &str) -> Option<std::ops::Range<usize>> {
        let header = self
            .lines
            .iter()
            .position(|line| section_name(line) == Some(section))?;
        let start = header + 1;
        let len = self.lines[start..]
            .iter()
            .position(|line| section_name(line).is_some())
            .unwrap_or(self.lines.len() - start);
        Some(start..start + len)
    }

    fn find_entry(&self, range: std::ops::Range<usize>, key: &str) -> Option<usize> {
        range
            .into_iter()
            .find(|&i| split_entry(&self.lines[i]).is_some_and(|(k, _)| k == key))
    }
}

impl std::fmt::Display for Ini {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for line in &self.lines {
            writeln!(f, "{line}")?;
        }
        Ok(())
    }
}

fn section_name(line: &str) -> Option<&str> {
    line.trim().strip_prefix('[')?.strip_suffix(']')
}

fn split_entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.starts_with([';', '#']) {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "; version=13\r\n[path]\r\nread-data=__PATH__system-read-data__\r\n\
                          write-data=__PATH__system-write-data__\r\n\r\n[other]\r\n; autosave-interval=5\r\n";

    #[test]
    fn reads_values_and_ignores_comments() {
        let ini = Ini::parse(SAMPLE);
        assert_eq!(
            ini.get("path", "write-data"),
            Some("__PATH__system-write-data__")
        );
        assert_eq!(ini.get("other", "autosave-interval"), None);
        assert_eq!(ini.get("none", "x"), None);
    }

    #[test]
    fn set_replaces_inserts_and_adds_section() {
        let mut ini = Ini::parse(SAMPLE);
        ini.set("path", "write-data", r"C:\data");
        ini.set("other", "autosave-interval", "10");
        ini.set("new", "a", "1");
        assert_eq!(ini.get("path", "write-data"), Some(r"C:\data"));
        assert_eq!(
            ini.get("path", "read-data"),
            Some("__PATH__system-read-data__")
        );
        assert_eq!(ini.get("other", "autosave-interval"), Some("10"));
        assert_eq!(ini.get("new", "a"), Some("1"));
        // コメントは残る
        let text = ini.to_string();
        assert!(text.starts_with("; version=13\n"));
        assert!(text.contains("; autosave-interval=5"));
        assert_eq!(text.matches("write-data").count(), 1);
    }

    #[test]
    fn set_on_empty_text() {
        let mut ini = Ini::parse("");
        ini.set("path", "write-data", "x");
        assert_eq!(ini.to_string(), "[path]\nwrite-data=x\n");
    }

    #[test]
    fn remove_deletes_only_the_entry() {
        let mut ini = Ini::parse(SAMPLE);
        ini.remove("path", "read-data");
        assert_eq!(ini.get("path", "read-data"), None);
        assert!(ini.get("path", "write-data").is_some());
    }
}
