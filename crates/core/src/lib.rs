//! UI に依存しないランチャーの中核ロジック。
//!
//! プロファイル（Mod 構成とセーブデータの組）の管理、Factorio 本体の検出、
//! Mod Portal との通信、ゲームの起動をここに置く。
//! 設計は `docs/DESIGN.md` を参照。

mod error;
pub mod factorio;
pub mod format;
mod fs_util;
pub mod os;
pub mod paths;
pub mod profile;
pub mod saves;
pub mod settings;
mod vdf;
mod version;

pub use error::{Error, Result};
pub use factorio::{FactorioInstall, InstallSource};
pub use paths::DataDir;
pub use profile::{Profile, ProfileList, ProfileMeta, ProfileStore};
pub use saves::SaveFile;
pub use settings::Settings;
pub use version::{ParseVersionError, Version};

pub use jiff::Timestamp;

/// アプリケーション名。ウィンドウタイトルなどに使う。
pub const APP_NAME: &str = "Factorio Launcher";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_name_is_not_empty() {
        assert!(!APP_NAME.is_empty());
    }
}
