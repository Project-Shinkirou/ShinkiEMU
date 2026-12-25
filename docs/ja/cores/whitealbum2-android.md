---
title: Leaf / whitealbum2-Android
description: 実験的な Leaf ネイティブコア（whitealbum2-Android）のフォーマット識別、対応プラットフォーム、ライセンス帰属。
---

# Leaf / whitealbum2-Android

`plugin_id: whitealbum2-Android` · エンジンファミリー: Leaf（`leaf-lscr`） · 表示名: `whitealbum2-Android`

[dorakyuraduang/whitealbum2-Android](https://github.com/dorakyuraduang/whitealbum2-Android) をベースに、組織の適応リポジトリ [Project-Shinkirou/whitealbum2-Android](https://github.com/Project-Shinkirou/whitealbum2-Android) を通じて ShinkiEMU C ABI v4 に対応させた外部コアです。

## 概要

| 項目 | 内容 |
| --- | --- |
| コア識別子 | `plugin_id: whitealbum2-Android` · 表示名 `whitealbum2-Android` · エンジンファミリー `leaf-lscr` |
| ソース・バージョン | 上流 [dorakyuraduang/whitealbum2-Android](https://github.com/dorakyuraduang/whitealbum2-Android/tree/5a1cd00b99ae79a6c9533912d56fa2d4b4aab587) (`main` @ `5a1cd00b`) · [Project-Shinkirou/whitealbum2-Android](https://github.com/Project-Shinkirou/whitealbum2-Android/tree/1d4d844a5b6ac191f36e26a921852ba951397f30) (`shinki` @ `1d4d844a`, `release_sequence = 7`)。固定コミットは [`build/core-producers.toml`](../../../build/core-producers.toml) および [`build/cores.toml`](../../../build/cores.toml) を参照 |
| ライセンス | [WA2 Noncommercial + NO CLAUDE 1.1](https://github.com/dorakyuraduang/whitealbum2-Android/blob/5a1cd00b99ae79a6c9533912d56fa2d4b4aab587/LICENSE)（上流およびサードパーティーコンポーネントのライセンス表記を同梱） |
| デスクトップ | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | ビルド対象に `aarch64` と `x86_64` を含むが、[`build/cores.toml`](../../../build/cores.toml) に `android_dynamic` の受け入れポリシーが未設定のため、Android Manager の動的コア受け入れはまだ開放されていない |
| iOS | 未対応（署名済み iOS Manager Framework なし） |
| OpenHarmony | 未対応（署名済み OpenHarmony Manager コアなし） |

## フォーマットと識別

Manager が Leaf 作品を識別する際は、候補ディレクトリ直下の `KCAP` または `LAC`（`LAC\0`）アーカイブのみを確認し、索引エントリ範囲の妥当性を検証したうえで、アーカイブ内に同名の空でない `.bnr` と `.txt` シナリオの組が少なくとも 1 組含まれていることを確認します（ファイル名と拡張子の大文字・小文字は区別しません。識別フォーマット ID は `leaf-lscr.bnr`）。

識別ロジックは実行ファイル名や作品タイトルのホワイトリストに依存しません。アーカイブ内容の読み込み、スクリプトのデコード、および起動リソースの検証は、選択したコアが起動時に実行します。

## 実験的ステータスと制限

本コアは現在実験段階にあります（UI 表示名は `whitealbum2-Android`、`release_sequence = 7`）。ディレクトリ識別の一致は Leaf 構造に適合するシナリオアーカイブが存在することを示すのみであり、特定のリリース、ルート、動画、セーブ互換の受け入れが完了していることを意味しません。使用前に、元のゲームファイルと既存セーブデータの独立したバックアップを残してください。

## 上流の帰属とライセンス

コア本体は [WA2 Noncommercial + NO CLAUDE 1.1](https://github.com/dorakyuraduang/whitealbum2-Android/blob/5a1cd00b99ae79a6c9533912d56fa2d4b4aab587/LICENSE) ライセンスを採用しています。配布パッケージには適応リポジトリの `LICENSE`、`NOTICE.md`、`THIRD_PARTY_NOTICES.md`、`MODIFICATIONS.md`、およびコアに組み込まれる以下のサードパーティーコンポーネントの表記を保持します。

- `stb_vorbis`（`third_party/stb/README.md`、`stb_vorbis.c`）
- `wa2_subtitles` およびそのフォント表記（`third_party/wa2_subtitles/LICENSE`、`FONT-NOTICE.txt`）
- `SDL 2.32.10`（`tools/SDL-release-2.32.10/LICENSE.txt`）
- `shinki-emu-abi`（`MIT OR Apache-2.0`）

ビルドとリリースの状況は[コア一覧](https://project-shinkirou.github.io/ja/shinkiemu/cores/)、個々のリリースでの結果は[互換性レポート](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)を参照してください。[コア ABI](../core-abi.md)と[ユーザーガイド](../user-guide.md)もあわせて参照してください。
