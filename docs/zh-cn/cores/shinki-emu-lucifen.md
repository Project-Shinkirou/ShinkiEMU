---
title: Shinki Lucifen
description: ShinkiEMU 自研 Lucifen 核心的格式识别、平台支持与原生运行行为。
---

# Shinki Lucifen

`plugin_id: shinki.emu.lucifen` · 引擎家族：Lucifen（`lucifen`）

这是 ShinkiEMU 团队在独立仓库维护的自研核心，源码见 [Project-Shinkirou/shinki-emu-lucifen](https://github.com/Project-Shinkirou/shinki-emu-lucifen)。

## 信息总览

| 项目 | 说明 |
| --- | --- |
| 核心标识 | `plugin_id: shinki.emu.lucifen` · 显示名称 `Shinki Lucifen` · 引擎家族 `lucifen` |
| 源码与清单 | 独立自研仓库 [Project-Shinkirou/shinki-emu-lucifen](https://github.com/Project-Shinkirou/shinki-emu-lucifen)；构建与打包声明见 [`build/cores.toml`](../../../build/cores.toml) |
| 许可证 | `GPL-3.0-only`（MPL-2.0 Rust 依赖源码见 [`docs/licenses/shinki-emu-lucifen/SOURCE.md`](../../licenses/shinki-emu-lucifen/SOURCE.md)；LPK/ELG/SOB 参考声明见 [`THIRD_PARTY_NOTICES.md`](../../../THIRD_PARTY_NOTICES.md)） |
| 桌面平台 | Windows x64、Linux x64、macOS（Apple Silicon / Intel） |
| Android | `aarch64` / `x86_64`（独立动态核心，`android_dynamic`: `minimum_release = "0.1.0"`，`requires_context = true`） |
| iOS | 暂不支持（无签名 iOS Framework） |
| OpenHarmony | 随 OpenHarmony Manager 打包为签名 HAP 库 `libshinki_emu_core_lucifen.so`（`arm64-v8a`），不支持独立核心包安装 |

## 格式与识别

Manager 扫描游戏目录时，检查根目录直属的 `SCRIPT.LPK`（文件名不区分大小写），验证其 `LPK1` 文件头、标准 `SCRIPT` 掩码标志位与索引长度边界（识别格式标识为 `lucifen.lpk1-sob`）。

加密索引的完整解密、`gameinit.sob` 入口脚本以及其余启动资源的完整性，均由选定的核心在启动阶段进一步校验。目录识别命中仅代表存在符合结构的 LPK 归档，不保证具体作品的全部剧情分支、菜单或加密变体均已兼容。商业游戏文件与翻译资源须由用户自行提供，不随核心或补丁配方分发。

## 原生行为与无窗口运行

核心通过 C ABI 运行并输出画面：原生渲染绘制到可变 CPU 画布，再通过 `shinki_emu_sdk::native::lease_cpu` 发布不可变帧快照交给宿主呈现，不向宿主提交 GPU 场景命令（不使用宿主 GPU 场景服务）。

在 Windows 上使用 `shinki-emu-headless` 进行离线测试或出帧验收时，核心支持通过 `--audio-device nullaudiodevice` 切换至 SDK 时钟驱动的空音频输出，无需物理音频设备即可稳定推进会话。

## 许可与声明

核心以 `GPL-3.0-only` 发布，打包产物同时附带许可证全文、内置 Noto Sans JP / SC 字体许可（SIL OFL）以及 Rust 依赖许可清单 `licenses/rust-licenses.html`。其中使用的 MPL-2.0 Rust crate 原始归档链接记录于 [`docs/licenses/shinki-emu-lucifen/SOURCE.md`](../../licenses/shinki-emu-lucifen/SOURCE.md)，LPK/ELG/SOB 格式参考来源（GARbro 与 Lucifen-Tools 的 MIT 声明）记录于 [`THIRD_PARTY_NOTICES.md`](../../../THIRD_PARTY_NOTICES.md)。

构建与发布状态见[核心目录](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/)，具体发行版实测结果见[兼容性报告](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。另见[核心 ABI](../core-abi.md)和[用户指南](../user-guide.md)。
