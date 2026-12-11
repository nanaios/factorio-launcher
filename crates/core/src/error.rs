//! core 全体で使うエラー型。

use std::{io, path::PathBuf};

/// core の処理が返すエラー。メッセージはそのまま利用者に見せられる日本語にする。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{} を読み書きできませんでした: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("{} の内容を読み取れませんでした: {message}", path.display())]
    Parse { path: PathBuf, message: String },

    #[error("データフォルダの場所を決められませんでした（APPDATA が見つかりません）")]
    NoDataDir,

    #[error("プロファイル名を入力してください")]
    EmptyProfileName,

    #[error("プロファイル名が長すぎます（{max} 文字まで）")]
    ProfileNameTooLong { max: usize },

    #[error("プロファイル「{0}」が見つかりません")]
    ProfileNotFound(String),

    #[error("{} はプロファイルのフォルダではないため削除しません", .0.display())]
    NotAProfileDir(PathBuf),

    #[error("{} に Factorio が見つかりません", .0.display())]
    FactorioNotFound(PathBuf),
}

/// core の `Result`。
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// `io::Result` にファイルパスを添えて [`Error::Io`] に変える。
pub(crate) trait IoResultExt<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T>;
}

impl<T> IoResultExt<T> for io::Result<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T> {
        self.map_err(|source| Error::Io {
            path: path.into(),
            source,
        })
    }
}
