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
- 好きな画像をプロファイルのアイコンにして見分ける
- Mod の追加・削除・有効/無効の切り替えと、依存関係の問題の表示
- Mod Portal からの検索・ダウンロード・依存関係の解決・更新の確認
- 既存の Factorio データ（`%APPDATA%\Factorio`）や、セーブファイルからのプロファイル作成
- セーブの画面写真の表示・バックアップ・プロファイル間のコピー、Mod をセーブに合わせる
- 外部のマルチプレイサーバーを登録し、セーブと同じ一覧からそのまま接続
- 閉じてもトレイに常駐し、Factorio の異常終了やランチャーの更新などを Windows の通知で知らせる
- Factorio 2.x 風の UI

## 動作環境

- Windows 10 / 11（Linux / macOS は後回し）
- Factorio 2.x（Steam 版 2.1 で確認）
  - 公式サイトのインストーラーで入れたものと GOG 版は、Windows のレジストリから場所を見つけます（実機では未確認）
  - zip 版を `C:\Program Files\Factorio` 以外に置いたときは、設定の「Factorio」のボタンから「ほかの場所を選ぶ」で `factorio.exe` を選んでください

## インストール

[Releases](https://github.com/nanaios/factorio-launcher/releases) から、名前が `-setup.exe` で終わるファイルをダウンロードして
実行します。管理者の権限は要りません。入れた後は、スタートメニューの「Factorio Launcher」から起動します。

- **「Windows によって PC が保護されました」と出たとき**: 「詳細情報」を押すと出る「実行」を押します。
  インストーラーに発行元の署名を付けていないため、出ることがあります
- **更新**: 新しいバージョンが出ると、ランチャーの右上に緑のボタンが出ます。押して「更新する」を選ぶと、
  ランチャーがいったん終了して入れ替わり、起動し直します（0.4.0 から。0.3.0 以前は新しいインストーラーを実行します）。
  プロファイルはそのまま残ります
- **アンインストール**: Windows の設定の「アプリ」から行います。プロファイル（Mod とセーブ）は消えずに
  `%APPDATA%\factorio-launcher` に残ります。要らなければ、このフォルダも消してください

インストールせずに使うときは、同じページの zip を展開して `factorio-launcher.exe` を起動します。更新するときは、
トレイのアイコンを右クリックして「終了」を選んでから、新しい zip の中身で上書きしてください。プロファイルの置き場所は、インストールしたときと同じです。

## 使い方

- **遊ぶ**: プロファイルを押して開き、「プレイ」を押すと、最後に遊んだセーブかサーバーから始まります。
  「セーブとサーバー」で別のものを選ぶと、そこから始まります（一覧のダブルクリックでも始まります）。
  最初の画面で、タイルに乗せると出る ▶ を押しても始められます
- **プロファイルを作る**: 「＋」のタイルで空のプロファイルを作ります。今の Factorio の Mod やセーブを引き継ぐときは、
  「標準の Factorio」を右クリックして複製します
- **Mod を入れる**: 「Mod」のタブの「Mod を探す」で Mod Portal から追加します。手元の zip は、ウィンドウに落とすか、
  「⋯」の「zip から追加」で選びます
- **アイコンを変える**: タイルを右クリックして「設定」を開き、「画像を選ぶ」で画像を選びます（PNG・JPEG・WebP・GIF・BMP・ICO）。
  Factorio のフォルダの `data\base\graphics\icons` にあるアイテムの画像も、そのまま選べます
- **ほかの操作**: 右クリックのメニューにあります。一覧全体への操作は、タブの右の「⋯」にもあります

| 右クリックするもの | できること |
| --- | --- |
| プロファイルのタイル | メインメニューから始める、設定（名前やアイコンの変更など）、複製、削除 |
| セーブ | バックアップ、ほかのプロファイルへのコピー、セーブからプロファイルを作る、削除 |
| サーバー | 編集、ほかのプロファイルへのコピー、サーバー専用のプロファイルを作る、削除 |
| Mod | 更新、Mod Portal で開く、外す |
| 「プレイ」のボタン | メインメニューから始める |

前の画面には、左下の「戻る」・Esc・マウスの戻るボタンで戻れます。

### Steam 版

- Steam が起動していないときにプレイを押すと、ランチャーが Steam をウィンドウなしで起動し、ログインを待ってから Factorio を起動します。
  Steam なしで起動すると、Steam Cloud のブループリントや実績が使われないためです。待っている間は「中止」でやめられます

### Mod Portal のログイン

ダウンロードには factorio.com のアカウントが必要です。「Factorio でログイン」を押して Factorio を起動し、ゲーム内の Mod 画面で
ログインしてください。ランチャーはその情報を使います（パスワードは扱いません）。

### 標準の Factorio

- ランチャーを使わずに起動したときと同じフォルダ（`%APPDATA%\Factorio`）を使います。ここで Mod やセーブを変えると、
  いつもの Factorio でも変わります
- ほかのプロファイルは `%APPDATA%\factorio-launcher` に置き、標準の Factorio のフォルダからは読み取るだけです

### Mod

- プレイ中のプロファイルの Mod は変えられません。終了するときに Factorio が Mod の一覧を書き直すためです
- 外した Mod の zip はランチャーのキャッシュに残ります。どのプロファイルでも使っていないものは、設定から消せます
- ゲーム内やサーバーとの同期で Factorio が入れた Mod も、Factorio を終了した後にキャッシュにまとめます。
  同じ Mod をいくつのプロファイルで使っても、容量は 1 つぶんです
- Mod を外してからセーブを読み込むと、その Mod のものはセーブの中からなくなります
- 「⋯」の「Mod 設定をコピー」で、開いているプロファイルの Mod 設定をほかのプロファイルに写せます。
  同じ設定は上書きし、コピー先にしかない設定（コピー元で使っていない Mod のもの）は残します。
  すぐ後なら「元に戻す」で戻せます。プレイ中のプロファイルには写せません

### セーブとサーバー

- 標準の Factorio のほかのプロファイルのセーブは、Steam Cloud に同期されません。大事なセーブはバックアップしてください
- バックアップは「⋯」の「バックアップ一覧」から戻せます。今のセーブは上書きせず、日時の付いた名前で一覧に戻ります
- 「合わせる」を押すと、セーブが使っている Mod だけを有効にし、ほかは無効にします（削除はしません）。
  別のメジャーバージョンの Factorio のセーブ（2.0 のセーブを 2.1 で開くなど）では同じバージョンの Mod を読み込めないので、
  今の Factorio 用の新しいものを入れます
- サーバーと Mod が違うときは、つなぐときに Factorio が同期するか聞きます。今の Mod を変えたくないときは、
  サーバーを右クリックして「プロファイルを作る」を選び、サーバー専用のプロファイルに分けてください
- サーバーのパスワードは、暗号化せずにプロファイルのフォルダの `profile.toml` に保存します

### 常駐と通知

- ウィンドウを閉じても、ランチャーはトレイ（タスクバーの右端。隠れているときは「^」の中）で動き続けます。
  アイコンを押すとウィンドウが戻り、右クリックのメニューの「終了」で終わります
- トレイのアイコンを右クリックすると、Factorio 風のメニューに、最近遊んだプロファイルが 5 つまでアイコン付きで並びます。
  選ぶと、ウィンドウを開かずに最初の画面の「プレイ」と同じように始まります（最後に遊んだセーブかサーバーから）。
  メニューの下の「開く」でウィンドウが戻り、「終了」でランチャーが終わります
- 常駐させたくないときは、設定の「閉じてもトレイに常駐」を外してください。ウィンドウを閉じると終わるようになります
- Windows の起動時に自動で始まることはありません。始めるときは、いつもどおりランチャーを起動します
- もう動いているときに起動すると、新しくは開かず、動いているランチャーのウィンドウが出ます
- 通知は、ランチャーのウィンドウを見ていないときにだけ出ます。止めたいときは、Windows の設定の「システム」→「通知」で
  「Factorio Launcher」を切ってください

### そのほか

- 削除したプロファイルとセーブは、Windows のごみ箱に移します。すぐなら左下の「元に戻す」でも戻せます
- ブループリントの共有を切り替えると、次に起動したときから変わります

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

インストーラーは [Inno Setup](https://jrsoftware.org/isinfo.php) 6.6 以降で作ります。`cargo build --release` の後に
次を実行すると、`target/dist/` にできます。

```powershell
& "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" installer\factorio-launcher.iss
```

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
installer/                        Windows 版のインストーラーの定義（Inno Setup）
docs/
  DESIGN.md                       設計メモとロードマップ
```

## リリース

`v*` 形式のタグ（例: `v0.1.0`）を push すると、GitHub Actions が Windows 版をビルドして、
インストーラーと zip を GitHub Release に添付します。

## ライセンス

[MIT](LICENSE)

同梱しているフォント [Titillium Web](https://fonts.google.com/specimen/Titillium+Web)（Accademia di Belle Arti di Urbino）は
SIL Open Font License 1.1 です（[crates/app/assets/fonts/OFL.txt](crates/app/assets/fonts/OFL.txt)）。

## 免責

これは非公式のファンメイドツールです。Wube Software とは関係ありません。
「Factorio」は Wube Software Ltd. の商標です。このリポジトリには Factorio のゲーム素材（画像・音声など）は含めていません。
