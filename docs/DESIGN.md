# 設計メモ

開発を始める前の方針をまとめたメモです。実装しながら分かったことで更新していきます。
「未検証」と書いた項目は、実際の Factorio で動作を確かめてから確定させます。

## 1. 目的

Factorio の Mod 構成とセーブデータを **プロファイル** という単位でまとめ、切り替えて起動できるようにする。
Minecraft の CurseForge（インスタンス）と同じ使い心地が目標。

想定する使い方:

- バニラ用・Krastorio 2 用・Space Age 用など、Mod 構成ごとにプロファイルを分ける
- プロファイルを選んで「プレイ」を押すと、その Mod 構成で Factorio が起動し、最後のセーブがそのまま始まる
- Mod の有効/無効を切り替えるたびに Factorio の Mod 画面で再起動する手間をなくす

## 2. 用語

| 用語 | 意味 |
| --- | --- |
| プロファイル | Mod 構成・セーブ・Mod 設定・（必要なら）ゲーム設定をまとめた単位 |
| 標準プロファイル | 既存の Factorio のデータ（`%APPDATA%\Factorio`）をそのまま使う、最初からあるプロファイル |
| サーバー | 外部のマルチプレイサーバー。プロファイルに登録し、セーブと同じように扱う |
| write-data | Factorio が書き込むデータフォルダ。既定は `%APPDATA%\Factorio`。`mods/` `saves/` `config/` などが入る |
| read-data | Factorio 本体のデータ（`<インストール先>\data`）。読み取り専用 |
| Mod キャッシュ | ランチャー全体で共有する Mod の zip 置き場 |

## 3. プロファイルの分け方（起動方式）

### 方式 A: プロファイルごとに write-data を分ける（採用）

プロファイルのフォルダに専用の `config/config.ini` を作り、`[path]` の `write-data` をそのプロファイルのフォルダに向ける。
起動時は `factorio.exe --config <プロファイル>\config\config.ini` を渡す（実装: `core/src/launch.rs`）。

```ini
[path]
read-data=<インストール先>\data
write-data=C:\Users\<user>\AppData\Roaming\factorio-launcher\profiles\<id>
```

- 長所: Mod・セーブ・Mod 設定（`mod-settings.dat`）・オートセーブ・ログが完全に分かれる
- 短所: 何もしないと、ログイン情報（`player-data.json`）・ブループリント・グラフィック設定もプロファイルごとに分かれる

### 方式 B: write-data は共有し、Mod フォルダだけ切り替える

`factorio.exe --mod-directory <プロファイル>\mods --load-game <セーブ>` で起動する。

- 長所: 実装が簡単で、設定やブループリントはいつも通り共有される
- 短所: オートセーブが共有の `saves/` に落ちて混ざる。`mod-settings.dat` は Mod フォルダ側にあるので分かれる

### 分けるものと共有するもの

| ファイル | 扱い | やり方 |
| --- | --- | --- |
| `mods/` `saves/` `mod-settings.dat` | 分ける | write-data が分かれるので何もしなくてよい |
| `config/config.ini` のグラフィック・操作設定 | 最初の起動のときにコピー | 既存の Factorio の `config.ini` を元にする。`[path]` は起動のたびに書き直す（複製や移動でずれるため） |
| `player-data.json`（Mod Portal のログイン） | 共有 | 下の「`shared/` を通した共有」 |
| `blueprint-storage-2.dat`（マイブループリント） | 共有（プロファイルごとに切れる） | 同上。切るときは `[other] enable-blueprint-storage-cloud-sync=false` も書く |

`shared/` を通した共有（実装: `core/src/shared.rs`）:

- 起動の前に、`shared/` と既存の Factorio（`%APPDATA%\Factorio`）のうち更新日時の新しいほうを、プロファイルより新しければコピーする
- 終了した後に、プロファイルのほうが新しければ `shared/` に集める
- 既存の Factorio のフォルダには**書き戻さない**。壊す危険と、`cargo run` で本物を書き換える危険を避けるため。
  そのため、プロファイルで作ったブループリントは、ランチャーを使わずに起動した Factorio には出てこない（スタンドアロン版の場合）

### 標準プロファイル

