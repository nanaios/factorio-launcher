//! UI に依存しないランチャーの中核ロジック。
//!
//! プロファイル（Mod 構成とセーブデータの組）の管理、Factorio 本体の検出、
//! Mod Portal との通信、ゲームの起動をここに置く。
//! 設計は `docs/DESIGN.md` を参照。

mod error;
pub mod factorio;
pub mod format;
mod fs_util;
pub mod icon;
pub mod import;
mod ini;
pub mod instance;
pub mod launch;
mod main_data;
pub mod mods;
pub mod os;
pub mod paths;
pub mod play_entry;
pub mod portal;
pub mod profile;
pub mod save_header;
pub mod saves;
pub mod server;
pub mod settings;
mod shared;
pub mod steam;
pub mod update;
mod vdf;
mod version;

pub use error::{Error, Result};
pub use factorio::{FactorioInstall, InstallSource};
pub use launch::{GameExit, GameProcess, LaunchContext, LaunchTarget};
pub use main_data::MainData;
pub use paths::DataDir;
pub use play_entry::PlayEntry;
pub use profile::{Profile, ProfileList, ProfileMeta, ProfileStore};
pub use save_header::SaveHeader;
pub use saves::SaveFile;
pub use server::Server;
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
