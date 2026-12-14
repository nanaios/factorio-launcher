# CLAUDE.md

Factorio の Mod とセーブを「プロファイル」として管理し、直接起動するランチャー。Rust + egui (eframe)。
設計とロードマップは `docs/DESIGN.md`。仕様を決めたり変えたりしたらそちらも更新する。

## 構成

- `crates/core` (`factorio-launcher-core`): UI 非依存のロジック。ファイル操作・Mod Portal 通信・起動はここ。テストもここに書く
- `crates/app` (`factorio-launcher`): egui の GUI。Factorio 風テーマと画面
- `installer/`: Windows 版のインストーラーの定義（Inno Setup）と絵

## コマンド

```sh
cargo run -p factorio-launcher
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

初回ビルドは eframe の依存で数分かかる。

## 方針

- コメント・ドキュメント・コミットメッセージは日本語
- core に egui を持ち込まない
- Factorio 本体の画像・アイコン・音声をリポジトリに入れない（見た目は色と形で寄せる）
- 同梱フォント（Titillium Web）は Google Fonts のリポジトリから入れたもの。Factorio の `data/core/fonts` からはコピーしない。
  フォントを足すときは OFL などのライセンス文も `crates/app/assets/fonts/` に置き、`release.yml`（zip）と
  `installer/factorio-launcher.iss` の両方に足す
- 本物の `%APPDATA%\Factorio` を書き換える処理は、必ず開発用データフォルダで先に試す

## 開発時の注意

- `cargo run` / `cargo test` では `.cargo/config.toml` により `FACTORIO_LAUNCHER_DATA_DIR` が `dev-data/` を指す。
  ランチャー自身のデータ（プロファイル・`launcher.toml`）は `dev-data/` に書かれる（git 管理外）
- 標準プロファイルは既存の Factorio のデータをそのまま使う。`cargo run` では `FACTORIO_LAUNCHER_MAIN_DIR` が `dev-data/main/` を指し、
  本物の `%APPDATA%\Factorio` は取り込みの元にもならない。取り込みを試すときは `dev-data/main/` に `mods/` や `saves/` をコピーして置く
- egui は 0.38。`Panel::left/top`、`Id::unique`、`App::ui` など、0.3x 前半から API が変わっている。
  迷ったら `~/.cargo/registry/src/*/egui-0.38.0/src` を読む
- 見た目は Factorio 2.x に合わせる（1.1 以前の平らな面取りではない）。部品の質感は `crates/app/src/skin.rs` に色の値で持つ。
  寄せ直すときは、手元の Factorio の `data/core/prototypes/style.lua`（部品ごとの素材の位置）と
  `data/core/graphics/gui-new.png`（素材。2 倍の解像度で、等倍の画面では半分の大きさで描かれる）を読んで色を測る。
  素材の画像はリポジトリに入れない
- Claude デスクトップアプリから起動したプロセスは MSIX のファイル仮想化を受け、`%APPDATA%` への書き込みが
  `%LOCALAPPDATA%\Packages\Claude_*\LocalCache\Roaming` にリダイレクトされる（読み取りは本物が見える）。
  ランチャーや Factorio を Claude から起動して書き込み結果を確かめると、実際とは違う場所を見ることになる。
  実機での確認は `explorer.exe <exe>` で起動するか、利用者に起動してもらう
- Steam 版の Factorio を直接起動するときは、環境変数 `SteamAppId=427520` を渡す（`core/src/launch.rs`）。
  渡さないと Steam が引数の確認画面を出し、後から勝手に起動することがある。手で試すときも付ける
- 本物の Factorio やセーブを使って確かめるときは、`FACTORIO_LAUNCHER_DATA_DIR` と `FACTORIO_LAUNCHER_MAIN_DIR` の両方を一時フォルダに向ける。
  後のほうを忘れると、標準プロファイルの操作が本物の `%APPDATA%\Factorio` を書き換える。標準プロファイルのほかの処理
  （取り込み・`shared/`）は、`%APPDATA%\Factorio` からは読み取るだけにする
- ランチャーは閉じてもトレイに残り、同じデータフォルダでは 2 つ目が動かない。`cargo run` で作り直す前に、前のものを
  `cargo run -p factorio-launcher -- --quit` かトレイの「終了」で終わらせる（動いたままだと exe を上書きできない）。
  exe を直接動かすときは、`--quit` や `--version` を試すだけでも、上の 2 つの環境変数を付ける（知らないオプションは無視して起動する）
- ウィンドウが隠れている間も動かすものは、`App::ui` ではなく `App::logic` に置く
- 通知の送り主の登録は `HKCU` に書くので、Claude から直接起動すると Windows に届かない。ターミナルパネルから動かす
- Mod Portal のトークンは URL に入る。エラー・ログ・テストの出力に URL を出さない。サーバーのパスワードも出さない（`Server` の `Debug` は伏せてある）
- 通信やファイルのコピーなど時間のかかる処理は、`app/src/jobs.rs` の `Job` で別のスレッドに出す
- アイコンを変えるときは `crates/app/examples/make_icon.rs` を直して
  `cargo run -p factorio-launcher --example make_icon` で作り直す（インストーラーの絵も一緒にできる）
- インストーラーは `cargo build --release` の後に `ISCC.exe installer\factorio-launcher.iss` で作る（`target/dist/` にできる）。
  Claude から直接起動すると、`%LOCALAPPDATA%`・スタートメニュー・レジストリへの書き込みもずれるので、ターミナルパネルから動かす。
  試すときは、`AppId` と名前を変えた写しを使う（入っている本物を上書きしないため）。最後の画面からランチャーが起動するので、`FACTORIO_LAUNCHER_DATA_DIR` と `FACTORIO_LAUNCHER_MAIN_DIR` を一時フォルダに向けてから始める
- eframe や wgpu を上げたときは、ランチャーを開いたままインストーラーで更新できるかも確かめる（DESIGN.md の 11 章）
- `main` への push と PR で CI（fmt / clippy / test / build、Windows）が走る
- `v*` タグの push で `release.yml` が Windows 版のインストーラーと zip を GitHub Release に上げる。タグを打つ前に `Cargo.toml` の
  `workspace.package.version` を上げる。`release.yml` か `installer/` を変えた PR では、公開せずに作るところまで動く
