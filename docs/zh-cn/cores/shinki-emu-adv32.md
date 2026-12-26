---
title: Shinki ADV32
description: CIRCUS ADV32 自研核心的平台支持、格式行为、存档布局与本地无窗口运行方式。
---

# Shinki ADV32

`plugin_id: shinki.emu.adv32` · 引擎家族：ADV32（`adv32`）

这是 ShinkiEMU 团队在独立仓库维护的自研核心，源码见 [Project-Shinkirou/shinki-emu-adv32](https://github.com/Project-Shinkirou/shinki-emu-adv32)。它从游戏目录的 `AdvData` 读取 MES 指令、CRX 图像、CRM/PCK 资源包和原生音频，通过 C ABI 输出画面。

## 信息总览

| 项目 | 说明 |
| --- | --- |
| 核心标识 | `plugin_id: shinki.emu.adv32` · 显示名称 `Shinki ADV32` · 引擎家族 `adv32` |
| 源码与清单 | 独立自研仓库 [Project-Shinkirou/shinki-emu-adv32](https://github.com/Project-Shinkirou/shinki-emu-adv32)；构建与打包声明见 [`build/cores.toml`](../../../build/cores.toml) |
| 许可证 | `GPL-3.0-only`（附带 [`GARbro.txt`](../../licenses/shinki-emu-adv32/GARbro.txt)、[`WINDOWS-FFMPEG.md`](../../licenses/shinki-emu-adv32/WINDOWS-FFMPEG.md) 与内置 Noto Sans JP / SC 的 SIL OFL 许可） |
| 桌面平台 | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | 仅支持 `aarch64`（独立动态核心，`android_dynamic`: `minimum_release = "0.1.0"`，`requires_context = true`）；`x86_64` 暂不支持（无独立 Android 包） |
| iOS | 暂不支持（无签名 iOS Framework） |
| OpenHarmony | 随 OpenHarmony Manager 打包为签名 HAP 库 `libshinki_emu_core_adv32.so`（`arm64-v8a`），不支持独立核心包安装 |

## 格式与行为

核心通过 `AdvData/MES/start.mes` 识别并解析 MES 方言，接受 `0x9e97`、`0x9f9a`、`0xa6b9`、`0xaab6` 和 `0xabb6`；其余脚本必须与引导脚本的方言一致。能识别目录不代表该作品的剧情路线、菜单、影片或启动授权路径已全部覆盖；遇到未支持的指令时，核心会报告脚本名和字节偏移。请自行提供正版游戏文件并保留原版可执行文件，核心会从中读取存档默认设置、槽位文件名前缀、音乐列表和已支持的鉴赏数据。

默认使用 CPU 合成。在 Windows、Linux、macOS 和 Android 上，开启 `hardware_compositing` 后可由 GPU 合成图层和文字，持续动画期间最多有一帧正在合成（在支持宿主 GPU 场景服务 v2 的宿主上保留原生光栅回退，C ABI 离屏路径仍需回读 CPU 内存）。影片解码和逐像素遮罩均在 CPU 上执行。OpenHarmony 使用 CPU 合成与 OHAudio。

如果系统已安装原版可执行文件指定的字体，核心会优先使用该字体；也可通过 `font_file` 指定游戏目录内的字体文件（例如翻译补丁附带的字体）。

当脚本请求启动授权时，Windows 核心会按照原版可执行文件中的卷标检查已挂载的光盘；不支持基于注册表的免盘授权。若要直接从本地已安装的文件启动并跳过光盘检查，请显式开启 `skip_disc_check`（默认关闭）。在无窗口测试中，可将 `[{"id":"skip_disc_check","value":{"Bool":true}}]` 写入 `--configuration` 指定的文件。

ADV32 以独立动态核心安装与测试。发版前须按所选游戏发行版验证 VM 覆盖、原版存档互通，并核对[对应源码、许可证和 DLL 替换步骤](../../licenses/shinki-emu-adv32/WINDOWS-FFMPEG.md)。

## 存档格式

核心使用游戏目录的 `AdvData/SAVEDATA`，读写 `system.dat` 和原生 `<前缀><槽位>.dat` 检查点文件；较新方言格式同时写出 RGB PNG 缩略图。存档布局由引导脚本的 MES 方言决定，而非游戏目录名：

| MES 方言 | `system.dat` 字节数 | 槽位文件字节数 | 写出缩略图 |
| --- | ---: | ---: | --- |
| `0x9e97` | 17,692 | 55,296 | 无 |
| `0x9f9a` | 19,736 | 72,440 | 无 |
| `0xa6b9`、`0xaab6`、`0xabb6` | 21,368 | 356,324 | 128 × 72 RGB PNG |

写回 `system.dat` 时会保留既有文件中尚未建模的字节；写回槽位文件时则根据 VM 状态重建检查点，不会保留全部原始字段。新建槽位不会覆盖对应原生文件名下无法识别的既有文件。移动或交换存档前请先做好备份。仅通过 Shinki 自身重新载入只能验证核心的恢复路径；真正的原生存档互通须在同一发行版上分别验证“Shinki 载入原版存档”与“原版可执行文件载入 Shinki 存档”。

Dal Segno（MES `0x9f9a`，存档前缀 `DS`）是当前的 Windows 验收候选。目前尚无发行版通过独立核心产品验收门禁；方言或存档字节数相同不代表同一结果自动适用于其他 Dal Segno 版本、补丁或其他作品。

## 本地无窗口运行

可使用独立无窗口程序加载桌面动态库进行测试。其中核心动态库在 [Project-Shinkirou/shinki-emu-adv32](https://github.com/Project-Shinkirou/shinki-emu-adv32) 核心仓库中构建，无窗口宿主在 `ShinkiEMU` Manager 仓库中构建：

```sh
# 在 shinki-emu-adv32 核心仓库中构建核心动态库
cargo build --locked -p shinki-emu-core-shinki-emu-adv32

# 在 ShinkiEMU 仓库中构建无窗口宿主并运行
cargo build --locked -p shinki-emu-headless --no-default-features
./target/debug/shinki-emu-headless run --audio-device nullaudiodevice --core "$core_library" --game-dir "$game_directory" --output "$temporary_output"
```

进行原生存档测试时，可附加 `--copy-out AdvData/SAVEDATA`，在会话成功关闭后将运行副本中的存档目录导出到输出目录下的 `game-copy-out`。

构建与发布状态见[核心目录](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/)，具体发行版实测结果见[兼容性报告](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。另见[核心 ABI](../core-abi.md)和[用户指南](../user-guide.md)。
