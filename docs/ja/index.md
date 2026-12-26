---
title: ShinkiEMU ドキュメント
description: ビジュアルノベルプレイヤー・コミュニティ参加者・パッチ作者・開発者向けの ShinkiEMU 総合ドキュメント案内。
---

# ShinkiEMU ドキュメント

ShinkiEMU は、クロスプラットフォーム対応のゲームライブラリマネージャー **Manager** とモジュール式の**ネイティブエンジンコア**で構成され、現代の PC やスマートフォンでビジュアルノベルをネイティブ動作させます。Manager は 100 エンジン系統の自動検出、コア導入、メタデータ同期、ストアダウンロード、AI リアルタイム翻訳、純粋 WGSL 高画質フィルター、サンドボックス化 Luau パッチを担い、各コアは元のエンジンの VM・描画・音声・メニュー・セーブ仕様を保ちます。共有ランタイム基盤は姉妹プロジェクトの [RoukakuEngine](https://github.com/Project-Shinkirou/RoukakuEngine) から提供されています。

デスクトップ版 Chrome または Edge で [Web Manager](https://project-shinkirou.github.io/shinkiemu/manager/stable/) を開き、「コア」で対応する Web コアをインストールしてから、「ライブラリ」でゲームフォルダーを選びます。Web 版にコアは同梱されていません。デスクトップ用の動的ライブラリは使用できません。

## はじめての方へ（プレイヤー）

- [クイックスタート](quick-start.md)：ロケール変更不要で 3 分でダウンロード・ゲーム追加・コア導入・起動まで完了。
- [ユーザーガイド](user-guide.md)：ライブラリ検索・絞り込み、コア管理、ゲーム内メニューとコントローラー設定、Steam/DLsite ダウンロード、AI リアルタイム翻訳、Anime4K/Real-ESRGAN/FSR フィルター、Luau パッチ、原版セーブ互換。
- [モバイル導入・コア組み込みガイド](mobile-guide.md)：Android / iOS / OpenHarmony 向けの PC ゲーム転送、Shift-JIS 文字化け防止、ストレージ権限、`shinki-pack` および GitHub Actions でのコア組み込み手順。
- [トラブルシューティング](troubleshooting.md)：ゲーム検出失敗、文字化け・豆腐文字、操作や暗転、リアルタイム翻訳、Linux AppImage ランタイム、Android 権限、DLsite 診断、安全なログ共有。

## コミュニティと参加

- [プレイヤー向けコミュニティ参加ガイド](community-guide.md)：**プログラミング・Git 不要！** 1 分で作品要望を出し、Manager から互換性レポートを投稿し、正確なステータス評価やブラウザー上での翻訳協力を行う方法。
- [コントリビュートガイド](contributing.md)：AI ツール活用、4 段階の貢献ステップ、UI 翻訳（`.po`）、リポジトリ間の PR 振り分け、クレジット表記、ライセンス・データ境界。
- [メタデータとパッチ投稿](metadata.md)：互換性レポート基準、Luau パッチ提出、メンテナー審査（Intake）、`v1`/`v2`/`v3` スナップショット設計。
- [GitHub Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions)：質問、フィルター設定や翻訳プロンプトの共有、プレイ報告。

## パッチ作者・開発者向け

- [アーキテクチャとソースコード案内](architecture.md)：リポジトリ全体の構成、21 個の Cargo crate の役割、Slint UI・エンジン検出（`shinki-emu-probe`）・フィルター・翻訳・ストアプロバイダーの開発手順。
- [ソースからのビルド](build-and-release.md)：Cargo ビルド手順、固定ツールチェーン、vcpkg / CoreKit、各プラットフォーム（Windows / Linux / macOS / Android / iOS / OpenHarmony）の前提条件。
- [コア開発・エンジン移植ガイド](core-development.md)：ShinkiEMU CoreKit による新規コア開発（`tilefix` サンプル解説）および既存オープンソースエンジンの移植手順と受け入れチェックリスト。
- [コア ABI と SDK](core-abi.md) · CoreKit ABI v4 · 機能交渉、セッション、コアパッケージ
- [Luau パッチ作成・サンドボックス API ガイド](patch-authoring.md)：翻訳チームやパッチ作者向けの `ctx.*` サンドボックス API 完全リファレンス、機能ビット検証、QLIE サンプル解説、ローカル CLI テスト手順。
- [ヘッドレス実行と UI 撮影](headless.md)：`shinki-emu-headless` による描画検証、入力再生、null 音声、ピクセル基準比較、Manager の 3 言語ライト／ダーク画面撮影。
- [CLI・環境変数リファレンス](cli-reference.md)：`shinki-emu-manager`、`shinki-emu-headless`、`shinki-pack`、`cargo xtask` の全サブコマンド、環境変数、6 プラットフォームのデータ保存先一覧。
- [リリース・メンテナー手順書](release-runbook.md)：パッケージング・署名、0 コアモバイル基本パッケージと 2 段階リリース、外部コアのバージョニング、リリース履歴。

## コアの概念と各コア仕様

ShinkiEMU では、**エンジン系統（family）**が元のエンジン形式を、**コア（core）**がその具体的実装を、**`plugin_id`** が導入・コアカタログ・互換性レポートで用いる大文字・小文字区別の識別子を表します（`shinki.emu.musica` と `ReMinori` は同じ Musica 系統ですが、実行系・設定・セーブは独立しています）。

### 独自実装コア（First-Party）

- [Shinki Musica](cores/shinki-emu-musica.md)（`shinki.emu.musica` · Musica）
- [Shinki CMVS](cores/shinki-emu-cmvs.md)（`shinki.emu.cmvs` · CMVS）
- [Shinki ADV32](cores/shinki-emu-adv32.md)（`shinki.emu.adv32` · CIRCUS ADV32）
- [Shinki Lucifen](cores/shinki-emu-lucifen.md)（`shinki.emu.lucifen` · Lucifen）
- [FlyingShine DSF](cores/flyingshine-dsf.md)（`shinki.emu.flyingshine-dsf` · FlyingShine DSF）

### 外部エンジン適応コア（Third-Party Adapters）

- [RFVP](cores/rfvp.md)（`rfvp` · FVP） · [Siglus](cores/siglus-rs.md)（`siglus_rs` · SiglusEngine） · [Art3m1s](cores/art3m1s-core.md)（`art3m1s-core` · Artemis） · [Sena](cores/sena-rs.md)（`sena-rs` · SoftPAL） · [ethornell-rs](cores/ethornell-rs.md)（`ethornell-rs` · BGI / Ethornell）
- [KiriKiri2](cores/kirikiroid2-web.md)（`kirikiroid2-web` · KiriKiri） · [KrKr2](cores/krkr2.md)（`krkr2` · KiriKiri モバイル） · [ReMinori](cores/reminori.md)（`ReMinori` · Musica） · [cmvs-rs](cores/cmvs-rs.md)（`cmvs-rs` · CMVS / CVNS）
- [impacto](cores/impacto.md)（`impacto` · MAGES.） · [Ren’Py](cores/renpy.md)（`renpy` · Ren’Py） · [whitealbum2-Android](cores/whitealbum2-android.md)（`whitealbum2-Android` · Leaf）
- [CrySirror](cores/crysirror.md)（`CrySirror` · 単一ライブラリ多エンジンコア。QLIE、AVG32、RealLive、CatSystem2、NScripter など 33 論理コアを収録）

最新の公開コアは[コアカタログ](https://project-shinkirou.github.io/ja/shinkiemu/cores/)、作品別の実測結果は[互換性一覧](https://project-shinkirou.github.io/ja/shinkiemu/compatibility/)をご確認ください。
