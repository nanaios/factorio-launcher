# Factorio Launcher

Factorio の **Mod 構成とセーブデータを「プロファイル」としてまとめ**、CurseForge のようにワンクリックで切り替えて起動できるデスクトップアプリです。
Rust + [egui](https://github.com/emilk/egui) 製で、UI は Factorio のゲーム内 GUI に寄せた見た目を目指しています。

> [!NOTE]
> 開発中です。今できるのは Factorio 本体の検出と、プロファイルの作成・複製・名前の変更・削除、セーブの一覧表示までで、
> ゲームの起動や Mod の管理はまだできません。進み具合は [docs/DESIGN.md](docs/DESIGN.md) のロードマップを見てください。

## 予定している機能

- プロファイルの作成・複製・削除（例: 「バニラ」「Krastorio 2」「Space Age + QoL」）
- プロファイルごとに Mod・セーブ・Mod 設定を分けて保存し、そのまま起動
- 前回のセーブを指定して直接ゲームを開始
- Mod Portal からの Mod 検索・ダウンロード・依存関係の解決・更新確認
- 既存の Factorio データ（`%APPDATA%\Factorio`）やセーブファイルからのプロファイル取り込み
- セーブのサムネイル表示・バックアップ・プロファイル間のコピー
- Factorio 風の UI（パネルの面取り、オレンジのハイライト、緑の決定ボタンなど）

## 動作環境（予定）

- Windows 10 / 11（最優先。Linux / macOS は後回し）
- Factorio 2.x（Steam 版・スタンドアロン版）

## ビルド

[Rust](https://www.rust-lang.org/tools/install)（stable、1.95 以上）が必要です。

```sh
cargo run -p factorio-launcher          # 開発版を起動
cargo build --release                   # target/release/factorio-launcher.exe を作る
```

`cargo run` で起動したときは、データ（プロファイルや設定）をリポジトリ直下の `dev-data/` に置きます
（`.cargo/config.toml` で環境変数 `FACTORIO_LAUNCHER_DATA_DIR` を設定しています）。
ビルドした exe を直接起動したときは `%APPDATA%\factorio-launcher` を使います。

開発時のチェック:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## ディレクトリ構成

```
crates/
  core/   factorio-launcher-core  UI に依存しないロジック（プロファイル・Mod・セーブ・起動）
  app/    factorio-launcher       egui の GUI アプリ本体（Factorio 風テーマ）
docs/
  DESIGN.md                       設計メモとロードマップ
```

## リリース

`v*` 形式のタグ（例: `v0.1.0`）を push すると、GitHub Actions が Windows 版をビルドして GitHub Release に添付します。

## ライセンス

[MIT](LICENSE)

同梱しているフォント [Titillium Web](https://fonts.google.com/specimen/Titillium+Web)（Accademia di Belle Arti di Urbino）は
SIL Open Font License 1.1 です（[crates/app/assets/fonts/OFL.txt](crates/app/assets/fonts/OFL.txt)）。

## 免責

これは非公式のファンメイドツールです。Wube Software とは関係ありません。
「Factorio」は Wube Software Ltd. の商標です。このリポジトリには Factorio のゲーム素材（画像・音声など）は含めていません。