ランチャーを入れる前と同じ、いつもの Factorio を起動するためのプロファイル。最初から 1 つあり、一覧の先頭に出る。

- write-data は既存の Factorio のデータフォルダ（`%APPDATA%\Factorio`。zip 版などではインストール先）そのもの。
  `--config` を渡さずに起動するので、ランチャーを使わないときと同じ設定・Mod・セーブになる
- ほかのプロファイルと同じ画面で、Mod やセーブを変えられる。変えたものは、ランチャーを使わないときの Factorio にも効く。
  それを設定タブで伝える。利用者の操作なしに書き換えることはしない
- `shared/` を通した共有はしない（既存のデータは、もともと配る元になっている）
- ランチャーが覚えておくもの（`profile.toml` と `backups/`）は `profiles/_standard/` に置き、Factorio のフォルダには書かない。
  ID の `_` はほかのプロファイルの ID には使わないので、重ならない
- 削除はできない。「複製」は、関係のないファイルまでコピーしないよう、取り込みのダイアログを開く
- ランチャーの外からも起動されるので、Mod を変える直前に `.lock` を見て、動いていれば止める

### Steam 版で分かったこと（2.1.25 で確認）

- `factorio.exe` を直接起動すると、自分を終わらせて Steam に起動を頼み直す（`steam://run/427520//<引数>`）。
  Steam は引数の確認画面を出して利用者の操作を待ち、ランチャーからは終了も追えなくなる。
  **環境変数 `SteamAppId=427520` を渡すと頼み直さず、そのまま起動する**。画面なしの起動（`--create` など）では元から起きない
- Steam 版かどうかは、`factorio.exe` の隣に `steam_api64.dll` があるかでも見分ける（手動で指定したときのため）
- Steam Cloud が有効だと、`player-data.json` とブループリントは Factorio が Steam Cloud に直接読み書きし、
  write-data が違っても共有される。プロファイルのフォルダには書かれないので、`shared/` の処理は何もしない
- プロファイルのセーブは Steam Cloud に同期されない。プロファイルの設定タブで伝える。
  標準プロファイルのセーブ（`%APPDATA%\Factorio\saves\*.zip`）は、直接起動しても終わったときに Steam が同期する
  （Steam の `logs\cloud_log.txt` で確認）。起動する前にほかの PC の新しいセーブを取ってくるかは未検証
- Steam が起動していないときに `SteamAppId` を付けて起動するとどうなるかは未検証

### 起動中と終了の検知

- Factorio は動いている間 `<write-data>\.lock` をほかから開けないように掴み続ける。ふつうに終われば消し、
  強制終了では残る。ファイルがあるかではなく、開けるかどうか（共有違反になるか）で見分ける
- ランチャーは起動したプロセスの終了を別のスレッドで待つ。Factorio はゲーム内で Mod を変えたときに自分を再起動するので、
  プロセスが終わっても 4 秒の間に `.lock` が掴まれたら、続けて遊んでいるとみなす（再起動の場合の動作は未検証）
- ランチャーだけを開き直したときは、`.lock` の掴まれているプロファイルを「プレイ中」として引き継ぐ
- どれかのプロファイルか既存の Factorio が動いている間は、ほかのプロファイルを起動させない
- 遊んでいるプロファイルの Mod の変更・複製・削除はさせない（終了するときに Factorio が `mod-list.json` を書き直すため）
- 終了コードが 0 でなければ知らせ、ログを開けるようにする

### どこから始めるか

「プレイ」は、セーブとサーバーを最後に遊んだ順に並べた一覧の先頭から始める（`core/src/play_entry.rs`）。
セーブ（オートセーブも含む）なら `--load-game` で読み込み、サーバーなら `--mp-connect` でつなぐ。
どちらもなければメインメニューから始める。「メニューから」でいつでもメインメニューから始められる。

### 既存のデータの取り込み

`%APPDATA%\Factorio`（zip 版などで `config-path.cfg` が `use-system-read-write-data-directories=false` ならインストール先）から、
Mod・有効/無効・Mod 設定・選んだセーブを取り込む（実装: `core/src/import.rs`）。元のフォルダは読むだけで変えない。
Mod の zip はハードリンク、セーブはコピーにする。

## 4. Factorio のコマンドライン引数

