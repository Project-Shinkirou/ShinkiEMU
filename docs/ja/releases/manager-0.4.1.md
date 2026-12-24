---
title: ShinkiEMU Manager 0.4.1
description: マルチコア論理エンジン別既定設定、Steam/PC 版 MAGES. 検出と 0.4.0 全機能収録。
---

# ShinkiEMU Manager 0.4.1

- **マルチコアのエンジン別グローバル既定設定と多言語対応**：コア管理ページでマルチコアパッケージ（CrySirror の 33 サブコア等）内の各論理エンジンごとに既定設定・リセット・フォント等のファイル選択（`shinki.emu.config_paths`）を行えるようになり、主要オプション項目の `zh-CN` / `ja` / `en` ローカライズに対応しました。
- **Steam / PC 版 MAGES. タイトルの自動検出**：Steam 版『STEINS;GATE』・『STEINS;GATE 0』および PC 版『Memories Off 6 ~T-Wave~』のディレクトリ構成検出を追加し、`impacto 1.0.0-shinki-11`（`GPL-2.0-only`）に対応しました。
- **0.4.0 の全機能・修正を収録**：OpenHarmony ハードウェアアクセラレーション、ネイティブ GPU バックエンド優先選択、Android/OHOS 同スレッド `GpuStage` と `GpuSceneServiceV3` アセット単位フィルタ、純 WGSL フィルタ群（`realesr-animevideov3` / `Anime4K v4.0.1` 全系統 / `xBRZ` / AMD FSR 1.0 / `Deband` / `SharpBilinear`）、`shinki-pack` 独立アセンブリ、一括スキャンのセーブポイント分離修正を含みます。

本リリースには Windows x64、Linux x64、macOS Universal、Android ユニバーサル APK、自己署名向け iOS IPA、OpenHarmony HAP が含まれます。
