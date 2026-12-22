---
title: KrKr2
description: モバイル Manager 向けの独立したネイティブ KrKr2 コアの対応プラットフォーム、フォーマット検出、ビルド要件。
---

# KrKr2

`plugin_id: krkr2` · エンジンファミリー: KiriKiri（`krkr`）

## 概要

| 項目 | 内容 |
| --- | --- |
| コア識別子 | `plugin_id: krkr2` · 表示名 `KrKr2` · エンジンファミリー `krkr` |
| ソース・バージョン | 上流 [2468785842/krkr2](https://github.com/2468785842/krkr2/tree/55cd95ed552b53fe9e6748fbe1f32478c3770d76) (`main` @ `55cd95ed`) · [Project-Shinkirou/krkr2](https://github.com/Project-Shinkirou/krkr2/tree/708768390f4505740bc876679869fb84b8b5490f) (`shinki` @ `70876839`, `release_sequence = 6`)。固定リビジョンは [`build/core-producers.toml`](../../../build/core-producers.toml) および [`build/cores.toml`](../../../build/cores.toml) を参照 |
| ライセンス | `LicenseRef-KiriKiri2`（元のライセンスおよび変更範囲は適応リポジトリの `LICENSE`、`MODIFICATIONS.md` を参照） |
| デスクトップ | 未対応（モバイル専用ビルド。デスクトップの KiriKiri は [`kirikiroid2-web`](kirikiroid2-web.md) を使用） |
| Android | `aarch64` / `x86_64`（単独の動的コア ZIP、`android_dynamic`: `minimum_release = 2`、`requires_context = true`。対応する Java/JNI ホストは Manager APK に同梱され、`host_commit` で検証） |
| iOS | iOS Manager に署名済み Framework として同梱（`ios_resource_subdir = "cores/krkr2"`、単独コアパッケージ非対応） |
| OpenHarmony | 未対応（Android 単独コア ZIP または iOS 署名済み Framework としてのみビルド） |

## フォーマットと選択

単独の `startup.tjs` 検出時の信頼度は 9400、`data.xp3` は 9300 です。既存の [`kirikiroid2-web`](kirikiroid2-web.md) は別 ID のままで、一致時は従来どおり 9500 で優先されます。両方のコアを導入している Android 端末でこの実装を使う場合は、ゲーム設定から手動で `krkr2` を選択してください。フォーマットの検出結果は個々のゲームの互換性を保証しません。

## ネイティブ動作とパッケージング

アダプターはこの上流独自のモジュール化 C++ TJS VM、KAG、描画、プラグイン、フォント、セーブ・設定経路を使用します。`kirikiroid2-web` への転送は行いません。元のゲームテクスチャは不変の CPU フレームリースとして公開し、一時停止、再開、入力はネイティブの owner スレッドに渡します。キャンセルと終了時にはワーカースレッドの終了を待ちます。

パッケージングと配布面では、Android 向けには単独の動的コア ZIP（`arm64-v8a` / `x86_64`）として配布し、独立した名前空間の Java/JNI ホストを Manager APK に組み込みます。iOS 向けには分離したネイティブ静的シンボルクロージャをリンクし、署名済み Framework として iOS Manager に同梱し、独立したリソースサブディレクトリ `cores/krkr2` を使用します。本コアはデスクトップや OpenHarmony 向けのコアパッケージを提供しません。リリース受け入れと実ゲームの互換性は別途記録します。

## ビルド前提条件

ビルドには対象 SDK、GNU Bison、および本コア専用の vcpkg 依存クロージャが必要です。

- **Linux ホスト**：Yasm が必要です（Ubuntu では `apt-get install yasm`）。固定バージョンの FFmpeg x86/x64 レシピが依存関係の準備中にこのツールを検出します。
- **macOS ホスト**：x86/x64 向け入力をビルドする場合も同様に Yasm が必要です（`brew install yasm`）。
- **GNU Bison**：文法ファイルには GNU Bison 3.8.2 以降が必要です。macOS では `brew install bison` で導入します。アダプターは `BISON_EXECUTABLE` の実際のバージョンを確認し、Homebrew の keg-only Bison も直接選択します。
- **Apple の静的ビルド**：`rustup component add llvm-tools-preview` の実行が必要です。アダプターは現在の Rust sysroot を優先的に確認し、次に `PATH` 上の同名 LLVM ツールを探します。不足している場合は C++ のコンパイル前に具体的なパスを報告します。

ビルドとリリースの状況は[コア一覧](https://project-shinkirou.github.io/ja/shinkiemu/cores/)、個々のリリースでの結果は[互換性レポート](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)を参照してください。[コア ABI](../core-abi.md)と[ユーザーガイド](../user-guide.md)もあわせて参照してください。
