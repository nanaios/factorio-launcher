//! Mod の管理。
//!
//! [`info`]（`info.json` と依存関係）・[`list`]（有効/無効の `mod-list.json`）・[`cache`]（共有の zip 置き場）の上に、
//! プロファイルの Mod の一覧と切り替えを行う [`set`] がある。追加や更新は [`plan`] で必要なものを調べ、
//! [`install`] で実行する。Mod 設定（`mod-settings.dat`）の読み書きとプロファイル間のコピーは [`settings`]。

pub mod cache;
pub mod info;
pub mod install;
pub mod list;
pub mod plan;
pub mod set;
pub mod settings;

pub use cache::ModCache;
pub use info::{Dependency, DependencyKind, ModInfo, VersionReq};
pub use install::Installer;
pub use plan::{Plan, PlannedMod, Wanted};
pub use set::{InstalledMod, Problem, ProfileMods};