| 引数 | 用途 | 確認状況 |
| --- | --- | --- |
| `--config <FILE>` | 使う `config.ini` を指定（方式 A） | 確認済み（2.1.25。日本語や空白の入ったパスも可） |
| `--load-game <FILE>` | セーブを読み込んで直接開始 | 確認済み（2.1.25） |
| `--mp-connect <ADDRESS>` | サーバーにつないで開始 | `--help` で確認（2.1.25）。本物のサーバーへの接続は未検証 |
| `--password <PASSWORD>` | `--mp-connect` でつなぐサーバーのパスワード | 同上 |
| `--mod-directory <DIR>` | Mod フォルダを指定（方式 B） | 使わない。`mods/` は write-data の下が使われる |
| `--sync-mods <FILE>` | セーブが使っている Mod に `mod-list.json` を合わせる | 使わない。ヘッダーを読んで自分で合わせる（7 章） |

## 5. Factorio 本体の検出

探す順番（実装: `core/src/factorio.rs`）:

1. 設定で手動指定されたパス（`launcher.toml` の `factorio_exe`）
2. Steam: Steam 本体のフォルダ（既定の `C:\Program Files (x86)\Steam` などと、レジストリ
   `HKCU\Software\Valve\Steam` の `SteamPath`）にある `steamapps\libraryfolders.vdf` からライブラリを列挙し、
   `steamapps\common\Factorio\bin\x64\factorio.exe` を探す（確認済み: Steam 版 2.1.25）
   - `SteamPath` は `c:/program files (x86)/steam` のように小文字・スラッシュ区切りで入っているので、既定のパスを先に試す
3. スタンドアロン: `C:\Program Files\Factorio\bin\x64\factorio.exe`（`%ProgramFiles%` も見る）
4. レジストリのアンインストール情報（未実装・未検証）

同じ実行ファイルが複数の経路で見つかったら 1 つにまとめる。手動指定したパスに Factorio がないときは
自動検出したものを使い、画面に警告を出す。

バージョンは `<インストール先>\data\base\info.json` の `version` で読む（例: `2.1.25`）。
拡張（DLC）の有無は `data\space-age\info.json` などがあるかで判定する。
Space Age を持っていない Steam 版では `data\` に `base` と `core` しかないことを確認した。

## 6. Mod の扱い

実装は `core/src/mods/`。

- Mod 本体は `cache/mods/<name>_<version>.zip` に 1 回だけ保存する
- プロファイルの `mods/` には **ハードリンク** を張る（同じドライブなら容量を食わない）。別ドライブならコピー
  - プロファイルの複製でも、Mod の zip はハードリンクにする
  - Windows のシンボリックリンクは開発者モードか管理者権限が必要なので使わない
  - zip の中身は誰も書き換えない前提（Factorio のゲーム内での更新も、新しい zip を置いて古いものを消す）
- どのプロファイルも使っていない zip はキャッシュに残る。設定ダイアログから消せる
- `mods/mod-list.json` はランチャーが読み書きする。形式は `{"mods":[{"name":"base","enabled":true}, ...]}`。
  載っていない Mod は有効とみなし（Factorio が次の起動で有効として足す）、知らない項目は残して書き戻す
- 組み込み Mod（`base` `space-age` `quality` `elevated-rails`）は zip を持たず、`mod-list.json` の有効/無効だけ管理する。
  `base` は切り替えさせない
- 有効にするときは、入っている必須の依存 Mod も一緒に有効にする。無効にするときは何もせず、足りなくなった Mod に警告を出す
- 展開したフォルダのままの Mod（開発中のもの）は一覧に出すが、置き換えたり消したりはしない
- **対応する Factorio はメジャーバージョン（`2.1`）が完全に同じものだけ**（`0.18` → `1.0` だけ例外）。
  2.1.25 で `factorio_version` が `2.0` の Mod を読ませるとエラーになることを確認した
- 問題（足りない・無効・バージョン違い・併用不可）のある Mod は一覧で示し、そのままプレイしようとしたら確かめる

### 依存関係の書き方

記号なし=必須、`~`=読み込み順に影響しない必須、`+`=おすすめ（2.1 から）、`?`=任意、`(?)`=隠し任意、`!`=非互換。
任意の依存でも、有効なのにバージョンの条件を満たさなければ Factorio は読み込まない。

### Mod Portal API

実装は `core/src/portal.rs`。

- 一覧: `https://mods.factorio.com/api/mods?page_size=max&version=2.1&hide_deprecated=true`
  - 検索の API（`/api/search`）はユーザー名とトークンが要るので使わず、全件（圧縮して約 1 MB、7,000 個ほど）を取って手元で検索する。
    `cache/portal/mods-<バージョン>.json` に置いて 1 時間使い回す
  - サムネイルは一覧に入っていないので、詳細を開いたときだけ取る
