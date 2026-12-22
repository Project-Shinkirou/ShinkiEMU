---
title: Sena
description: Sena（SoftPAL 引擎）核心的格式、平台支持、原生行为与存档路径。
---

# Sena

`plugin_id: sena-rs` · 引擎家族：SoftPAL（`softpal`）

## 信息总览

| 项目 | 说明 |
| --- | --- |
| 核心标识 | `plugin_id: sena-rs` · 显示名称 `Sena` · 引擎家族 `softpal` |
| 源码与版本 | 上游 [xmoezzz/sena-rs](https://github.com/xmoezzz/sena-rs/tree/5ea58b0a02bd591b0267c8b48b6969147c76ccd3) (`main` @ `5ea58b0a`) · [Project-Shinkirou/sena-rs](https://github.com/Project-Shinkirou/sena-rs/tree/97302d80689e60102f16628f3ef98a7f0b78fc97) (`shinki` @ `97302d80`, `release_sequence = 5`)；固定版本见 [`build/core-producers.toml`](../../../build/core-producers.toml) 与 [`build/cores.toml`](../../../build/cores.toml) |
| 许可证 | `MPL-2.0`（保留 `LICENSE-MPL-2.0` 与随附字体声明 [`MS-PGothic.txt`](../../licenses/sena-rs/MS-PGothic.txt)） |
| 桌面平台 | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | 暂不支持（`sena-rs` 适配器构建脚本尚未支持 Android 目标） |
| iOS | 随 iOS Manager 打包为签名 Framework（不支持独立核心包） |
| OpenHarmony | 暂不支持（尚未实现原生 OpenHarmony 宿主与核心适配） |

## 格式

SoftPAL 将 `SCRIPT.SRC` 字节码与 `POINT.DAT` 分支/调用目标、`FILE.DAT` 资源名、`TEXT.DAT` 文本及 `MEM.DAT` 初始数据一起解释。`Sv20` 头长 12 字节，包含明确入口 PC。指令与数据采用 little-endian word；extcall 按原生弹栈顺序取参，不能按文档展示顺序读取。

## 原生行为与限制

fork 拥有 SoftPAL VM、等待语义、原生渲染/音频和存档。原生读档成功后应继续允许保存。适配层提供 `text_language=jp/cn/tc`，多语言字段选择保留原日文单字段行为。字体来自原生游戏路径或显式原生配置，渲染尺寸通过 ABI v3 请求。

启动时，核心验证游戏是否含原生启动资源和有效的 `Sv20` 入口，不按作品名或 EXE 名判断。探测通过不代表所有 SoftPAL 作品均可运行；未知 extcall 和间接内存路径仍须在实际运行中核对。

## 存档路径

编号原生存档仍为 `<game>/save/saveNNN.dat`。逆向记录确认，元数据里的 `SaveFolder` 就是 `VmTask_WriteSystemDat` 使用的目录；按发行版的目录结构，它写入 `<game>/save/system.dat`（`reverse/GAME_VM_RE.md:489-492`、`reverse/IDB_CHANGELOG.md:782-801`）。fork 自带的 `system.ini`、`system_mem.bin`、`read_lines.bin` 和 `history/` 不是原引擎写的文件，属于 fork 状态，所以仍放在 `<game>/save/sena_rs/`。

构建与发布状态见[核心目录](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/)，具体发行版实测结果见[兼容性报告](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。另见[核心 ABI](../core-abi.md)和[用户指南](../user-guide.md)。
