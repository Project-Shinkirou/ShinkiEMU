---
title: ShinkiEMU Manager 0.4.0
description: OpenHarmony 硬件加速、原生 GPU 后端看门狗、纯 WGSL 滤镜套件与 shinki-pack 移动端装配。
---

# ShinkiEMU Manager 0.4.0

- **OpenHarmony 硬件加速与原生 GPU 后端优先选择**：基于 `wgpu 30.0.1`（`OhosNdkWindowHandle` EGL/GLES）与 `slint 1.18.1`（`FemtoVGWGPURenderer`）接入 OpenHarmony 硬件加速，异常自动回退 `SoftwareRenderer`。默认图形后端改为平台原生优先（Windows 优先 DX12、macOS/iOS 优先 Metal、Linux/Android 优先 Vulkan），新增设置页切换、启动崩溃自动回退看门狗与当前活动 GPU 适配器展示。
- **移动端同线程 `GpuStage` 与资源加载期 GPU 滤镜（`GpuSceneServiceV3`）**：在 Android 与 OpenHarmony 上打通 Slint 渲染线程同线程零回读 GPU 合成；新增 `GpuSceneServiceV3` 资源加载期按资产 GPU 缩放/过滤服务（立绘 Alpha-Safe 缩放、移动端 192MiB / 桌面 512MiB VRAM LRU 上限、自动跳过整帧重复过滤），完整保留高分立绘与 HiDPI 字体细节。
- **内置纯 WGSL 滤镜套件大幅扩容（零 ORT、零 DXC，全平台通用）**：新增纯 WGSL 实现的 `realesr-animevideov3`（2×/3×/4× `SRVGGNetCompact`）、`Anime4K v4.0.1` 全套（`Restore` / `Upscale` / `Upscale+Denoise` 的 `S`/`M`/`L`/`VL` 及 `Mode A`/`B`/`C`）、`xBRZ`（2×/3×/4×）、AMD FSR 1.0（`EASU` + `RCAS`）、`Deband` 去色带与 `SharpBilinear`。
- **独立移动端装配工具 `shinki-pack` 与两阶段发布流程**：精简约 77% 的 iOS/OHOS 打包代码，新增 `shinki-pack` CLI 与 `assemble-mobile.yml` 工作流，Manager 发布 0-core 基础 `.ipa`/`.hap`，支持按需自由装配任意版本的 v2 移动核心包。
- **本地游戏库扫描修复**：修复批量扫描包含补丁目录时触发 SQLite `cannot start a transaction within a transaction` 崩溃的问题，并将普通目录扫描改为按单游戏隔离，避免单个不兼容补丁目录导致整个目录扫描中断与回滚。

本次发布包含 Windows x64、Linux x64、macOS Universal、Android、iOS 自签侧载与 OpenHarmony 基础包。Android APK 使用正式发布证书；iOS 与 OpenHarmony 基础包默认不内置原生核心，可通过 `shinki-pack` 或 `assemble-mobile.yml` 自由装配。
