---
title: Ren’Py
description: Ren’Py コアのフォーマット、対応プラットフォーム、ストレージ規約、ネイティブ動作、制約。
---

# Ren’Py

`plugin_id: renpy` · エンジンファミリー: Ren’Py（`renpy`）

## 概要

| 項目 | 内容 |
| --- | --- |
| コア識別子 | `plugin_id: renpy` · 表示名 `Ren’Py` · エンジンファミリー `renpy` |
| ソース・バージョン | 上流 [renpy/renpy](https://github.com/renpy/renpy/tree/39895c1e017f0b36ffea2447d97eccd69d76ee1c) (`8.5.3.26051504` @ `39895c1e`) · [Project-Shinkirou/renpy](https://github.com/Project-Shinkirou/renpy/tree/a4129b244ee4f189df2d8330d102c4b0289c6ade) (`shinki` @ `a4129b24`, `release_sequence = 10`)。固定リビジョンは [`build/core-producers.toml`](../../../build/core-producers.toml) および [`build/cores.toml`](../../../build/cores.toml) を参照 |
| ライセンス | `MIT AND LGPL-2.1-or-later`（詳細は [`docs/licenses/renpy/README.md`](../../licenses/renpy/README.md) およびコアパッケージ同梱の `shinki/LICENSE` とソース一覧を参照） |
| デスクトップ | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` / `x86_64`（単独の動的コア、`android_dynamic`: `minimum_release = 3`、`requires_context = false`） |
| iOS | 未対応（AppleNative iOS 静的 Ren’Py ランタイムのビルドは未実行） |
| OpenHarmony | 未対応（OpenHarmony 向け Ren’Py ランタイムは未構築） |

## フォーマットと実行

このコアは公式の Ren’Py ランタイムを組み込んでおり、スクリプトを新しい VM 向けに変換することはしません。スクリプトの実行、Screen Language、ATL、GL2 の合成、メディア、セーブは公式の動作をそのまま使います。固定バージョンの公式 SDK、CPython 3.12.7、Cython 3.2.4、SDL 2.0.20 を組み込み、DLL のチェックサムと出所は `shinki/sdk.json` に記録されています。

### Android の単独コア

Android では `arm64-v8a` と `x86_64` 向けに単独の動的コアをビルドします。固定した公式レシピからソースビルドで CPython 3.12.8、Ren’Py、SDL2、コーデックを構築し、デスクトップ SDK のバイナリーや RAPT の共有ライブラリーは使用しません。`shinki/android_runtime.py` には Ubuntu 24.04 と、`shinki/sdk.json` に記録した NDK r29 Linux アーカイブおよび Cubism 4-r.6.2 ヘッダー SDK が必要です。Cubism Core はゲーム側が提供するため、同梱しません。

コアはインストールされた動的ライブラリと同じ場所の `Resources/` を読み込みます。display は組み込みモジュールのままで、専用の SDL2 EGL pbuffer と GLES で描画し、Manager が表示を担当します。Python リソースには一覧に固定した pure Python パッケージを使い、ビルド機のネイティブ wheel はコピーしません。Linux 以外のホストでは、Linux で作成した対象 ABI のランタイムディレクトリ全体を `RENPY_STATIC_ROOT` に指定します。[Android の前提条件](../build-and-release.md#android)を参照してください。

## ストレージ

このアダプターは Ren’Py 8.5.3 のセーブ場所の動作を維持します。`config.save_directory` が設定されている場合、ランタイムはゲーム内の `<game>/game/saves` と `%APPDATA%/RenPy/<config.save_directory>` を同期します。未設定の場合は `<game>/game/saves` を使います。セーブトークンとバックアップも上流の解決規則に従い、Shinki 専用のデータディレクトリは使用しません。

Beta.3 はトークンと persistent の読み込み前に、旧既定の `%LOCALAPPDATA%/ShinkiEMU/renpy/<game-hash>/saves` から不足ファイルを一度だけバイト単位でコピーします。どちらかのネイティブ保存先に同名ファイルがあれば既存ファイルを優先します。トークンとバックアップは上流の保存先に移し、元ファイルは残します。完了マーカーにより削除済みセーブの再取り込みを防ぎます。失敗時は警告を出し、完了扱いにせず、保存先も変更しません。

Beta.1/beta.2 で `data_directory` を指定した場合はゲームを閉じ、`<旧ディレクトリ>/<game-hash>/saves` の不足ファイルを `<game>/game/saves` にコピーしてください。`tokens` と `backups` はそれぞれ上流の対応ディレクトリにコピーし、既存ファイルを上書きしないでください。既存の安全鍵は保持され、旧鍵のセーブでは Ren’Py の信頼確認が出る場合があります。Manager は廃止されたパスを一度表示します。ログと生成キャッシュは上流の場所を使い、Python インタープリターのバイトコード書き込みは無効のままです。

ストレージ関連の変更の比較ベースラインは上流 `39895c1e017f0b36ffea2447d97eccd69d76ee1c`（適応 fork のマージベース）です。`renpy.py`、`savelocation.py`、`loader.py`、`script.py`、および翻訳出力パスはいずれも変更していません。`main.py` に追加した 5 行のコードは、ネイティブのトークンと persistent ローダーが実行される前に旧セーブの 1 回限りのインポートを呼び出す処理のみです。

## ネイティブ動作と制約

ディレクトリの検出では、ネイティブ C++ で UTF-8 を検証してから `.rpy`、`.rpyc`、`.rpa` のパスを調べます。Python API の呼び出しや CPython の起動は行わず、インタープリターは従来どおりモジュール owner のライフサイクルで作成します。不正な UTF-8、埋め込み NUL、不正なディレクトリパスには引き続き `INVALID_ARGUMENT` を返します。

Windows ビルドでは、Rust のビルド補助スクリプトが公式 SDK の DLL から MSVC インポートライブラリを生成し、それらの SDK ライブラリを display 拡張とコアにリンクします。パッケージには SDK が生成した `renpy/vc_version.py` も含まれます。

Linux ビルドでは、公式 SDK の統合済み `librenpython.so` とネイティブの `display.so` 拡張を使用し、いずれも導入済みコアのパスを基準にランタイムを解決します。（Manager ワークスペースではなく）[Project-Shinkirou/renpy](https://github.com/Project-Shinkirou/renpy) コアリポジトリで `cargo build --locked --release --target x86_64-unknown-linux-gnu -p shinki-emu-core-renpy` を実行すると、コアをビルドして固定版のホスト CPython/Cython インタープリターを準備します。Windows DLL や開発者のシステム環境に導入された Python は使いません。

ランタイムのブリッジは常駐するインタープリターの中に残ります。ネイティブのビルドでは display 拡張と実際の共有コアが生成され、パッケージには対応する SDK の DLL と `Resources/` も必要です。終了時やゲームをまたいで開き直すときもインタープリターとネイティブの状態を片付ける必要があるため、コアの DLL だけをコピーしても動きません。

単独コアのビルド対象は Windows x64/MSVC、Linux x64/GNU、macOS の両アーキテクチャ、Android の両 ABI です。ソースと再リンク用の資料を検証するまでは公開配布できません。iOS と OpenHarmony のビルド制限は [`build/cores.toml`](../../../build/cores.toml) を参照してください。公式の標準アーカイブリーダーはそのまま使い、リリース固有のオフライン変換にはレビュー済みのレシピを使います。Steam、Cubism、Bink、nvdrs、再配布可能な D3DCompiler の DLL は同梱しません。

ランタイムには複数のライセンスが含まれ、そのうち LGPL の依存関係には対応ソースの提供と再リンクの義務があります。公式の表記をすべて保持し、ランタイム全体を MIT と表示してはいけません。

ビルドとリリースの状況は[コア一覧](https://project-shinkirou.github.io/ja/shinkiemu/cores/)、個々のリリースでの結果は[互換性レポート](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)を参照してください。[コア ABI](../core-abi.md)と[ユーザーガイド](../user-guide.md)もあわせて参照してください。
