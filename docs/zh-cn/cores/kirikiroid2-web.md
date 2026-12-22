---
title: KiriKiri / Kirikiroid2-web
description: KiriKiri / Kirikiroid2-web 核心的格式、平台支持、原生行为与限制。
---

# KiriKiri / Kirikiroid2-web

`plugin_id: kirikiroid2-web` · 引擎家族：KiriKiri（`krkr`）

## 信息总览

| 项目 | 说明 |
| --- | --- |
| 核心标识 | `plugin_id: kirikiroid2-web` · 显示名称 `KiriKiri2` · 引擎家族 `krkr` |
| 源码与版本 | 上游 [fenghengzhi/kirikiroid2-web](https://github.com/fenghengzhi/kirikiroid2-web/tree/443ccb37b181cebe2cdc4472f0aa8c58b88ed51e) (`web` @ `443ccb37`) · [Project-Shinkirou/kirikiroid2-web](https://github.com/Project-Shinkirou/kirikiroid2-web/tree/86069aaaec8105b0a5ff9ba697e6c7a361397fa4) (`shinki` @ `86069aaa`, `release_sequence = 10`)；固定版本见 [`build/core-producers.toml`](../../../build/core-producers.toml) 与 [`build/cores.toml`](../../../build/cores.toml) |
| 许可证 | `(MIT OR Apache-2.0) AND LicenseRef-KiriKiri2`（保留 `LICENSE`、`shinki/README.md` 及随附的 `layerExImage`、`DroidSansFallback`、`libbpg`、`minizip`、`UnRAR`、`FMOD` 等声明） |
| 桌面平台 | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` / `x86_64`（独立动态核心，`android_dynamic`: `minimum_release = 3`，`requires_context = true`；配套 Java/JNI 宿主随 Manager APK 打包并由 `host_commit` 校验） |
| iOS | 暂不支持（iOS KiriKiri 集成由独立候选负责，当前未纳入此发布；iOS 端可使用 [`krkr2`](krkr2.md)） |
| OpenHarmony | 暂不支持（尚未实现原生 OpenHarmony 宿主与核心适配） |

## 格式

KiriKiri storage 组合 XP3、散文件和原生 KAG/TJS 资源，保留的原生引擎也处理其 PSB/KBAD 路径。挂载顺序遵守原生启动/挂载规则，不能用文件名字母序替代。带 `TJS2100` 标识的补丁脚本是字节码，不是 XP3 或普通文本。

## 原生行为与限制

C++ 核心直接导出统一 ABI，保留原生 VM、渲染、字体、菜单和存档。Cargo query binding 与构建脚本驱动真实原生共享目标。WindowEx overlay 所有权和可重入清理仍由原生生命周期管理，不使用子进程/IPC 游戏宿主。

完整包需要真实原生依赖和所需资源，不能只交付 Rust binding 库。FFmpeg 3.3.9 动态链接，仍须满足对应源码和重链接义务。能加载 XP3 不代表第三方原生插件或特定发行版归档过滤器已经兼容。

构建与发布状态见[核心目录](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/)，具体发行版实测结果见[兼容性报告](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。另见[核心 ABI](../core-abi.md)和[用户指南](../user-guide.md)。
