---
title: FlyingShine DSF
description: ShinkiEMU 自研 FlyingShine DSF 核心的格式识别、平台支持、存档布局与原生运行行为。
---

# FlyingShine DSF

`plugin_id: shinki.emu.flyingshine-dsf` · 引擎家族：FlyingShine DSF（`flyingshine-dsf`）

这是 ShinkiEMU 团队在独立仓库维护的自研核心，源码见 [Project-Shinkirou/shinki-emu-flyingshine-dsf](https://github.com/Project-Shinkirou/shinki-emu-flyingshine-dsf)。

## 信息总览

| 项目 | 说明 |
| --- | --- |
| 核心标识 | `plugin_id: shinki.emu.flyingshine-dsf` · 显示名称 `Shinki FlyingShine DSF` · 引擎家族 `flyingshine-dsf` |
| 源码与清单 | 独立自研仓库 [Project-Shinkirou/shinki-emu-flyingshine-dsf](https://github.com/Project-Shinkirou/shinki-emu-flyingshine-dsf)；构建与打包声明见 [`build/cores.toml`](../../../build/cores.toml) |
| 许可证 | `GPL-3.0-only`；内置 Noto Sans SC 字体采用 SIL OFL |
| 桌面平台 | Windows x64 · Linux x64 · macOS ARM64 / x64 |
| Android | ARM64 / x64 |
| iOS | ARM64 组装包 |
| OpenHarmony | ARM64 组装包 |

## 格式与识别

Manager 扫描游戏目录时查找根目录直属的 `script.pd`（文件名不区分大小写），在不解析归档资源的前提下校验 `PackOnly` / `PackPlus` 文件头、条目数量及 `0x30` 字节索引边界。识别命中的格式标识为 `packonly` 或 `packplus`。核心在存在时读取配套的 `cg.pd`、`cgx.pd`、`bgm.pd`、`se.pd` 与 `voice.pd`。

选定的核心在启动阶段进一步校验并执行 `.dsf` 文本脚本及实际图像、音频与视频资源。目录识别命中仅代表存在结构有效的 `script.pd`，不保证具体发行版或汉化变体全部兼容；商业游戏文件须由用户自行提供。

## 原生行为与存档

核心实现 FlyingShine DSF 文本脚本虚拟机、800×600 画面呈现、图层与文本窗口命令、菜单界面，并通过 CoreKit 完成 Ogg 音频与 AVI 视频播放。无窗口测试支持时钟驱动的 `nullaudiodevice` 音频输出。

存档保存虚拟机位置、调用栈、脚本变量、图层、当前文本页、窗口样式与背景音乐。原版槽位文件布局为：`player000.dat` 自动存档，`player001.dat`–`player100.dat` 对应手动槽位 01–100，`player101.dat` 为 Quick 槽位。核心同时在 `<game>/.shinki/flyingshine/` 保存镜像存档，并导入或同步原版 `global.dat`、`omake.dat` 中已知记录，同时保留无关条目。

CARNIVAL 简体中文 GBK 样本已通过无窗口验证：启动、标题与剧本选择、文本推进、槽位保存/读取恢复以及原版槽位编号。日文原版、其他平台与实体音频输出尚未验证。

## 许可与声明

核心以 `GPL-3.0-only` 发布，包内附带许可证全文、内置 Noto Sans SC 的 OFL 声明、第三方声明与源码固定记录。另见[核心 ABI](../core-abi.md)和[用户指南](../user-guide.md)。
