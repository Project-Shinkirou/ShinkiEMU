---
title: Leaf / whitealbum2-Android
description: 实验性 Leaf 原生核心（whitealbum2-Android）的格式识别、平台支持与许可归属。
---

# Leaf / whitealbum2-Android

`plugin_id: whitealbum2-Android` · 引擎家族：Leaf（`leaf`） · 显示名称：`Leaf native (experimental)`

该外部核心基于 [dorakyuraduang/whitealbum2-Android](https://github.com/dorakyuraduang/whitealbum2-Android)，通过组织适配仓库 [Project-Shinkirou/shinki-leaf](https://github.com/Project-Shinkirou/shinki-leaf) 接入 ShinkiEMU C ABI v3。

## 信息总览

| 项目 | 说明 |
| --- | --- |
| 核心标识 | `plugin_id: whitealbum2-Android` · 显示名称 `Leaf native (experimental)` · 引擎家族 `leaf` |
| 源码与版本 | 上游 [dorakyuraduang/whitealbum2-Android](https://github.com/dorakyuraduang/whitealbum2-Android/tree/bf4c1b400962baff13213395f23c668dff7fa60c) (`main` @ `bf4c1b40`) · [Project-Shinkirou/shinki-leaf](https://github.com/Project-Shinkirou/shinki-leaf/tree/093725ab2e317f9b118d914f4e54cabfa1bd3c53) (`main` @ `093725ab`, `release_sequence = 6`)；固定提交见 [`build/core-producers.toml`](../../../build/core-producers.toml) 与 [`build/cores.toml`](../../../build/cores.toml) |
| 许可证 | `MIT`（随核心附带上游与第三方组件许可声明） |
| 桌面平台 | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | 构建目标包含 `aarch64` 与 `x86_64`；[`build/cores.toml`](../../../build/cores.toml) 尚未配置 `android_dynamic` 准入策略，暂未开放 Android Manager 动态核心准入 |
| iOS | 暂不支持（无签名 iOS Manager Framework） |
| OpenHarmony | 暂不支持（无签名 OpenHarmony Manager 核心） |

## 格式与识别

Manager 识别 Leaf 作品时，仅检查候选目录直属的 `KCAP` 或 `LAC`（`LAC\0`）归档，校验其索引条目范围有效，且归档内至少包含一组同名、非空的 `.bnr` 与 `.txt` 剧本配对（文件名与后缀不区分大小写，识别格式标识为 `leaf.bnr`）。

识别逻辑不依赖可执行文件名或作品标题白名单。归档内容读取、脚本解码与启动资源校验均由所选核心在启动阶段执行。

## 实验性状态与限制

当前核心处于实验阶段（界面显示为 `Leaf native (experimental)`，`release_sequence = 6`）。目录识别命中只表明存在符合 Leaf 结构的剧本归档，不代表具体发行版、路线、影片或存档互通已完成验收。使用前请保留原版游戏文件与既有存档的独立备份。

## 上游归属与许可

核心主体采用 `MIT` 许可，分发包保留适配仓库中的 `LICENSE`、`NOTICE.md`、`THIRD_PARTY_NOTICES.md`、`MODIFICATIONS.md`，以及随核心引入的第三方组件声明：

- `stb_vorbis`（`third_party/stb/README.md`、`stb_vorbis.c`）
- `wa2_subtitles` 及其字体声明（`third_party/wa2_subtitles/LICENSE`、`FONT-NOTICE.txt`）
- `SDL 2.32.10`（`tools/SDL-release-2.32.10/LICENSE.txt`）
- `shinki-emu-abi`（`MIT OR Apache-2.0`）

构建与发布状态见[核心目录](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/)，具体发行版实测结果见[兼容性报告](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。另见[核心 ABI](../core-abi.md)和[用户指南](../user-guide.md)。
