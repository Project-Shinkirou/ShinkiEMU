---
title: KiriKiri / Kirikiroid2-web
description: KiriKiri / Kirikiroid2-web コアのフォーマット、対応プラットフォーム、ネイティブ動作、制約。
---

# KiriKiri / Kirikiroid2-web

`plugin_id: kirikiroid2-web` · エンジンファミリー: KiriKiri（`krkr`）

## 概要

| 項目 | 内容 |
| --- | --- |
| コア識別子 | `plugin_id: kirikiroid2-web` · 表示名 `KiriKiri2` · エンジンファミリー `krkr` |
| ソース・バージョン | 上流 [fenghengzhi/kirikiroid2-web](https://github.com/fenghengzhi/kirikiroid2-web/tree/443ccb37b181cebe2cdc4472f0aa8c58b88ed51e) (`web` @ `443ccb37`) · [Project-Shinkirou/kirikiroid2-web](https://github.com/Project-Shinkirou/kirikiroid2-web/tree/86069aaaec8105b0a5ff9ba697e6c7a361397fa4) (`shinki` @ `86069aaa`, `release_sequence = 10`)。固定リビジョンは [`build/core-producers.toml`](../../../build/core-producers.toml) および [`build/cores.toml`](../../../build/cores.toml) を参照 |
| ライセンス | `(MIT OR Apache-2.0) AND LicenseRef-KiriKiri2`（`LICENSE`、`shinki/README.md` および同梱の `layerExImage`、`DroidSansFallback`、`libbpg`、`minizip`、`UnRAR`、`FMOD` などの表記を保持） |
| デスクトップ | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` / `x86_64`（単独の動的コア、`android_dynamic`: `minimum_release = 3`、`requires_context = true`。対応する Java/JNI ホストは Manager APK に同梱され、`host_commit` で検証） |
| iOS | 未対応（iOS 向け KiriKiri 統合は別候補が担当するため本リリースには未収録。iOS では [`krkr2`](krkr2.md) を使用可能） |
| OpenHarmony | 未対応（ネイティブの OpenHarmony ホストおよびコア適応は未実装） |

## フォーマット

KiriKiri の storage は、XP3、ばらファイル、ネイティブの KAG/TJS リソースを組み合わせます。保持しているネイティブエンジンは PSB/KBAD のパスも処理します。マウント順はネイティブの起動・マウント規則に従い、ファイル名のアルファベット順で代用することはできません。`TJS2100` の識別子を持つパッチスクリプトはバイトコードで、XP3 でも通常のテキストでもありません。

## ネイティブ動作と制約

C++ のコアは共通 ABI を直接エクスポートし、ネイティブの VM、描画、フォント、メニュー、セーブを保持します。Cargo の query バインディングとビルドスクリプトが、実際のネイティブ共有ターゲットを駆動します。WindowEx オーバーレイの所有権と再入可能なクリーンアップは引き続きネイティブのライフサイクルが管理し、子プロセスや IPC によるゲームホストは使いません。

完全なパッケージには実際のネイティブ依存関係と必要なリソースが必要で、Rust のバインディングライブラリだけを配布することはできません。FFmpeg 3.3.9 は動的リンクされており、対応ソースの提供と再リンクの義務を満たす必要があります。XP3 を読み込めても、サードパーティーのネイティブプラグインやリリース固有のアーカイブフィルターに対応しているとは限りません。

ビルドとリリースの状況は[コア一覧](https://project-shinkirou.github.io/ja/shinkiemu/cores/)、個々のリリースでの結果は[互換性レポート](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)を参照してください。[コア ABI](../core-abi.md)と[ユーザーガイド](../user-guide.md)もあわせて参照してください。
