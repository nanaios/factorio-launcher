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

探す順番:

1. 設定で手動指定されたパス
2. Steam: `libraryfolders.vdf` からライブラリを列挙し、`steamapps\common\Factorio\bin\x64\factorio.exe` を探す
3. スタンドアロン: `C:\Program Files\Factorio\bin\x64\factorio.exe`
4. レジストリのアンインストール情報（未検証）

バージョンは `<インストール先>\data\base\info.json` の `version` で読む（例: `2.1.25`）。
DLC の有無は `data\space-age` などのフォルダがあるかで判定する。

## 6. Mod の扱い

- Mod 本体は `cache/mods/<name>_<version>.zip` に 1 回だけ保存する
- プロファイルの `mods/` には **ハードリンク** を張る（同じドライブなら容量を食わない）。別ドライブならコピー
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
      profile.toml           プロファイルの名前・アイコン・作成日・最後に遊んだセーブ
      config\config.ini      方式 A 用の Factorio 設定
      mods\                  ハードリンクされた Mod + mod-list.json + mod-settings.dat
      saves\
```

開発中は環境変数（例: `FACTORIO_LAUNCHER_DATA_DIR`）でデータの場所を `dev-data/` に変えられるようにして、本物のデータを触らない。

## 9. Factorio 風 UI の方針

- テーマは egui の `Visuals` / `Style` を上書きし、足りない部分は `Painter` で自前描画する
- 見た目の要素:
  - 外側はダークグレーのパネル、内側は一段暗いくぼんだパネル
  - 枠は左上が明るく右下が暗い面取り（ベベル）
  - 見出しはクリーム色の太字、ホバーはオレンジ
  - 「プレイ」など決定は緑、「戻る」「削除」は赤のボタン
  - ウィンドウのタイトルバーにドラッグハンドル風の縞模様
- フォント:
  - 英数字は Titillium Web（SIL Open Font License）を同梱
  - egui の既定フォントには日本語が入っていないので、Noto Sans JP（OFL）を同梱するか、Yu Gothic / Meiryo をフォールバックとして読み込む
- **Factorio 本体の画像・アイコン・音声は同梱しない**（Wube Software の著作物）。見た目は色と形で寄せる
- 画面構成（CurseForge のインスタンス画面に相当）:
  - 左: プロファイル一覧（アイコン・名前・Factorio バージョン・Mod 数）
  - 右: 選択中のプロファイルの詳細。タブで「Mod」「セーブ」「設定」
  - 右下: 大きな「プレイ」ボタン。起動中は「プレイ中」と表示

## 10. クレート構成

| クレート | 役割 |
| --- | --- |
| `factorio-launcher-core` | UI に依存しないロジック。単体テストはここに書く |
| `factorio-launcher` | egui アプリ。テーマ・画面・core の呼び出し |

使う予定のクレート（必要になった時点で追加する）:
`serde` / `serde_json` / `toml`（設定とメタデータ）、`directories`（データフォルダ）、`zip`（セーブ・Mod）、
`ureq` か `reqwest`（Mod Portal）、`sha1`、`thiserror` / `anyhow`、`image`（サムネイル）、`tracing`（ログ）

## 11. ロードマップ

- [x] **M0 開発準備**: リポジトリ、Cargo ワークスペース、CI、リリース用ワークフロー
- [ ] **M1 UI の土台**: Factorio 風テーマ（色・枠・ボタン・フォント）と画面の骨組み
- [ ] **M2 プロファイル**: Factorio の検出、プロファイルの作成・一覧・複製・削除
- [ ] **M3 起動**: 方式 A での起動、プレイ中/終了の検知、既存データの取り込み
- [ ] **M4 Mod 管理**: ローカル zip の追加、有効/無効、`mod-list.json` の生成
- [ ] **M5 Mod Portal**: 検索・ダウンロード・依存関係の解決・更新確認
- [ ] **M6 セーブ管理**: 一覧・サムネイル・バックアップ・プロファイル間コピー・セーブからプロファイル作成
- [ ] **M7 配布**: アプリアイコン、インストーラーかポータブル zip、更新の通知