- 詳細（全リリース・依存関係・sha1）: `https://mods.factorio.com/api/mods/<name>/full`
- 更新の確認: `https://mods.factorio.com/api/mods?page_size=max&namelist=<name>,<name>`（全リリースが返る）
- サムネイル: `https://assets-mod.factorio.com<thumbnail>`
- ダウンロード: `https://mods.factorio.com<download_url>?username=<user>&token=<token>`
  - ユーザー名とトークンは `player-data.json` の `service-username` / `service-token` から読む。
    `shared/`・既存の Factorio・Steam Cloud（`<Steam>\userdata\<id>\427520\remote\`）のうち新しいものを使う
  - パスワードはランチャーでは扱わない。ログインしていなければ、ゲーム内でログインするよう案内する
  - トークンは URL に入るので、エラーやログに URL を出さない
  - トークンが無効だと HTML（ログイン画面）が返ることがあるので、Content-Type も見る
- ダウンロード後は sha1 を照合する。キャッシュに同じ sha1 のものがあればダウンロードしない

### 依存関係の解決

`mods/plan.rs` で必要なものを調べて計画（`Plan`）を作り、`mods/install.rs` で実行する。

- 頼まれた Mod は、今の Factorio で使えるいちばん新しいものにする。`base` の条件を満たさない新しすぎるものは選ばない
- 依存 Mod は、入っているもので足りればそのまま使い（無効なら有効にする）、足りなければ入れるか更新する
- 解決できないもの・併用できないもの・更新で壊れる Mod は、止めずに確認ダイアログで知らせる
- 頼まれた Mod だけで済むときは確認を出さない
- zip をすべてキャッシュにそろえてからプロファイルに入れる。途中で失敗してもプロファイルは変わらない

## 7. セーブの扱い

- セーブは zip。中に `preview.jpg`（保存したときの画面。画面なしで作ったセーブにはない）、`level.dat*`、`level-init.dat` などが入っている
- 一覧ではサムネイル・更新日時・ファイルサイズを新しい順に表示する（`core/src/saves.rs`）
- 保存した Factorio のバージョンと使用 Mod の一覧は、セーブの `level.dat0`（zlib 圧縮）の先頭に入っている。
  `level-init.dat` にも同じ形のものがあるが、マップを作ったときのままで、保存し直しても変わらないので使わない。公開された仕様はないので、
  2.0.43・2.0.77・2.1.25 のセーブから形を調べた（`core/src/save_header.rs` に書いてある）。読めなければ「読み取れない」と出すだけにする
- 「Mod を合わせる」と「新規プロファイル」は、ヘッダーの Mod と同じバージョンをプロファイル → キャッシュ → 既存の Factorio → Mod Portal の順に探す。
  セーブが別のメジャーバージョン（2.0 のセーブを 2.1 で開くなど）なら同じバージョンは読み込めないので、今の Factorio 用の新しいものにする
  - Mod 設定（`mod-settings.dat`）は合わせない。違いがあれば Factorio が読み込むときに聞く
- バックアップはプロファイルの `backups/` に `<名前> [日時].zip` でコピーする。復元は `saves/` に日時付きの名前で戻し、今のセーブは上書きしない
- セーブとバックアップの削除はごみ箱に移す
- 同じ名前のセーブへのコピーは ` (2)` を付けて両方残す

### 外部サーバー

外部のマルチプレイサーバーも、Mod の構成と組になる「遊ぶ先」なので、セーブと同じ一覧に並べて同じ操作で始められるようにする
（実装: `core/src/server.rs`）。

- プロファイルごとに `profile.toml` の `[[servers]]` に登録する。項目は `name` / `address` / `password` / `added_at` / `last_played_at`。
  プロファイルの中ではアドレス（大文字小文字は区別しない）で見分け、同じものは 2 つ登録できない
- アドレスは `ホスト` か `ホスト:ポート`（IPv6 は `[...]:ポート`）。形だけを確かめ、つながるかどうかは確かめない。
  `-` で始まるものは、Factorio にほかの引数として読まれかねないので弾く
- 並び順はつないだ日時。まだつないでいなければ登録した日時を使うので、登録したばかりのものは先頭に来る
- 登録するときの候補に、`player-data.json` の `latest-multiplayer-connections`（Factorio で最近つないだサーバー）を出す
- パスワードは暗号化せずに保存し、登録の画面でそう伝える。サーバーの参加用のもので、factorio.com のパスワードではない
- **Mod をサーバーに合わせるのは Factorio に任せる**。Mod が違うと、つなぐときに Factorio が同期するか聞き、
  そのプロファイルの `mods/` に入れて再起動する。公開していないサーバーでも使えて、ランチャーが調べる必要もない
  - 今の Mod を変えたくないときのために、サーバーから「新規プロファイル」を作れる。サーバーだけを登録した Mod のないプロファイルになる
  - 公開サーバーの Mod の一覧は `multiplayer.factorio.com` の API でも取れるが、ログインが要り、公開サーバーにしか使えないので使わない

## 8. ランチャーのデータ配置

```
%APPDATA%\factorio-launcher\
  launcher.toml              ランチャー全体の設定（Factorio のパス、言語など）
  cache\
    mods\                    Mod zip のキャッシュ
    portal\                  Mod Portal の一覧のキャッシュ
  shared\                    プロファイルの間で共有するログイン情報とブループリント
  profiles\
    _standard\               標準プロファイルの profile.toml と backups\ だけ（Mod とセーブは %APPDATA%\Factorio にある）
    <id>\
      profile.toml           プロファイルの名前・作成日時・最後に遊んだ日時など
      config\config.ini      方式 A 用の Factorio 設定
      mods\                  ハードリンクされた Mod + mod-list.json + mod-settings.dat
      saves\
      backups\               セーブのバックアップ
      factorio-current.log   ほかに、Factorio が write-data に書くもの
