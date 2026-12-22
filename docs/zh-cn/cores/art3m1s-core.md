---
title: Artemis / Art3m1s
description: Artemis / Art3m1s 的格式、平台支持、原生行为与限制。
---

# Artemis / Art3m1s

`plugin_id: art3m1s-core` · 引擎家族：Artemis（`artemis`）

## 信息总览

| 项目 | 说明 |
| --- | --- |
| 核心标识 | `plugin_id: art3m1s-core` · 显示名称 `Art3m1s` · 引擎家族 `artemis` |
| 源码与版本 | 上游 [Alphaly2K/art3m1s-core](https://github.com/Alphaly2K/art3m1s-core/tree/eead53799b3add392d8acd7a6f15a26e59147330) (`master` @ `eead5379`) · [Project-Shinkirou/art3m1s-core](https://github.com/Project-Shinkirou/art3m1s-core/tree/662ba51a248079b46b9175d4debf8cacd1781c30) (`shinki` @ `662ba51a`, `release_sequence = 17`)；固定版本见 [`build/core-producers.toml`](../../../build/core-producers.toml) 与 [`build/cores.toml`](../../../build/cores.toml) · 项目分支使用未打标签的上游快照。 `snapshot-eead53799b3a-shinki-17` |
| 许可证 | `MPL-2.0`（保留 `LICENSE`、`crates/shinki-emu-art3m1s-core/THIRD_PARTY_NOTICES.md`、`crates/shinki-emu-art3m1s-core/MODIFICATIONS.md`、`crates/pf8/LICENSE`） |
| 桌面平台 | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` / `x86_64`（独立动态核心，`android_dynamic`: `minimum_release = 2`，`requires_context = true`） |
| iOS | 暂不支持（共享 FFmpeg 静态闭包与原生构建尚未验证） |
| OpenHarmony | 暂不支持（尚未实现原生 OpenHarmony 宿主与核心适配） |

## 格式

Artemis 读取 `system.ini`、PFS（PF6/PF8）及原生剧情/tag/Lua 资源。标准数字补丁卷 `.pfs.000` 至 `.pfs.999` 覆盖基包，活动卷中高编号优先。备份后缀不会自动作为补丁挂载；保留原生散文件与包的优先级。

## 原生行为与限制

核心在各平台使用 Luau，由 Artemis 兼容层提供旧 Lua API，并保留原生图形路径和 FFmpeg。Android 独立核心在激活时通过 `shinki.emu.android_context` 绑定应用上下文。适配层负责调度和设备音频，用有界的只读 CPU 缓冲区交付画面。原生模态对话框通过宿主服务显示，退出游戏只关闭会话。

`extra_archive` 显式选择相对路径 PFS，挂在正常数字补丁链之后；不扫描备份、不重写基包。descriptor 不提供可调渲染尺寸。脚本 `include` 的目标不存在时跳过，音频资源不存在时静音跳过该次播放；未支持的原生 UI/媒体命令仍报错。窗口内的系统光标由 Manager 维护，脚本 `mouse` 标签的 `hide` 只启用空闲自动消隐，`autohide` 给出毫秒时长，未给正数时长时按 1 秒处理。能点击标题界面不代表完整游戏流程可用。

## 存档路径

适配层的可写根目录为 `<游戏>/savedata/`。`system.ini` 中的 `SAVEPATH` 指定其下的相对目录，缺失或归一化后为空时用 `save`。`save0001.dat` 等槽位、`saveg.dat` 和 `system.dat` 默认位于 `<游戏>/savedata/save/`；设为 `SAVEPATH=savedata` 时位于 `<游戏>/savedata/savedata/`。绝对路径或 CSIDL 风格的值会归一化成逻辑前缀，不会直接用作系统路径。已有存档路径不变。

构建与发布状态见[核心目录](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/)，具体发行版实测结果见[兼容性报告](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。另见[核心 ABI](../core-abi.md)和[用户指南](../user-guide.md)。
