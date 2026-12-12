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
| write-data | Factorio が書き込むデータフォルダ。既定は `%APPDATA%\Factorio`。`mods/` `saves/` `config/` などが入る |
| read-data | Factorio 本体のデータ（`<インストール先>\data`）。読み取り専用 |
| Mod キャッシュ | ランチャー全体で共有する Mod の zip 置き場 |

## 3. プロファイルの分け方（起動方式）

### 方式 A: プロファイルごとに write-data を分ける（採用予定）

プロファイルのフォルダに専用の `config/config.ini` を作り、`[path]` の `write-data` をそのプロファイルのフォルダに向ける。
起動時は `factorio.exe --config <プロファイル>\config\config.ini` を渡す。

```ini
[path]
read-data=__PATH__system-read-data__
write-data=C:\Users\<user>\AppData\Roaming\factorio-launcher\profiles\<id>
```

- 長所: Mod・セーブ・Mod 設定（`mod-settings.dat`）・オートセーブ・ログが完全に分かれる
- 短所: 何もしないと、ログイン情報（`player-data.json`）・ブループリント・グラフィック設定もプロファイルごとに分かれる

### 方式 B: write-data は共有し、Mod フォルダだけ切り替える

`factorio.exe --mod-directory <プロファイル>\mods --load-game <セーブ>` で起動する。

- 長所: 実装が簡単で、設定やブループリントはいつも通り共有される
- 短所: オートセーブが共有の `saves/` に落ちて混ざる。`mod-settings.dat` は Mod フォルダ側にあるので分かれる

### 決め方

方式 A を基本にし、次の項目は「共有するかどうか」をプロファイル作成時に選べるようにする。

| ファイル | 既定 | 共有のやり方の案 |
| --- | --- | --- |
| `player-data.json`（Mod Portal のログイン・トークン） | 共有 | 起動前にメインのものをコピー、終了後に書き戻す（未検証） |
| `blueprint-storage-2.dat` | 共有 | 同上（未検証） |
| `config/config.ini` のグラフィック・操作設定 | 作成時にコピー | `[path]` 以外をメインからコピー |
| `mods/` `saves/` `mod-settings.dat` | 分ける | — |

### 確認が必要なこと

- Steam 版の `factorio.exe` を直接起動したとき、Steam 経由で再起動されて引数が消えないか（未検証）
- Steam Cloud は既定の `saves/`（`steam_autocloud.vdf` があるフォルダ）だけが対象のはず。プロファイル側のセーブはクラウド同期されないことを UI で伝える
- 同時に 2 つのプロファイルを起動させない（Factorio は多重起動を嫌う）

## 4. Factorio のコマンドライン引数

| 引数 | 用途 | 確認状況 |
| --- | --- | --- |
| `--config <FILE>` | 使う `config.ini` を指定（方式 A） | 未検証 |
| `--mod-directory <DIR>` | Mod フォルダを指定（方式 B） | 未検証 |
| `--load-game <FILE>` | セーブを読み込んで直接開始 | 未検証 |
| `--sync-mods <FILE>` | セーブが使っている Mod に `mod-list.json` を合わせる | 未検証 |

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

- Mod 本体は `cache/mods/<name>_<version>.zip` に 1 回だけ保存する
- プロファイルの `mods/` には **ハードリンク** を張る（同じドライブなら容量を食わない）。別ドライブならコピー
  - プロファイルの複製は今はフォルダを丸ごとコピーしている。M4 で Mod の zip はコピーではなくハードリンクにする
  - Windows のシンボリックリンクは開発者モードか管理者権限が必要なので使わない
- `mods/mod-list.json` はランチャーが生成する。形式は `{"mods":[{"name":"base","enabled":true}, ...]}`
- 組み込み Mod（`base` `space-age` `quality` `elevated-rails`）は zip を持たず、`mod-list.json` の有効/無効だけ管理する

### Mod Portal API

- 一覧・検索: `https://mods.factorio.com/api/mods`
- 詳細（全リリース・依存関係・sha1）: `https://mods.factorio.com/api/mods/<name>/full`
- ダウンロード: `https://mods.factorio.com<download_url>?username=<user>&token=<token>`
  - ユーザー名とトークンは `player-data.json` の `service-username` / `service-token` から読む
  - パスワードはランチャーでは扱わない
- 依存関係の書き方: 記号なし=必須、`?`=任意、`(?)`=隠し任意、`!`=非互換、`~`=読み込み順に影響しない必須
- ダウンロード後は sha1 を照合する

## 7. セーブの扱い

