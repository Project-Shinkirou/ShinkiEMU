---
title: ShinkiEMU Manager 0.4.0
description: OpenHarmony hardware acceleration, GPU backend watchdog, pure-WGSL filter suite, and shinki-pack mobile assembly.
---

# ShinkiEMU Manager 0.4.0

- **OpenHarmony Hardware Acceleration & Native GPU Backend Selection**: Added OpenHarmony hardware acceleration via `wgpu 30.0.1` (`OhosNdkWindowHandle` EGL/GLES) + `slint 1.18.1` (`FemtoVGWGPURenderer`) with automatic `SoftwareRenderer` fallback. Switched default GPU backend priority to platform-native first (DX12 on Windows, Metal on macOS/iOS, Vulkan on Linux/Android) with a Settings switcher, startup crash-recovery watchdog, and active GPU adapter display.
- **Mobile Same-Thread `GpuStage` & Load-Time Asset Filter Extension (`GpuSceneServiceV3`)**: Enabled zero-readback GPU scene compositing on Android and OpenHarmony inside Slint's `BeforeRendering` render thread. Added `GpuSceneServiceV3` load-time per-asset GPU scaling/filtering with alpha-safe sprite handling, mobile/desktop VRAM LRU caps, and automatic whole-frame filter bypass so high-resolution assets and HiDPI text remain lossless.
- **Expanded Pure-WGSL Built-in Filter Suite (Zero ORT / Zero DXC)**: Added pure-WGSL `realesr-animevideov3` (`SRVGGNetCompact` 2×/3×/4×), full `Anime4K v4.0.1` (`Restore` / `Upscale` / `Upscale+Denoise` in `S`/`M`/`L`/`VL` and `Mode A`/`B`/`C`), `xBRZ` (2×/3×/4×), AMD FSR 1.0 (`EASU` + `RCAS`), `Deband`, and `SharpBilinear` filters across all platforms.
- **Standalone Mobile Assembly (`shinki-pack`) & Slimmed Release Packaging**: Reduced iOS/OHOS base packaging code by ~77%, introduced the standalone `shinki-pack` CLI and two-stage `assemble-mobile.yml` CI workflow so base `.ipa`/`.hap` bundles can be assembled freely with independent v2 mobile core packages.
- **Library Scan Reliability Fix**: Replaced nested SQLite transactions inside scan batches with savepoints and isolated per-game patch receipt mismatches during general library scans so one incompatible patch directory never aborts or rolls back the rest of a folder scan.

This release includes Windows x64, Linux x64, macOS Universal, Android, self-resign iOS device IPA, and OpenHarmony HAP base packages. iOS and OpenHarmony base bundles ship without embedded cores; use `shinki-pack` or `assemble-mobile.yml` to assemble cores.
