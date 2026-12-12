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

    #[error("標準のプロファイルは、複製も削除もできません")]
    StandardProfile,

    #[error("{} に Factorio が見つかりません", .0.display())]
    FactorioNotFound(PathBuf),

    #[error("Factorio がすでに起動しています。終了してからもう一度試してください")]
    AlreadyRunning,

    #[error("セーブ {} が見つかりません", .0.display())]
    SaveNotFound(PathBuf),

    #[error(
        "「{0}」はサーバーのアドレスとして読めません。「example.com」や「192.168.0.10:34197」のように入力してください"
    )]
    InvalidServerAddress(String),

    #[error("同じアドレスのサーバー「{0}」がすでにあります")]
    ServerExists(String),

    #[error("サーバー {0} が見つかりません")]
    ServerNotFound(String),

    #[error("{} は Factorio の Mod として読めません: {message}", path.display())]
    InvalidMod { path: PathBuf, message: String },

    #[error("「{0}」はファイル名として使えません")]
    InvalidFileName(String),

    #[error("{what} に失敗しました: {message}")]
    Network { what: String, message: String },

    #[error("Mod Portal に「{0}」が見つかりません")]
    ModNotFound(String),

    #[error(
        "Mod Portal のログイン情報が見つかりません。Factorio を起動して、ゲーム内の Mod 画面で factorio.com のアカウントにログインしてください"
    )]
    NoCredentials,

    #[error(
        "Mod Portal がダウンロードを受け付けませんでした。Factorio のゲーム内でログインし直してください"
    )]
    LoginRejected,

    #[error("ダウンロードした {0} が壊れています（SHA-1 が一致しません）")]
    ChecksumMismatch(String),

    #[error("中止しました")]
    Cancelled,

    #[error("{} をごみ箱に移せませんでした: {message}", path.display())]
    Trash { path: PathBuf, message: String },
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