```

- `launcher.toml` は `factorio_exe`（手動指定した実行ファイル）・`last_profile`（最後に選んだプロファイル）・
  `check_updates`（起動時にランチャーの更新を確かめるか。既定は真）。知らない項目は無視し、足りない項目は既定値で読む
- `profile.toml` は `name` / `created_at` / `last_played_at` / `share_blueprints` / `servers`。日時は RFC 3339（UTC）
- プロファイルの ID はフォルダ名。名前の ASCII 英数字を小文字にして残りを `-` にしたもの（`Krastorio 2` → `krastorio-2`）。
  英数字が残らない名前（日本語だけなど）は `profile`。重複したら `-2` `-3` を付ける。名前を変えても ID は変えない
- 削除は `profiles\` 直下の、`profile.toml` があるフォルダだけを対象にする（中のセーブごと消える。確認ダイアログを出す）
- 複製ではログ（`factorio-current.log` など）・`.lock`・`temp\`・`backups\` をコピーしない

開発中は環境変数 `FACTORIO_LAUNCHER_DATA_DIR` でデータの場所を変え、本物のデータを触らない。
`.cargo/config.toml` でこの変数をリポジトリ直下の `dev-data/` に向けているので、`cargo run` では自動で `dev-data/` を使う
（ビルドした exe を直接起動したときは `%APPDATA%\factorio-launcher`）。
標準プロファイルの使う場所も、環境変数 `FACTORIO_LAUNCHER_MAIN_DIR` で `dev-data/main/` に向けている。
このときは標準プロファイルにも `--config` を渡し、起動した Factorio が本物のデータを使わないようにする。

## 9. Factorio 風 UI の方針

- 目標は **Factorio 2.x の GUI**（1.1 以前の、平らな面に 1px の線で面取りした見た目ではない）
- テーマは egui の `Visuals` / `Style` を上書きし（`app/src/theme.rs`）、部品は `Painter` で自前描画する（`app/src/widgets.rs`）
- 質感の描き方（`app/src/skin.rs`）:
  - Factorio の GUI 部品は 9 スライスの画像でできていて、辺に数ピクセルのなめらかな陰影があり、周りにぼかした影や光が付く。
    画像は使わず、「中央の色」と「辺からの距離に対する色の変化」を四辺ぶん持った面として表し、頂点色付きのメッシュで描く。
    隣の辺との境目は額縁の角のように斜めに切る
  - 色の値は Factorio 2.1 の画面に寄せて選んだ。寸法は Factorio の GUI 倍率 100% のピクセル（= egui のポイント）
  - 周りの影・光は egui の `RectShape` のぼかし（`blur_width`）で描く。矢印形のボタンだけは辺に沿った半透明の帯で描く
- 見た目の要素（Factorio 2.x に合わせる）:
  - ウィンドウの地は `#2D2C2D`。上の縁が明るく、左右は茶色がかった暗さ、下の縁は黒い
  - くぼんだパネル（リスト・タブの背景）は `#1F1E1F`。くぼみの縁は中身の外側 4 ポイントに描き（上は黒く落ち込み、下は明るい）、
    内側の縁には黒い影を中身の上から重ねる。浅いパネル（タブの面・ダイアログの本文）は `#3E3D3E`
  - ボタンは灰色の地に黒い文字（SemiBold）。上の縁が明るく下の縁が黒い。ホバーでオレンジになって周りが光り、
    押すと明るいオレンジに沈んで文字が 1 ポイント下がる。無効なボタンは暗くくぼむ
  - 決定は緑、「戻る」「削除」は赤のボタン（ホバーの光も緑・赤）
  - ダイアログは「浅いパネルの本文」と「下のボタンの行」。下の行は左に左向き矢印の戻るボタン、右に右向き矢印の決定ボタン、
    間をつまみの縦縞で埋める。メイン画面の下の行も同じ組み方（縦縞 + 右向き矢印の「プレイ」）
  - タブはくぼんだパネルの上に並ぶ灰色のボタン。選んだタブは下の面と同じ色で一段高く、面とつながる。選んだタブの文字はクリーム色
  - リストの項目は隙間なく並べ、ホバーはオレンジ、選択は沈んだ明るいオレンジ。オレンジの上の文字は黒
  - 入力欄は灰色の地に黒文字で、入力中は明るいクリーム色になる
  - タイトルバーとダイアログの下の行には、つまむ場所を表す縦縞（2 ポイント幅の暗い縞を 4 ポイントおき。物理ピクセルにそろえる）。
    メイン画面の縦縞はドラッグするとウィンドウを動かせる
  - 見出しはクリーム色（`#FFE6C0`）の太字。ウィンドウの題名は 18、小見出しは 15
  - キーボードでフォーカスしたボタン・タブ・リスト項目はホバーと同じ見た目にする
  - egui の「無効な部品を半透明にする」処理は切り（`disabled_alpha = 1.0`）、無効時の色は部品ごとに決める
  - プロファイルのアイコンは画像を使わず、ID から決まる色の面に名前の頭文字を描く
