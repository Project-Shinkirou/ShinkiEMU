---
title: Ethornell / BGI
description: Ethornell / BGI 核心的格式、平台支持、原生行为与限制。
---

# Ethornell / BGI

`plugin_id: ethornell-rs` · 引擎家族：Ethornell / BGI（`ethornell`）

## 信息总览

| 项目 | 说明 |
| --- | --- |
| 核心标识 | `plugin_id: ethornell-rs` · 显示名称 `ethornell-rs` · 引擎家族 `ethornell` |
| 源码与版本 | 上游 [xmoezzz/ethornell-rs](https://github.com/xmoezzz/ethornell-rs/tree/b1d5f3a0038fdcb272d1b307db9c63a4a76fadfa) (`main` @ `b1d5f3a0`) · [Project-Shinkirou/ethornell-rs](https://github.com/Project-Shinkirou/ethornell-rs/tree/aeba34d9378644413c311a4f2a39786dd58b1d5a) (`shinki` @ `aeba34d9`, `release_sequence = 11`)；固定版本见 [`build/core-producers.toml`](../../../build/core-producers.toml) 与 [`build/cores.toml`](../../../build/cores.toml) |
| 许可证 | `MPL-2.0`（保留 `LICENSE-MPL-2.0`、`MODIFICATIONS.md`） |
| 桌面平台 | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` / `x86_64`（独立动态核心，`android_dynamic`: `minimum_release = 2`，`requires_context = true`） |
| iOS | 随 iOS Manager 打包为签名 Framework（不支持独立核心包） |
| OpenHarmony | 暂不支持（尚未实现原生 OpenHarmony 宿主与核心适配） |

## 格式

BGI 脚本按解码后的字节识别，不能只看扩展名。归档条目外层可能是 `DSC FORMAT 1.00`；BCS 以 `BurikoCompiledScriptVer1.00` 开头，BP 系统程序常用 `._bp`。无头剧情是另一种变体。BCS 的 body-relative 地址和 BP 的文件/代码偏移不能混用。

## 原生行为与限制

fork 拥有 VM dispatch、图形、文字、音频和存档状态，原生适配层发布最终 CPU 帧。system、graph、sound、user 分派组保留原生参数栈语义。CP932 与本地化编码需要按实际发行版配置，不能统一猜测转换。

识别归档/脚本头不代表每个 dispatch 或早期变体都已实现。错误报告只保留命令编号、位置和复现步骤，不转储商业字符串。分发保留 fork 中的 MPL-2.0 全文和修改归属。

构建与发布状态见[核心目录](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/)，具体发行版实测结果见[兼容性报告](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。另见[核心 ABI](../core-abi.md)和[用户指南](../user-guide.md)。
