---
title: ShinkiEMU Manager 0.4.1
description: 多核心子引擎全局默认配置、Steam/PC 版 MAGES. 作品识别与 0.4.0 全套升级。
---

# ShinkiEMU Manager 0.4.1

- **多核心子引擎全局默认配置与字段本地化**：核心管理页现支持按多核心包（如 CrySirror 的 33 个子核心）下的每个逻辑子核心分别配置与重置全局默认值，支持全局默认路径选择与 `shinki.emu.config_paths` 校验，并为常用配置项、分组与选项提供中 / 日 / 英三语本地化。
- **新增 Steam / PC 版 MAGES. 作品识别**：支持自动识别 Steam 版《命运石之门》/《命运石之门 0》（`USRDIR/script.mpk` + `USRDIR/system.mpk`）与 PC 版《秋之回忆 6》（`data/script.cpk` + `data/mes00.cpk`），配套 `impacto 1.0.0-shinki-11`（`GPL-2.0-only`）。
- **完整包含 0.4.0 全部图形、滤镜与稳定性升级**：OpenHarmony `wgpu 30.0.1` + `FemtoVGWGPURenderer` 硬件加速、平台原生优先 GPU 后端与启动看门狗、Android/OHOS 同线程零回读 `GpuStage`、`GpuSceneServiceV3` 资源加载期按资产 GPU 过滤、全套纯 WGSL 滤镜（`realesr-animevideov3` / `Anime4K v4.0.1` 全套 / `xBRZ` / AMD FSR 1.0 / `Deband` / `SharpBilinear`）、`shinki-pack` 移动端独立装配工具，以及本地库扫描嵌套事务与单游戏隔离修复。

本次发布包含 Windows x64、Linux x64、macOS Universal、Android 通用 APK、iOS 自签侧载与 OpenHarmony 基础包。
