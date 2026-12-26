---
title: Shinki ADV32
description: CIRCUS ADV32 自社開発コアの対応プラットフォーム、フォーマットと動作、セーブ形式、ローカルヘッドレス実行方法。
---

# Shinki ADV32

`plugin_id: shinki.emu.adv32` · エンジンファミリー: ADV32（`adv32`）

ShinkiEMU チームが独立したリポジトリで保守している自社開発コアです。ソースコードは [Project-Shinkirou/shinki-emu-adv32](https://github.com/Project-Shinkirou/shinki-emu-adv32) を参照してください。ゲームの `AdvData` から MES 命令、CRX 画像、CRM/PCK アーカイブ、ネイティブ音声を読み込み、C ABI 経由で画面を出力します。

## 概要

| 項目 | 内容 |
| --- | --- |
| コア識別子 | `plugin_id: shinki.emu.adv32` · 表示名 `Shinki ADV32` · エンジンファミリー `adv32` |
| ソース・マニフェスト | 独立した自社リポジトリ [Project-Shinkirou/shinki-emu-adv32](https://github.com/Project-Shinkirou/shinki-emu-adv32)。ビルドとパッケージ宣言は [`build/cores.toml`](../../../build/cores.toml) を参照 |
| ライセンス | `GPL-3.0-only`（[`GARbro.txt`](../../licenses/shinki-emu-adv32/GARbro.txt)、[`WINDOWS-FFMPEG.md`](../../licenses/shinki-emu-adv32/WINDOWS-FFMPEG.md)、および同梱の Noto Sans JP / SC の SIL OFL ライセンスを添付） |
| デスクトップ | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` のみ対応（単独の動的コア、`android_dynamic`: `minimum_release = "0.1.0"`、`requires_context = true`）。`x86_64` は未対応（単独 Android パッケージなし） |
| iOS | 未対応（署名済み iOS Framework なし） |
| OpenHarmony | OpenHarmony Manager に署名済み HAP ライブラリ `libshinki_emu_core_adv32.so`（`arm64-v8a`）として同梱（単独コアパッケージの導入は非対応） |

## フォーマットと動作

コアは `AdvData/MES/start.mes` から MES の方言を識別・解析し、`0x9e97`、`0x9f9a`、`0xa6b9`、`0xaab6`、`0xabb6` を受け付けます。その他のスクリプトはブートスクリプトの方言と一致している必要があります。ディレクトリを認識できても、その作品のシナリオルート、メニュー、動画、起動時認証のすべてに対応しているとは限りません。未対応の命令に到達すると、コアはスクリプト名とバイトオフセットを報告します。正規のゲームファイルはユーザー自身で用意し、セーブの初期設定、スロットファイル名の接頭辞、音楽リスト、対応済みの鑑賞データを読み込むために、元の実行ファイルをゲームディレクトリに残してください。

既定では CPU で合成します。Windows、Linux、macOS、Android では、`hardware_compositing` を有効にすると GPU でレイヤーと文字を合成でき、連続アニメーション中に処理中となるフレームは最大 1 枚です（ホスト GPU シーンサービス v2 を備えるホストではネイティブのラスターフォールバックを保持し、C ABI のオフスクリーン経路では引き続き CPU メモリへの読み戻しが必要です）。動画のデコードとピクセル単位のマスク処理はいずれも CPU で実行します。OpenHarmony では CPU 合成と OHAudio を使用します。

元の実行ファイルが指定するフォントがシステムにインストール済みであれば、コアはそのフォントを優先して使います。また、`font_file` を設定してゲームディレクトリ内のフォントファイル（翻訳パッチに付属するフォントなど）を指定することもできます。

スクリプトが起動時認証を要求した場合、Windows コアは元の実行ファイルに記録されたボリューム名とマウント中の光学メディアを照合します。レジストリを使うディスクレス認証には対応しません。ローカルにインストール済みのファイルから直接起動してディスクチェックを省略する場合は、`skip_disc_check` を明示的に有効にしてください（既定は無効）。ヘッドレステストでは、`[{"id":"skip_disc_check","value":{"Bool":true}}]` を `--configuration` で指定したファイルに記述します。

ADV32 は単独の動的コアとして導入・テストします。リリース前に、対象のゲームリリースごとに VM のカバー範囲とオリジナルとのセーブ互換性を検証し、[対応ソース、ライセンス、DLL 差し替え手順](../../licenses/shinki-emu-adv32/WINDOWS-FFMPEG.md)を確認してください。

## セーブ形式

コアはゲームディレクトリの `AdvData/SAVEDATA` を使用し、`system.dat` およびネイティブの `<接頭辞><スロット>.dat` チェックポイントファイルを読み書きします。新しい方言の形式では RGB PNG サムネイルも同時に書き出します。セーブのレイアウトはゲームディレクトリ名ではなく、ブートスクリプトの MES 方言によって決まります。

| MES 方言 | `system.dat` バイト数 | スロットファイル バイト数 | サムネイル出力 |
| --- | ---: | ---: | --- |
| `0x9e97` | 17,692 | 55,296 | なし |
| `0x9f9a` | 19,736 | 72,440 | なし |
| `0xa6b9`、`0xaab6`、`0xabb6` | 21,368 | 356,324 | 128 × 72 RGB PNG |

`system.dat` を書き戻す際は、既存ファイル内の未モデル化バイトをそのまま保持します。一方、スロットファイルを書き戻す際は VM の状態からチェックポイントを再構築するため、元のフィールドをすべて保持するわけではありません。新規スロット作成時は、該当するネイティブファイル名に認識できない既存ファイルが存在しても上書きしません。セーブを移動・交換する前には必ずバックアップを取ってください。Shinki 自身での再読み込みだけではコアの復元経路しか検証できません。本来のネイティブセーブ互換性は、同一リリース上で「Shinki で原版セーブを読み込む」と「元の実行ファイルで Shinki のセーブを読み込む」の双方向で確認する必要があります。

現在の Windows 向け受け入れ候補は Dal Segno（MES `0x9f9a`、セーブ接頭辞 `DS`）です。単独コアとしての製品受け入れゲートを通過したリリースはまだありません。方言やセーブのバイト数が同じでも、その結果が他の Dal Segno の版、パッチ、あるいは別作品にそのまま当てはまるわけではありません。

## ローカルでのヘッドレス実行

単独のヘッドレスプログラムにデスクトップ用の動的ライブラリを読み込んでテストできます。コアの動的ライブラリは [Project-Shinkirou/shinki-emu-adv32](https://github.com/Project-Shinkirou/shinki-emu-adv32) コアリポジトリで、ヘッドレスホストは `ShinkiEMU` Manager リポジトリでそれぞれビルドします。

```sh
# shinki-emu-adv32 コアリポジトリでコアの動的ライブラリをビルド
cargo build --locked -p shinki-emu-core-shinki-emu-adv32

# ShinkiEMU リポジトリでヘッドレスホストをビルドして実行
cargo build --locked -p shinki-emu-headless --no-default-features
./target/debug/shinki-emu-headless run --audio-device nullaudiodevice --core "$core_library" --game-dir "$game_directory" --output "$temporary_output"
```

ネイティブセーブをテストする場合は `--copy-out AdvData/SAVEDATA` を追加すると、セッションが正常終了した後に実行用コピーからセーブディレクトリを取り出し、出力先ディレクトリの `game-copy-out` へエクスポートできます。

ビルドとリリースの状況は[コア一覧](https://project-shinkirou.github.io/ja/shinkiemu/cores/)、個々のリリースでの結果は[互換性レポート](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)を参照してください。[コア ABI](../core-abi.md)と[ユーザーガイド](../user-guide.md)もあわせて参照してください。