- セーブは zip。中に `preview.jpg`（サムネイル）、`level.dat*`、`level-init.dat` などが入っている
- 一覧ではサムネイル・更新日時・ファイルサイズを表示する
  - 今は名前（拡張子なし）・更新日時・サイズを新しい順に表示している（`core/src/saves.rs`）。サムネイルは M6
- 使用 Mod の一覧はセーブのヘッダー（`level-init.dat` / `level.dat0`）に入っている。読み取りは後回しにし、最初は `--sync-mods` を使う案も検討する

## 8. ランチャーのデータ配置

```
%APPDATA%\factorio-launcher\
  launcher.toml              ランチャー全体の設定（Factorio のパス、言語など）
  cache\
    mods\                    Mod zip のキャッシュ
    thumbnails\              Mod Portal のサムネイル
  profiles\
    <id>\
      profile.toml           プロファイルの名前・作成日時・最後に遊んだ日時とセーブ
      config\config.ini      方式 A 用の Factorio 設定
      mods\                  ハードリンクされた Mod + mod-list.json + mod-settings.dat
      saves\
```

- `launcher.toml` は `factorio_exe`（手動指定した実行ファイル）と `last_profile`（最後に選んだプロファイル）。
  知らない項目は無視し、足りない項目は既定値で読む
- `profile.toml` は `name` / `created_at` / `last_played_at` / `last_save`。日時は RFC 3339（UTC）
- プロファイルの ID はフォルダ名。名前の ASCII 英数字を小文字にして残りを `-` にしたもの（`Krastorio 2` → `krastorio-2`）。
  英数字が残らない名前（日本語だけなど）は `profile`。重複したら `-2` `-3` を付ける。名前を変えても ID は変えない
- 削除は `profiles\` 直下の、`profile.toml` があるフォルダだけを対象にする（中のセーブごと消える。確認ダイアログを出す）
- 複製ではログ（`factorio-current.log` など）・`.lock`・`temp\` をコピーしない
- `config\config.ini` の `[path]` はプロファイルのフォルダを指すので、複製するとずれる。M3 では起動のたびに書き直す

開発中は環境変数 `FACTORIO_LAUNCHER_DATA_DIR` でデータの場所を変え、本物のデータを触らない。
`.cargo/config.toml` でこの変数をリポジトリ直下の `dev-data/` に向けているので、`cargo run` では自動で `dev-data/` を使う
（ビルドした exe を直接起動したときは `%APPDATA%\factorio-launcher`）。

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
  - 右: 選択中のプロファイルの詳細。タブで「Mod」「セーブ」「設定」（設定タブは名前の変更とフォルダを開く）
  - 右上: 「設定」ボタン。使用中の Factorio（バージョン・場所）、Factorio の場所の指定、自動で見つけた Factorio の一覧、
    データフォルダを出す
  - 下の行: つまみの縦縞と、右端に右向き矢印の大きな「プレイ」ボタン（M3 までは無効）。起動中は「プレイ中」と表示。
    Factorio が見つからないときだけ、縦縞の左に警告を出す

## 10. クレート構成

| クレート | 役割 |
| --- | --- |
| `factorio-launcher-core` | UI に依存しないロジック。単体テストはここに書く |
| `factorio-launcher` | egui アプリ。テーマ・画面・core の呼び出し |

使っているクレート:
`serde` / `serde_json` / `toml`（設定とメタデータ）、`dirs`（`%APPDATA%` の場所）、`jiff`（日時）、
`thiserror`（エラー型）、`winreg`（Windows のみ。Steam の場所）、`tempfile`（テストのみ）

使う予定のクレート（必要になった時点で追加する）:
`zip`（セーブ・Mod）、`ureq` か `reqwest`（Mod Portal）、`sha1`、`image`（サムネイル）、`tracing`（ログ）、
`rfd`（ファイル選択ダイアログ。今は factorio.exe のパスを入力欄に貼る）

## 11. ロードマップ

- [x] **M0 開発準備**: リポジトリ、Cargo ワークスペース、CI、リリース用ワークフロー
- [x] **M1 UI の土台**: Factorio 風テーマ（色・枠・ボタン・フォント）と画面の骨組み
- [x] **M2 プロファイル**: Factorio の検出、プロファイルの作成・一覧・複製・削除
- [ ] **M3 起動**: 方式 A での起動、プレイ中/終了の検知、既存データの取り込み
- [ ] **M4 Mod 管理**: ローカル zip の追加、有効/無効、`mod-list.json` の生成
- [ ] **M5 Mod Portal**: 検索・ダウンロード・依存関係の解決・更新確認
- [ ] **M6 セーブ管理**: 一覧・サムネイル・バックアップ・プロファイル間コピー・セーブからプロファイル作成
- [ ] **M7 配布**: アプリアイコン、インストーラーかポータブル zip、更新の通知