- フォント:
  - 英数字は Factorio と同じ Titillium Web を同梱し、実行ファイルに埋め込む（`app/assets/fonts/`）。
    本文とボタンは SemiBold、見出し・タブ・ダイアログのボタンは Bold（Factorio と同じ使い分け）。入手元は Google Fonts の
    リポジトリ（github.com/google/fonts の `ofl/titilliumweb`）。ライセンスは SIL Open Font License 1.1 で、
    `OFL.txt` をリポジトリとリリースの zip（`LICENSE-TitilliumWeb.txt`）に入れる
  - Titillium Web には日本語がないので、日本語は OS の游ゴシック Medium / Bold（なければメイリオ）を続けて読む。
    見つからない環境では eframe のシステムフォントへのフォールバックに任せる
- **Factorio 本体の画像・アイコン・音声は同梱しない**（Wube Software の著作物）。見た目は色と形で寄せる
- 画面構成（CurseForge のインスタンス画面に相当）:
  - 左: プロファイル一覧（アイコン・名前・最終プレイか作成の日時）と「新規作成」「複製」「削除」
  - 右: 選択中のプロファイルの詳細。タブで「Mod」「セーブとサーバー」「設定」
    - Mod: チェックボックス付きの一覧。行を押すと有効/無効を切り替える。問題のある Mod は 2 行目に理由を出す。
      zip はボタンで選ぶか、ウィンドウに落として追加する
    - セーブとサーバー: 左に両方を混ぜた一覧、右に選んだものの詳細と操作のボタン（セーブは写真と使っている Mod、
      サーバーはアドレスとつないだ日時）。一覧の下に「サーバーを追加」「取り込む」。バックアップの一覧に切り替えられる
    - 設定: 名前の変更、ブループリントの共有、フォルダとログを開く
  - 「Mod を探す」は、メインの画面に重ねて大きく開くダイアログ。左に検索結果、右に詳細と「追加」「更新」
  - 右上: 「設定」ボタン。使用中の Factorio と場所の指定、Mod Portal のログイン状態、データフォルダと Mod のキャッシュ、
    ランチャーのバージョン。ランチャーの新しいバージョンがあれば、その左に緑のボタンを出す
  - 下の行: つまみの縦縞と、右端に右向き矢印の大きな「プレイ」ボタン。起動中は「プレイ中」と表示。
    縦縞の左には、遊べない理由・プレイ中のプロファイル・直前の操作の結果・続きから始めるセーブのどれか 1 つを出す
