---
title: Ren’Py
description: Ren’Py 核心的格式、平台支持、存储规则、原生行为与限制。
---

# Ren’Py

`plugin_id: renpy` · 引擎家族：Ren’Py（`renpy`）

## 信息总览

| 项目 | 说明 |
| --- | --- |
| 核心标识 | `plugin_id: renpy` · 显示名称 `Ren’Py` · 引擎家族 `renpy` |
| 源码与版本 | 上游 [renpy/renpy](https://github.com/renpy/renpy/tree/39895c1e017f0b36ffea2447d97eccd69d76ee1c) (`8.5.3.26051504` @ `39895c1e`) · [Project-Shinkirou/renpy](https://github.com/Project-Shinkirou/renpy/tree/a4129b244ee4f189df2d8330d102c4b0289c6ade) (`shinki` @ `a4129b24`, `release_sequence = 10`)；固定版本见 [`build/core-producers.toml`](../../../build/core-producers.toml) 与 [`build/cores.toml`](../../../build/cores.toml) |
| 许可证 | `MIT AND LGPL-2.1-or-later`（详见 [`docs/licenses/renpy/README.md`](../../licenses/renpy/README.md) 及核心包随附的 `shinki/LICENSE` 与源码清单） |
| 桌面平台 | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` / `x86_64`（独立动态核心，`android_dynamic`: `minimum_release = 3`，`requires_context = false`） |
| iOS | 暂不支持（AppleNative iOS 静态 Ren’Py 运行时构建尚未运行） |
| OpenHarmony | 暂不支持（尚未构建 OpenHarmony Ren’Py 运行时） |

## 格式与执行

该核心嵌入官方 Ren’Py 运行时，不把脚本转成新的 VM。脚本执行、Screen Language、ATL、GL2 合成、媒体和存档沿用官方行为。接入固定官方 SDK、CPython 3.12.7、Cython 3.2.4 和 SDL 2.0.20，DLL 校验和及来源记录在 `shinki/sdk.json`。

### Android 独立核心

Android 为 `arm64-v8a` 与 `x86_64` 构建独立动态核心。固定的官方配方从源码构建 CPython 3.12.8、Ren’Py、SDL2 与编解码库，不使用桌面 SDK 二进制或 RAPT 共享库。`shinki/android_runtime.py` 需要 Ubuntu 24.04，以及 `shinki/sdk.json` 指定的 NDK r29 Linux 压缩包和 Cubism 4-r.6.2 头文件 SDK。Cubism Core 由游戏提供，不随核心分发。

核心从动态库所在目录读取 `Resources/`。display 模块仍为内建模块，通过私有 SDL2 EGL pbuffer 与 GLES 绘制，由 Manager 负责显示。Python 资源使用清单里的纯 Python 包，不复制构建机的原生 wheel。用非 Linux 主机构建时，将 `RENPY_STATIC_ROOT` 指向 Linux 生成的对应 ABI 的完整运行库目录。见 [Android 构建依赖](../build-and-release.md#android)。

## 存储

适配层保留 Ren’Py 8.5.3 的存档路径行为。设置 `config.save_directory` 时，运行时会同步游戏目录中的 `<game>/game/saves` 与 `%APPDATA%/RenPy/<config.save_directory>`；未设置时使用 `<game>/game/saves`。存档令牌和备份也沿用上游解析规则，不需要 Shinki 专用数据目录。

Beta.3 会在加载令牌和 persistent 前，一次性导入旧默认目录 `%LOCALAPPDATA%/ShinkiEMU/renpy/<game-hash>/saves`，逐字节复制缺失文件；任一原生存档目录已有同名文件时保留原文件。令牌和备份使用上游路径。旧文件保留，完成标记防止重新导入已删除的存档。失败时记录警告，不写完成标记，也不更换原生存储位置。

若 beta.1/beta.2 手动设置过 `data_directory`，请关闭游戏，将 `<旧目录>/<game-hash>/saves` 中缺失的文件复制到 `<game>/game/saves`；其中的 `tokens`、`backups` 子目录分别复制到上游对应目录，不要覆盖已有文件。已有安全密钥保留，Ren’Py 可能询问是否信任使用旧密钥签名的存档。Manager 会显示一次退役路径，便于查找。日志和生成缓存使用上游位置，Python 解释器仍禁写字节码。

存储改动对比基线为上游 `39895c1e017f0b36ffea2447d97eccd69d76ee1c`（适配 fork 的合并基线）。`renpy.py`、`savelocation.py`、`loader.py`、`script.py` 与翻译输出路径均未改动；`main.py` 中新增的五行代码仅用于在原生令牌与持久化加载器运行前触发一次性旧档导入。

## 原生行为与限制

目录探测使用原生 C++ 校验 UTF-8，再检查 `.rpy`、`.rpyc` 和 `.rpa` 路径。探测不会调用 Python 或启动 CPython；解释器仍在模块 owner 的生命周期中创建。无效 UTF-8、嵌入 NUL 和无效目录路径仍返回 `INVALID_ARGUMENT`。

Windows 构建由 Rust 构建辅助脚本从官方 SDK DLL 生成 MSVC 导入库，再将这些 SDK 库链接至 display 扩展与核心；打包产物同时包含 SDK 生成的 `renpy/vc_version.py`。

Linux 构建使用官方 SDK 合并后的 `librenpython.so` 与原生 `display.so` 扩展，两者均相对于已安装的核心路径解析运行时。在 [Project-Shinkirou/renpy](https://github.com/Project-Shinkirou/renpy) 核心仓库（而非 Manager 工作区）中运行 `cargo build --locked --release --target x86_64-unknown-linux-gnu -p shinki-emu-core-renpy`，即可构建核心并准备固定版本的宿主 CPython/Cython 解释器，不使用 Windows DLL 或开发者系统环境中的 Python。

运行时桥保留在驻留解释器中。原生构建产出 display 扩展和真实共享核心，包内还需匹配的 SDK DLL 与 `Resources/`。关闭和跨游戏重开继续清理解释器/原生状态，不能只复制核心 DLL。

独立核心可为 Windows x64/MSVC、Linux x64/GNU、两种 macOS 架构和两种 Android ABI 构建。公开分发前仍须验证源码与重链接材料；iOS 和 OpenHarmony 的构建限制见 [`build/cores.toml`](../../../build/cores.toml)。官方标准归档读取器保持不变，发行版专用离线转换由已审查的配方处理。不打包 Steam、Cubism、Bink、nvdrs 或可再分发 D3DCompiler DLL。

运行时包含多种许可，其中 LGPL 依赖保留对应源码和重链接义务。完整保留官方声明，不能把整个运行时标成 MIT。

构建与发布状态见[核心目录](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/)，具体发行版实测结果见[兼容性报告](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。另见[核心 ABI](../core-abi.md)和[用户指南](../user-guide.md)。
