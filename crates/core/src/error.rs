//! core 全体で使うエラー型。

use std::{
    borrow::Cow,
    io,
    path::{Path, PathBuf},
};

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

    #[error("Factorio がすでに起動しています")]
    AlreadyRunning,

    #[error("Steam が見つかりません")]
    SteamNotFound,

    #[error("セーブ {} が見つかりません", .0.display())]
    SaveNotFound(PathBuf),

    #[error("「{0}」はサーバーのアドレスとして読めません")]
    InvalidServerAddress(String),

    #[error("同じアドレスのサーバー「{0}」がすでにあります")]
    ServerExists(String),

    #[error("サーバー {0} が見つかりません")]
    ServerNotFound(String),

    #[error("{} は Factorio の Mod として読めません: {message}", path.display())]
    InvalidMod { path: PathBuf, message: String },

    #[error("「{0}」はファイル名として使えません")]
    InvalidFileName(String),

    #[error("{} は画像として読めません", file_name(.0))]
    InvalidImage(PathBuf),

    #[error("{what} に失敗しました: {message}")]
    Network { what: String, message: String },

    #[error("「{0}」には Mod 設定がありません")]
    NoModSettings(String),

    #[error("Mod Portal に「{0}」が見つかりません")]
    ModNotFound(String),

    #[error("Mod Portal にログインしていません")]
    NoCredentials,

    #[error("Mod Portal のログインが無効になっています")]
    LoginRejected,

    #[error("ダウンロードした {0} が壊れています（SHA-1 が一致しません）")]
    ChecksumMismatch(String),

    #[error("中止しました")]
    Cancelled,

    #[error("{} をごみ箱に移せませんでした: {message}", path.display())]
    Trash { path: PathBuf, message: String },

    #[error("{} をごみ箱から戻せませんでした: {message}", path.display())]
    Restore { path: PathBuf, message: String },
}

fn file_name(path: &Path) -> Cow<'_, str> {
    path.file_name().unwrap_or_default().to_string_lossy()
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
