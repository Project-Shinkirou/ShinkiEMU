---
title: FlyingShine DSF
description: ShinkiEMU 自社開発 FlyingShine DSF コアのフォーマット識別、対応プラットフォーム、セーブ形式、ネイティブ動作。
---

# FlyingShine DSF

`plugin_id: shinki.emu.flyingshine-dsf` · エンジンファミリー: FlyingShine DSF（`flyingshine-dsf`）

ShinkiEMU チームが独立したリポジトリで保守している自社開発コアです。ソースコードは [Project-Shinkirou/shinki-emu-flyingshine-dsf](https://github.com/Project-Shinkirou/shinki-emu-flyingshine-dsf) を参照してください。

## 概要

| 項目 | 内容 |
| --- | --- |
| コア識別子 | `plugin_id: shinki.emu.flyingshine-dsf` · 表示名 `Shinki FlyingShine DSF` · エンジンファミリー `flyingshine-dsf` |
| ソース・マニフェスト | 独立した自社リポジトリ [Project-Shinkirou/shinki-emu-flyingshine-dsf](https://github.com/Project-Shinkirou/shinki-emu-flyingshine-dsf)。ビルドとパッケージ宣言は [`build/cores.toml`](../../../build/cores.toml) を参照 |
| ライセンス | `GPL-3.0-only`。同梱の Noto Sans SC フォントは SIL OFL |
| デスクトップ | Windows x64 · Linux x64 · macOS ARM64 / x64 |
| Android | ARM64 / x64 |
| iOS | ARM64 組み込み用パッケージ |
| OpenHarmony | ARM64 組み込み用パッケージ |

## フォーマットと識別

Manager はゲームディレクトリ直下の `script.pd`（大文字・小文字を区別しない）を確認し、アーカイブ資源を復号せずに `PackOnly` / `PackPlus` ヘッダー、エントリー数、`0x30` バイトのインデックス境界を検証します。識別フォーマット ID は `packonly` または `packplus` です。コアは存在する場合に `cg.pd`、`cgx.pd`、`bgm.pd`、`se.pd`、`voice.pd` を読み込みます。

選択したコアが起動時に `.dsf` テキストスクリプトと実際の画像・音声・動画資源を検証して実行します。ディレクトリ識別の一致は構造に適合する `script.pd` の存在のみを示し、すべてのリリースや翻訳版の互換性を保証するものではありません。市販のゲームファイルはユーザー自身で用意する必要があります。

## ネイティブ動作とセーブ

コアは FlyingShine DSF テキストスクリプト VM、800×600 の画面表示、レイヤーとテキストウィンドウ命令、メニュー画面を実装し、CoreKit 経由で Ogg 音声と AVI 動画を再生します。ヘッドレス実行ではクロック駆動の `nullaudiodevice` を利用できます。

セーブは VM 位置、コールスタック、スクリプト変数、レイヤー、現在のテキストページ、ウィンドウスタイル、BGM を保持します。ネイティブスロットは原版と同じく、`player000.dat` がオートセーブ、`player001.dat`–`player100.dat` が手動スロット 01–100、`player101.dat` がクイックスロットです。コアは `<game>/.shinki/flyingshine/` 以下にもミラーセーブを書き込み、原版 `global.dat` / `omake.dat` の既知レコードを無関係な項目を保持したまま取り込み・同期します。

CARNIVAL 簡体字中国語 GBK サンプルで、起動、タイトル、シナリオ選択、テキスト送り、スロット保存/読込復元、原版スロット番号をヘッドレス検証済みです。日本語原版、他プラットフォーム、物理オーディオ出力は未検証です。

## ライセンスと帰属表記

コアは `GPL-3.0-only` で公開され、パッケージにはライセンス全文、同梱 Noto Sans SC の OFL 表記、第三者表記、固定ソース記録を添付します。[コア ABI](../core-abi.md)と[ユーザーガイド](../user-guide.md)も参照してください。
