---
title: KrKr2
description: 面向移动端 Manager 的独立原生 KrKr2 核心，含平台支持、格式探测与构建要求。
---

# KrKr2

`plugin_id: krkr2` · 引擎家族：KiriKiri（`krkr`）

## 信息总览

| 项目 | 说明 |
| --- | --- |
| 核心标识 | `plugin_id: krkr2` · 显示名称 `KrKr2` · 引擎家族 `krkr` |
| 源码与版本 | 上游 [2468785842/krkr2](https://github.com/2468785842/krkr2/tree/55cd95ed552b53fe9e6748fbe1f32478c3770d76) (`main` @ `55cd95ed`) · [Project-Shinkirou/krkr2](https://github.com/Project-Shinkirou/krkr2/tree/708768390f4505740bc876679869fb84b8b5490f) (`shinki` @ `70876839`, `release_sequence = 6`)；固定版本见 [`build/core-producers.toml`](../../../build/core-producers.toml) 与 [`build/cores.toml`](../../../build/cores.toml) |
| 许可证 | `LicenseRef-KiriKiri2`（原许可与修改范围见适配仓库的 `LICENSE`、`MODIFICATIONS.md`） |
| 桌面平台 | 暂不支持（仅面向移动端构建；桌面端 KiriKiri 请使用 [`kirikiroid2-web`](kirikiroid2-web.md)） |
| Android | `aarch64` / `x86_64`（独立动态核心 ZIP，`android_dynamic`: `minimum_release = 2`，`requires_context = true`；配套 Java/JNI 宿主随 Manager APK 打包并由 `host_commit` 校验） |
| iOS | 随 iOS Manager 打包为签名 Framework（`ios_resource_subdir = "cores/krkr2"`，不支持独立核心包） |
| OpenHarmony | 暂不支持（仅作为 Android 独立核心 ZIP 或 iOS 签名 Framework 构建） |

## 格式与选择

探测独立 `startup.tjs` 时置信度为 9400，`data.xp3` 为 9300。现有 [`kirikiroid2-web`](kirikiroid2-web.md) 使用独立 ID，匹配时仍以 9500 优先选中。在同时安装两套核心的 Android 设备上，若需使用此实现，请在游戏设置中手动选择 `krkr2`。探测结果不代表具体游戏兼容性。

## 原生行为与打包方式

适配器运行此上游自己的模块化 C++ TJS VM、KAG、渲染、插件、字体和存档/偏好设置路径，不转发给 `kirikiroid2-web`。原始游戏纹理通过不可变 CPU 帧租约输出；暂停、恢复和输入交给原生 owner 线程，取消和关闭会等待其工作线程退出。

在打包交付上，KrKr2 在 Android 端以独立动态核心 ZIP（`arm64-v8a` / `x86_64`）分发，配套的独立命名 Java/JNI 宿主随 Manager APK 集成；在 iOS 端则静态链接独立原生符号闭包，作为签名 Framework 随 iOS Manager 打包，并使用独立资源子目录 `cores/krkr2`。本核心不提供桌面端或 OpenHarmony 核心包。发布验收和真实游戏兼容性另行记录。

## 构建前置要求

构建需要目标 SDK、GNU Bison 和本核心的 vcpkg 依赖闭包：

- **Linux 主机**：需安装 Yasm（Ubuntu 使用 `apt-get install yasm`）；固定版本的 FFmpeg x86/x64 配方会在依赖准备阶段检查该工具。
- **macOS 主机**：构建 x86/x64 输入时同样需要 Yasm，使用 `brew install yasm` 安装。
- **GNU Bison**：语法文件要求 GNU Bison 至少为 3.8.2。macOS 使用 `brew install bison`；适配器会检查 `BISON_EXECUTABLE` 的实际版本，也能直接选用 Homebrew 的 keg-only Bison。
- **Apple 静态构建**：需执行 `rustup component add llvm-tools-preview`。适配器优先检查当前 Rust sysroot，再查找 `PATH` 上同名的 LLVM 工具；缺少工具时会在 C++ 编译前报告具体路径。

构建与发布状态见[核心目录](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/)，具体发行版实测结果见[兼容性报告](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。另见[核心 ABI](../core-abi.md)和[用户指南](../user-guide.md)。
