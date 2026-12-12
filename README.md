# Factorio Launcher

Factorio の **Mod 構成とセーブデータを「プロファイル」としてまとめ**、CurseForge のようにワンクリックで切り替えて起動できるデスクトップアプリです。
Rust + [egui](https://github.com/emilk/egui) 製で、UI は Factorio のゲーム内 GUI に寄せた見た目を目指しています。

> [!NOTE]
> 開発中です。大事なセーブは別にバックアップしてから使ってください。
> 仕組みと進み具合は [docs/DESIGN.md](docs/DESIGN.md) にまとめています。

## できること

- いつもの Factorio（`%APPDATA%\Factorio`）をそのまま起動する「標準の Factorio」を最初から用意
- プロファイルの作成・複製・削除（例: 「バニラ」「Krastorio 2」「Space Age + QoL」）
- プロファイルごとに Mod・セーブ・Mod 設定を分けて保存し、最後のセーブからそのまま起動
- Mod の追加・削除・有効/無効の切り替えと、依存関係の問題の表示
- Mod Portal からの検索・ダウンロード・依存関係の解決・更新の確認
- 既存の Factorio データ（`%APPDATA%\Factorio`）や、セーブファイルからのプロファイル作成
- セーブの画面写真の表示・バックアップ・プロファイル間のコピー、Mod をセーブに合わせる
- 外部のマルチプレイサーバーを登録し、セーブと同じ一覧からそのまま接続
- Factorio 2.x 風の UI

Mod Portal からのダウンロードには factorio.com のアカウントが必要です。Factorio のゲーム内でログインしておくと、
ランチャーがその情報を使います（パスワードは扱いません）。

プロファイルのデータは `%APPDATA%\factorio-launcher` に置きます。元の `%APPDATA%\Factorio` は「標準の Factorio」が使うフォルダで、
標準の Factorio で Mod やセーブを操作したときだけ書き換えます。ほかのプロファイルからは読み取るだけです。

## 動作環境

- Windows 10 / 11（Linux / macOS は後回し）
- Factorio 2.x（Steam 版 2.1 で確認。スタンドアロン版は未確認）

## インストール

[Releases](https://github.com/nanaios/factorio-launcher/releases) の zip を展開して `factorio-launcher.exe` を起動します。
更新するときは、新しい zip の中身で上書きしてください。

## ビルド

[Rust](https://www.rust-lang.org/tools/install)（stable、1.95 以上）が必要です。

```sh
cargo run -p factorio-launcher          # 開発版を起動
cargo build --release                   # target/release/factorio-launcher.exe を作る
```

`cargo run` で起動したときは、データ（プロファイルや設定）をリポジトリ直下の `dev-data/` に置きます
（`.cargo/config.toml` で環境変数 `FACTORIO_LAUNCHER_DATA_DIR` を設定しています）。「標準の Factorio」も、
本物の `%APPDATA%\Factorio` ではなく `dev-data/main/` を使います（`FACTORIO_LAUNCHER_MAIN_DIR`）。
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
