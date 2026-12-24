---
title: ShinkiEMU Manager 0.4.0
description: OpenHarmony ハードウェア加速、GPU バックエンド監視、純 WGSL フィルター群と shinki-pack モバイル組み込み。
---

# ShinkiEMU Manager 0.4.0

- **OpenHarmony ハードウェアアクセラレーションとネイティブ GPU バックエンド優先選択**：`wgpu 30.0.1`（EGL/GLES）と `slint 1.18.1`（`FemtoVGWGPURenderer`）による OpenHarmony ハードウェア描画（自動ソフトウェアフォールバック付き）を導入。各プラットフォームでネイティブ GPU バックエンドを既定優先とし、設定画面での切り替え、起動クラッシュ自動復旧ウォッチドッグ、現在の GPU アダプタ表示を追加しました。
- **モバイル同スレッド `GpuStage` とリソース読み込み時 GPU フィルタ（`GpuSceneServiceV3`）**：Android / OpenHarmony でも Slint 描画スレッド上のゼロリードバック GPU 合成を有効化。読み込み時アセット単位フィルタリング（透過立ち絵向け Alpha-Safe 拡大、VRAM LRU 上限、二重フィルタ自動スキップ）により、高解像度素材と HiDPI 文字の精細さを維持します。
- **純 WGSL 組み込みフィルタ群を大幅拡充（ORT / DXC 不要）**：純 WGSL の `realesr-animevideov3`（2×/3×/4×）、`Anime4K v4.0.1` 全系統（`S`/`M`/`L`/`VL`・`Mode A`/`B`/`C`）、`xBRZ`（2×/3×/4×）、AMD FSR 1.0（`EASU` + `RCAS`）、`Deband`、`SharpBilinear` を全プラットフォーム対応で追加しました。
- **独立アセンブリツール `shinki-pack` と二段階モバイル配信**：iOS / OHOS のベースパッケージ処理を約 77% 削減し、ベース `.ipa`/`.hap` と独立 v2 モバイルコアを自由に組み合わせられる `shinki-pack` CLI および `assemble-mobile.yml` を追加しました。
- **ライブラリスキャン修正**：一括スキャン内のネストされた SQLite トランザクションをセーブポイント化し、通常スキャン時に一部のパッチ出力が不整合でも他のゲームの取り込みが中断・ロールバックされないよう改善しました。

本リリースには Windows x64、Linux x64、macOS Universal、Android、自己署名向け iOS IPA、OpenHarmony HAP が含まれます。iOS / OpenHarmony ベースパッケージにはコアは同梱されません。
