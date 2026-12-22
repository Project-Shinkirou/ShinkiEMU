---
title: RFVP
description: RFVP（FVP 引擎）核心的格式、平台支持、原生行为与存档路径。
---

# RFVP

`plugin_id: rfvp` · 引擎家族：FVP（`fvp`）

## 信息总览

| 项目 | 说明 |
| --- | --- |
| 核心标识 | `plugin_id: rfvp` · 显示名称 `RFVP` · 引擎家族 `fvp` |
| 源码与版本 | 上游 [xmoezzz/rfvp](https://github.com/xmoezzz/rfvp/tree/1f0c2795f26e3a7d705980f7de2a8891a513281c) (`main` @ `1f0c2795`) · [Project-Shinkirou/rfvp](https://github.com/Project-Shinkirou/rfvp/tree/9c4bfc773009fbfb97942030dac1d9bbbfb182e5) (`shinki` @ `9c4bfc77`, `release_sequence = 7`)；固定版本见 [`build/core-producers.toml`](../../../build/core-producers.toml) 与 [`build/cores.toml`](../../../build/cores.toml) |
| 许可证 | `MPL-2.0`（保留 `LICENSE`、`crates/shinki-emu-rfvp/THIRD_PARTY_NOTICES.md`、`crates/shinki-emu-rfvp/MODIFICATIONS.md`） |
| 桌面平台 | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` / `x86_64`（独立动态核心，`android_dynamic`: `minimum_release = 4`，`requires_context = true`） |
| iOS | 随 iOS Manager 打包为签名 Framework（不支持独立核心包） |
| OpenHarmony | 暂不支持（RFVP 的 kira 音频经 cpal 在 `aarch64-unknown-linux-ohos` 上选择 ALSA 且无 OHAudio 后端，MP4 影片路径经 `video-sys` 在 `target_os = "linux"` 上依赖 GStreamer） |

## 格式

FVP 使用 HCB 字节码。文件首个 little-endian u32 是系统描述区偏移，代码从第 4 字节开始，不靠 magic 字符串识别。描述区包含入口、全局变量和 syscall 表。带长度的 C 字符串把末尾 NUL 计入长度；编码由核心配置明确选择。

## 原生行为与限制

fork 保留原 App、VM、GPU renderer、设备音频和存档。适配层用不可变 CPU 租约交付最终场景，Manager 不重写 syscall，也不通过宿主 tick 推进。译文直接写入 HCB，由普通脚本 reader 按明确编码读取；外挂翻译表及运行时替换已移除。`font_path` 为姓名、正文、注音和原生 UI 统一选择首选字体。movie/BGM ASS 映射保留明确字体和原媒体时钟。

原生转换 profile 顶层声明 `required_capabilities:192`，要求真实核心具备 `CAP_NATIVE_SCRIPT_IDENTITY`（64）和 `CAP_CONFIGURED_FONT_PRIORITY`（128）。Manager 接受、启动此 profile 前核对实际加载核心的 descriptor；能力缺失时拒绝并要求更新核心，不以字体文件存在或配置键名猜测支持。未声明需求的旧配方保持原行为。

在 Android 端，RFVP 以独立动态核心包分发并在运行时加载（`android_dynamic` 要求发布序号 ≥ 4 且通过 `shinki.emu.android_context` 绑定应用上下文），不再静态链接进 Manager APK。原生 WMV 解码使用 Rust API，不启用可选的 `c-abi` 导出。

WMV/ASF/WMA 走 fork 原生影片及 decoder 路径。原生请求的字体和游戏资源仍是实际输入；识别出 HCB 不代表 syscall 已全部实现或所有发行版可用。

## 存档路径与格式

原 RFVP 引擎的编号存档使用 `<game>/save/sNNN.bin`，全局 HCB 数据使用 `<game>/save/save.bin`（`crates/rfvp/src/script/global.rs:134-136` 及 `setsumei/` 反向记录）。fork 的 `SaveItem` 在原始头部后追加自有运行时状态块，全局文件使用 `RFVG` 封装的 `GlobalSaveDataV1`，因此两者都不是原格式的字节级实现。fork 继续使用自己的文件名 `<game>/save/rfvp_sNNN.bin` 和 `<game>/save/rfvp_global.bin`，并保留读取旧版 `<game>/save/sNNN.bin` 的兼容路径；这些文件属于 fork 的游戏目录存档，不迁移到 `.shinki`。

樱花萌放配方 2 输出原生 GBK 字面量，覆盖姓名、注音和长行，首选用户本地提供的 HanaMinA。变长字面量使用标准 `Jmp`/`PushString` 代码岛，原指令、调用和线程入口 PC 不变；新字面量地址形成新的既读身份。输出的 `shinki-native-script.json` 只有 `version=1` 和完整 HCB SHA256，不含译文或 PC 映射。核心核对实际加载的 HCB 后，将该转换产物的存档和既读隔离到 `<game>/.shinki/rfvp/<hash>/save`；标记不匹配明确拒绝启动。无标记游戏保持上述路径。旧日文版或外挂表版本的存档、既读不能沿用。请转换到独立输出目录并保留原数据；字体、字幕仍为用户本地私有输入，版权和许可不变。

同一 GBK 配置也用于 BIN 资源名称。配方将标准包名称表从 CP932 转为 GBK，要求每项编码长度不变、原生查找名称唯一、entry 和 payload 边界有效；数据偏移、大小和 payload 字节不变。无法表示、长度变化或名称碰撞均拒绝转换。所选 HanaMinA 与[公开花园字体](https://github.com/googlefonts/chinese/tree/gh-pages/fonts/HanaMin)的字节完全一致，采用 [Hanazono Font License / SIL OFL 双许可](https://github.com/googlefonts/chinese/blob/gh-pages/fonts/HanaMin/LICENSE.txt)；其他私有补丁字体沿用各自许可，不随源码分发。

构建与发布状态见[核心目录](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/)，具体发行版实测结果见[兼容性报告](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。另见[核心 ABI](../core-abi.md)和[用户指南](../user-guide.md)。
