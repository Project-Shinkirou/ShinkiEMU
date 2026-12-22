---
title: CrySirror
description: マルチエンジンコア CrySirror のマルチコア構成、33 個の論理サブコア一覧、設定項目と利用ガイド。
---

# CrySirror

`plugin_id: CrySirror`（コアパッケージ ID） · マルチエンジンコア（`family_id: crysirror`、33 個の論理サブコアを収録）

[xmoezzz/CrySirror](https://github.com/xmoezzz/CrySirror) をベースに、組織の適応リポジトリ [Project-Shinkirou/CrySirror](https://github.com/Project-Shinkirou/CrySirror/tree/codex/shinkiemu-all-engines) を通じて ShinkiEMU に対応させた外部コアです。単一のコアパッケージ内で 33 のビジュアルノベル・ゲームエンジンファミリー向けにネイティブランタイムを提供します。

## 概要

| 項目 | 内容 |
| --- | --- |
| コア識別子 | コアパッケージ `plugin_id: CrySirror`（`family_id: crysirror`）、実行時に 33 個の独立した論理コア ID をエクスポート |
| ソース・バージョン | 上流 [xmoezzz/CrySirror](https://github.com/xmoezzz/CrySirror/tree/f838310b3951eebe49a072a7fe4813c2a8dcacec) (`main` @ `f838310b`) · [Project-Shinkirou/CrySirror](https://github.com/Project-Shinkirou/CrySirror/tree/25151a42dd4ef6a140b1904d72fdd34b118a01f1) (`Shinki` @ `25151a42`, `release_sequence = 13`)。固定コミットは [`build/core-producers.toml`](../../../build/core-producers.toml) および [`build/cores.toml`](../../../build/cores.toml) を参照 |
| ライセンス | `MPL-2.0`（`LICENSE`、`crates/crysirror-shinkiemu/MODIFICATIONS.md`、`crates/crysirror-formats-arc/LICENSE.md` を保持） |
| デスクトップ | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` / `x86_64`（単独の動的コア、`android_dynamic`: `minimum_release = 2`、`requires_context = true`） |
| iOS | 未対応（署名済み iOS Framework なし） |
| OpenHarmony | 未対応（OpenHarmony 向けコアビルドなし） |

## マルチコア構成と設定

CrySirror は C ABI v3 の `shinki.emu.multi_core` v1 拡張を用い、**単一の動的ライブラリ**で Manager に **33 個の論理コア**を公開します。インストール、更新、アンインストールは `CrySirror` コアパッケージ単位で行い、ゲームの紐付けとエンジン設定は具体的な論理サブコア単位で細かく制御できます。

- **サブコア単位のグローバル既定設定（Manager 0.4.1 以降）**：Manager の**コア**ページで `CrySirror` コアパッケージを展開すると、各論理サブコアごとにグローバルな既定パラメーターを設定・リセットできます。論理コアがパス種別フィルター拡張（`shinki.emu.config_paths`）を宣言している場合、Manager はファイルやディレクトリの選択時にパスをリアルタイムで検証します。
- **互換性レポートに記載するコア ID**：コミュニティへ互換性レポートやトラブルシュート情報を提出する際は、コア ID に実際に実行した**正確な論理コア ID**（例：`crysirror-qlie`、`crysirror-ethornell`）を記載してください。**パッケージ名の `CrySirror` は記載しないでください。**
- **他のコアとの共存**：特定のエンジンファミリーに専用コア（`rfvp`、`siglus_rs`、`ethornell-rs`、`shinki.emu.cmvs` など）と CrySirror の論理サブコアの両方が存在する場合、両者は完全に独立しており、ユーザーはゲーム設定から自由に実装を切り替えられます。

## 33 個の論理サブコア一覧

下表は [`build/cores.toml`](../../../build/cores.toml) の宣言と一致しています。

| 論理コア ID（`id`） | エンジンファミリー ID（`family_id`） | ファミリー名（`family_name`） |
| --- | --- | --- |
| `crysirror-qlie` | `qlie` | QLIE |
| `crysirror-avg32` | `avg32` | AVG32 |
| `crysirror-reallive` | `reallive` | RealLive |
| `crysirror-krkr` | `krkr` | KiriKiri |
| `crysirror-siglus` | `siglus` | Siglus |
| `crysirror-ethornell` | `ethornell` | BGI |
| `crysirror-softpal` | `softpal` | SoftPAL |
| `crysirror-fvp` | `fvp` | RFVP |
| `crysirror-onscripter` | `onscripter` | NScripter |
| `crysirror-adv32` | `adv32` | CIRCUS |
| `crysirror-catsystem2` | `catsystem2` | CatSystem2 |
| `crysirror-majiro` | `majiro` | Majiro |
| `crysirror-system4` | `system4` | System4 |
| `crysirror-system-nnn` | `system-nnn` | System-NNN |
| `crysirror-sugarpot` | `sugarpot` | SugarPot |
| `crysirror-rscript` | `rscript` | codeX RScript |
| `crysirror-n-system` | `n-system` | N-System |
| `crysirror-n2system` | `n2system` | N2System |
| `crysirror-malie` | `malie` | Malie |
| `crysirror-willplus` | `willplus` | WillPlus |
| `crysirror-cmvs` | `cmvs` | CMVS |
| `crysirror-cvns` | `cvns` | CVNS |
| `crysirror-exhibit` | `exhibit` | ExHibit |
| `crysirror-musica` | `musica` | minori |
| `crysirror-cm3d2` | `cm3d2` | CM3D2 |
| `crysirror-com3d2` | `com3d2` | COM3D2 |
| `crysirror-amanatsu` | `amanatsu` | AmanatsuLocation |
| `crysirror-renpy` | `renpy` | Ren'Py |
| `crysirror-cocos2d-x` | `cocos2d-x` | Cocos2d-x |
| `crysirror-tyranoscript` | `tyranoscript` | TyranoScript |
| `crysirror-unity` | `unity` | Unity |
| `crysirror-flash` | `flash` | Flash |
| `crysirror-naughty-dog` | `naughty-dog` | Naughty Dog (Uncharted 2) |

Manager は上限付きのファイルヘッダー、ディレクトリ構成、起動設定から上記のエンジンファミリーを識別します（詳細は[コア ABI — ディレクトリ識別](../core-abi.md#ディレクトリ識別)を参照してください）。論理コアが一覧に含まれていることは、コアパッケージが対応するフロントエンドとランタイムの入口を提供していることを示すのみであり、そのエンジンファミリーのすべての市販作品、暗号化バリアント、機能の互換検証が完了していることを意味しません。

## 主なエンジンの設定とテスト補足

### QLIE（`crysirror-qlie`）

- **`skip_disc_check`**：物理ディスク認証をスキップするかどうかを指定します。既定値は `false`（無効）です。正規のゲームをローカルにインストール済みでディスクチェックを省略する必要がある場合は、明示的に有効にしてください。
- **`font_locale`**：フォントの言語優先設定を指定します。簡体字中国語の翻訳版を実行する場合は `zh-Hans` を設定できます。
- **`mixed_resource_names`**：混在エンコーディングのリソース名を有効にするスイッチです。Silvana GBK 翻訳ランチャーなど、元のエンコーディングとは異なるパスをリソースパックに混在させているリリースで有効にしてください。
- **オフライン上書きパッチレシピ**：リポジトリに組み込み Luau レシピの例 [`Source/Tools/shinki-emu-patch/examples/qlie-overlay/qlie-overlay-local.luau`](../../../Source/Tools/shinki-emu-patch/examples/qlie-overlay/qlie-overlay-local.luau) を用意しています。ローカルの `translation.pack` や Silvana ランチャー内の翻訳リソースを、元のゲームデータを変更せずに独立したオーバーレイボリュームへオフラインで梱包できます。

### NScripter / ONScripter（`crysirror-onscripter`）

Manager が NScripter ファミリーとして識別した作品では、`crysirror-onscripter` が現在利用できるネイティブ論理コアです。ゲーム設定で `CrySirror` 配下の `crysirror-onscripter` を選択して読み込みやテストを行ってください。

### ヘッドレスモードの早送り（Headless）

`shinki-emu-headless` を用いた自動回帰テストや長時間進行の画面検証では、コア設定項目 `headless_steps_per_frame` で 1 フレームあたりの進行ステップ数（有効範囲 `1..=8`）を設定し、`--audio-device nullaudiodevice` の無音オーディオデバイスと併用して進行を高速化できます。

ビルドとリリースの状況は[コア一覧](https://project-shinkirou.github.io/ja/shinkiemu/cores/)、個々のリリースでの結果は[互換性レポート](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)を参照してください。[コア ABI](../core-abi.md)と[ユーザーガイド](../user-guide.md)もあわせて参照してください。
