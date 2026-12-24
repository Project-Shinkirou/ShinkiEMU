---
title: ShinkiEMU Manager 0.4.1
description: Multi-core per-engine global defaults, Steam/PC MAGES. detection, and full 0.4.0 upgrades.
---

# ShinkiEMU Manager 0.4.1

- **Multi-Core Per-Engine Global Defaults & Localized Options**: Core Management now lets you select, configure, and reset global defaults independently for each logical engine inside a multi-core package (such as CrySirror's 33 sub-cores), including global file picking/validation via `shinki.emu.config_paths` and localized `zh-CN` / `ja` / `en` labels for common core options.
- **Steam / PC MAGES. Game Detection**: Added detection for Steam *STEINS;GATE*, Steam *STEINS;GATE 0* (`USRDIR/script.mpk` + `USRDIR/system.mpk`), and PC *Memories Off 6 ~T-Wave~* (`data/script.cpk` + `data/mes00.cpk`), matching `impacto 1.0.0-shinki-11` (`GPL-2.0-only`).
- **Includes All 0.4.0 Platform, GPU & Filter Upgrades**: OpenHarmony `wgpu 30.0.1` + Slint `FemtoVGWGPURenderer` hardware acceleration, native-first GPU backend selection with startup watchdog, Android/OHOS same-thread zero-readback `GpuStage`, `GpuSceneServiceV3` load-time per-asset GPU filtering, pure-WGSL built-in filters (`realesr-animevideov3`, full `Anime4K v4.0.1`, `xBRZ`, AMD FSR 1.0, `Deband`, `SharpBilinear`), standalone `shinki-pack` mobile assembly, and isolated per-game library scan savepoints.

This release includes Windows x64, Linux x64, macOS Universal, Android universal APK, self-resign iOS device IPA, and OpenHarmony HAP base packages.
