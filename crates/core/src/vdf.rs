//! Steam の KeyValues（`.vdf`）テキスト形式の最小限の読み取り。
//!
//! `libraryfolders.vdf` からライブラリのパスを拾うためだけに使う。
//! `#include` や `[$WIN32]` のような条件式は扱わない（条件式は読み飛ばす）。

/// KeyValues の値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Str(String),
    Object(Vec<(String, Value)>),
}

impl Value {
    /// オブジェクトの中から最初に見つかったキーの値を返す。
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(entries) => entries
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Value::Str(_) => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            Value::Object(_) => None,
        }
    }

    pub fn entries(&self) -> &[(String, Value)] {
        match self {
            Value::Object(entries) => entries,
            Value::Str(_) => &[],
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Token {
    Str(String),
    Open,
    Close,
    Condition,
}

fn tokenize(text: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        match c {
            c if c.is_whitespace() => {
                chars.next();
            }
            '/' => {
                chars.next();
                if chars.peek() == Some(&'/') {
                    // 行コメント
                    for c in chars.by_ref() {
                        if c == '\n' {
                            break;
                        }
                    }
                } else {
                    return Err("「/」の後に「/」がありません".into());
                }
            }
            '{' => {
                chars.next();
                tokens.push(Token::Open);
            }
            '}' => {
                chars.next();
                tokens.push(Token::Close);
            }
            '[' => {
                for c in chars.by_ref() {
                    if c == ']' {
                        break;
                    }
                }
                tokens.push(Token::Condition);
            }
            '"' => {
                chars.next();
                let mut s = String::new();
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(other) => s.push(other),
                            None => return Err("文字列が閉じられていません".into()),
                        },
                        Some(other) => s.push(other),
                        None => return Err("文字列が閉じられていません".into()),
                    }
                }
                tokens.push(Token::Str(s));
            }
            _ => {
                let mut s = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_whitespace() || matches!(c, '{' | '}' | '"') {
                        break;
                    }
                    s.push(c);
                    chars.next();
                }
                tokens.push(Token::Str(s));
            }
        }
    }
    Ok(tokens)
}

/// テキスト全体を読み、最上位のキーと値の並びを 1 つのオブジェクトとして返す。
pub fn parse(text: &str) -> Result<Value, String> {
    let tokens = tokenize(text)?;
    let mut iter = tokens.into_iter().filter(|t| *t != Token::Condition);
    let entries = parse_entries(&mut iter, true)?;
    Ok(Value::Object(entries))
}

fn parse_entries(
    iter: &mut impl Iterator<Item = Token>,
    top_level: bool,
) -> Result<Vec<(String, Value)>, String> {
    let mut entries = Vec::new();
    loop {
        let key = match iter.next() {
            Some(Token::Str(key)) => key,
            Some(Token::Close) if !top_level => return Ok(entries),
            None if top_level => return Ok(entries),
            None => return Err("「}」が足りません".into()),
            Some(token) => return Err(format!("キーがあるべき場所に {token:?} があります")),
        };
        let value = match iter.next() {
            Some(Token::Str(value)) => Value::Str(value),
            Some(Token::Open) => Value::Object(parse_entries(iter, false)?),
            _ => return Err(format!("キー「{key}」に値がありません")),
        };
        entries.push((key, value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIBRARY_FOLDERS: &str = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps"
		{
			"228980"		"1234"
		}
	}
	// 2 つ目のライブラリ
	"1"
	{
		"path"		"D:\\SteamLibrary"
		"apps"
		{
			"427520"		"5678"
		}
	}
}
"#;

    #[test]
    fn parses_library_folders() {
        let root = parse(LIBRARY_FOLDERS).unwrap();
        let folders = root.get("libraryfolders").unwrap();
        let paths: Vec<_> = folders
            .entries()
            .iter()
            .filter_map(|(_, lib)| lib.get("path")?.as_str())
            .collect();
        assert_eq!(paths, [r"C:\Program Files (x86)\Steam", r"D:\SteamLibrary"]);
        let apps = folders.get("1").unwrap().get("apps").unwrap();
        assert_eq!(apps.get("427520").unwrap().as_str(), Some("5678"));
    }

    #[test]
    fn conditions_and_unquoted_tokens() {
        let root = parse("key value [$WIN32]\nobj { a \"b\" }").unwrap();
        assert_eq!(root.get("key").unwrap().as_str(), Some("value"));
        assert_eq!(
            root.get("obj").unwrap().get("a").unwrap().as_str(),
            Some("b")
        );
    }

    #[test]
    fn unbalanced_braces_are_errors() {
        assert!(parse("a { b c").is_err());
        assert!(parse("a \"unterminated").is_err());
        assert!(parse("}").is_err());
    }
}