- 時間のかかる処理は別のスレッドで行う（`app/src/jobs.rs`）。終わるまで待つものは、進み具合の棒と「中止」のあるダイアログを出す
- アプリのアイコン（`app/assets/icon.ico` と `icon.png`）は、重ねた札とプレイボタンの矢印を UI と同じ色で描いたもの。
  `cargo run -p factorio-launcher --example make_icon` で作り直せる。実行ファイルには `app/build.rs` で埋め込む

## 10. クレート構成

| クレート | 役割 |
| --- | --- |
| `factorio-launcher-core` | UI に依存しないロジック。単体テストはここに書く |
| `factorio-launcher` | egui アプリ。テーマ・画面・core の呼び出し |

使っているクレート:
`serde` / `serde_json` / `toml`（設定とメタデータ）、`dirs`（`%APPDATA%` の場所）、`jiff`（日時）、
`thiserror`（エラー型）、`winreg`（Windows のみ。Steam の場所）、`zip`（セーブ・Mod の読み取り）、`ureq`（Mod Portal・更新の確認）、
`sha1`（ダウンロードの照合）、`trash`（ごみ箱）、`image`（画像の読み込み。app のみ）、`rfd`（ファイル選択ダイアログ。app のみ）、
`winresource`（アイコンの埋め込み。ビルド時のみ）、`tempfile`（テストのみ）

## 11. ロードマップ

- [x] **M0 開発準備**: リポジトリ、Cargo ワークスペース、CI、リリース用ワークフロー
- [x] **M1 UI の土台**: Factorio 風テーマ（色・枠・ボタン・フォント）と画面の骨組み
- [x] **M2 プロファイル**: Factorio の検出、プロファイルの作成・一覧・複製・削除
- [x] **M3 起動**: 方式 A での起動、プレイ中/終了の検知、既存データの取り込み
- [x] **M4 Mod 管理**: ローカル zip の追加、有効/無効、`mod-list.json` の生成
- [x] **M5 Mod Portal**: 検索・ダウンロード・依存関係の解決・更新確認
  - 本物の Mod Portal からのダウンロードは未確認（テスト用のサーバーでは確認済み）
- [x] **M6 セーブ管理**: 一覧・サムネイル・バックアップ・プロファイル間コピー・セーブからプロファイル作成
- [x] **M7 配布**: アプリアイコン、ポータブル zip、更新の通知
  - インストーラーは作らず、zip を展開して使う形にした。更新は GitHub Releases の最新版を見て知らせるだけで、入れ替えは利用者が行う
- [x] **M8 標準プロファイルとサーバー**: いつもの Factorio を起動する標準プロファイル、外部サーバーの登録と接続
  - 本物のサーバーへの接続と、つなぐときの Mod の同期は未確認（ダミーの Factorio で、渡す引数までは確認済み）
