//! UI に依存しないランチャーの中核ロジック。
//!
//! プロファイル（Mod 構成とセーブデータの組）の管理、Factorio 本体の検出、
//! Mod Portal との通信、ゲームの起動をここに置く予定。
//! 設計は `docs/DESIGN.md` を参照。

/// アプリケーション名。ウィンドウタイトルやデータフォルダ名に使う。
pub const APP_NAME: &str = "Factorio Launcher";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_name_is_not_empty() {
        assert!(!APP_NAME.is_empty());
    }
}
