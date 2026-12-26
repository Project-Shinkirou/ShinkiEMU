---
title: ShinkiEMU 文档
description: 面向视觉小说玩家、社区贡献者、补丁作者与开发者的 ShinkiEMU 完整文档中心。
---

# ShinkiEMU 文档

ShinkiEMU 由跨平台游戏库管理器 **Manager** 与模块化**原生引擎核心**组成，用于让视觉小说（Visual Novel / Galgame）在现代电脑与手机上原生运行。Manager 负责游戏库管理、100 个引擎家族自动识别、核心安装、元数据同步、正版商店下载、AI 实时翻译、纯 WGSL 画质超分与沙箱 Luau 补丁；每个核心独立保留原引擎的虚拟机、渲染、音频、游戏菜单与存档行为。底层共享库来自姊妹项目 [RoukakuEngine](https://github.com/Project-Shinkirou/RoukakuEngine)。

在桌面版 Chrome 或 Edge 打开 [Web Manager](https://project-shinkirou.github.io/shinkiemu/manager/stable/)，进入「核心」安装匹配的 Web 核心，再到「游戏库」选择游戏文件夹。网页版不预装核心，不能直接加载桌面版动态库。

## 新玩家从这里开始

- [快速上手](quick-start.md)：3 分钟了解安装、跳过转区、导入游戏、安装核心并启动第一部作品。
- [完整用户指南](user-guide.md)：游戏库筛选、核心管理、游戏内菜单与手柄映射、Steam/DLsite 下载、AI 实时翻译、Anime4K/Real-ESRGAN/FSR 滤镜、Luau 补丁与存档互通。
- [移动端游玩与装配指南](mobile-guide.md)：在 Android、iOS 与 OpenHarmony 上准备 PC 游戏、处理压缩包日文编码、配置存储权限与用 `shinki-pack` / 云端工作流装配核心。
- [故障排查与常见问题](troubleshooting.md)：游戏扫不出、缺字乱码、操控与黑屏、实时翻译、Linux AppImage 运行库、Android 权限、DLsite 诊断与安全导出日志。

## 参与社区与贡献

- [玩家社区参与指南](community-guide.md)：**零代码、零 Git 门槛！** 1 分钟许愿游戏、通过 Manager 一键提交兼容性报告、准确评级、反馈 Bug 与网页协作翻译。
- [贡献指南](contributing.md)：AI 辅助参与、四级贡献阶梯、界面翻译（`.po`）、跨仓库 PR 路由、署名规则与许可合规红线。
- [元数据与补丁贡献](metadata.md)：兼容性报告规范、Luau 补丁投稿流程、维护者 Intake 审查与 `v1`/`v2`/`v3` 快照架构。
- [社区讨论（GitHub Discussions）](https://github.com/Project-Shinkirou/ShinkiEMU/discussions)：提问求助、分享滤镜与翻译配置、交流游玩体验。

## 补丁作者与开发者

- [系统架构与源码导览](architecture.md)：跨仓库生态、全部 21 个 Cargo crate 分工，以及 Slint UI、引擎识别（`shinki-emu-probe`）、滤镜、翻译与商店 Provider 的开发入口。
- [从源码构建](build-and-release.md)：Cargo 本地构建、固定工具链、vcpkg/CoreKit 依赖与各平台（Windows / Linux / macOS / Android / iOS / OpenHarmony）前置条件。
- [核心开发与引擎移植指南](core-development.md)：使用 ShinkiEMU CoreKit 从零开发新核心（基于 `tilefix` 示例）或适配/移植现有开源引擎，以及官方验收清单。
- [共享运行时选型与接入](shared-runtime.md) 帮助新核心选择纹理、缓存、异步文本和命令循环接口。
- [核心 ABI 与 SDK](core-abi.md) · CoreKit ABI v4 · 能力协商、会话与核心包
- [Luau 补丁编写与沙箱 API 指南](patch-authoring.md)：面向汉化组与脚本作者的完整 `ctx.*` 沙箱 API 参考、能力校验、QLIE 示例剖析与本地测试流程。
- [无窗口运行与界面截图](headless.md)：`shinki-emu-headless` 出帧验收、输入回放、空音频、像素基线比对与 Manager 深浅主题三语界面截图。
- [命令行工具与环境变量参考](cli-reference.md)：`shinki-emu-manager`、`shinki-emu-headless`、`shinki-pack`、`cargo xtask` 全部子命令、环境变量与六平台数据目录速查。
- [发布与维护手册](release-runbook.md)：打包签名、0 核心移动基础包与两阶段发布、外部核心版本规则及历史交付记录。

## 引擎核心参考

在 ShinkiEMU 中，**引擎家族（family）**代表原引擎或格式体系，**核心（core）**是该引擎的一种具体实现，**`plugin_id`** 是安装、核心目录与兼容性报告使用的区分大小写精确标识（例如 `shinki.emu.musica` 与 `ReMinori` 同属 Musica 家族，但执行器、配置与存档相互独立）。

### 自研核心（First-Party）

- [Shinki Musica](cores/shinki-emu-musica.md)（`shinki.emu.musica` · Musica）
- [Shinki CMVS](cores/shinki-emu-cmvs.md)（`shinki.emu.cmvs` · CMVS）
- [Shinki ADV32](cores/shinki-emu-adv32.md)（`shinki.emu.adv32` · CIRCUS ADV32）
- [Shinki Lucifen](cores/shinki-emu-lucifen.md)（`shinki.emu.lucifen` · Lucifen）
- [FlyingShine DSF](cores/flyingshine-dsf.md)（`shinki.emu.flyingshine-dsf` · FlyingShine DSF）

### 外部适配核心（Third-Party Adapters）

- [RFVP](cores/rfvp.md)（`rfvp` · FVP） · [Siglus](cores/siglus-rs.md)（`siglus_rs` · SiglusEngine） · [Art3m1s](cores/art3m1s-core.md)（`art3m1s-core` · Artemis） · [Sena](cores/sena-rs.md)（`sena-rs` · SoftPAL） · [ethornell-rs](cores/ethornell-rs.md)（`ethornell-rs` · BGI / Ethornell）
- [KiriKiri2](cores/kirikiroid2-web.md)（`kirikiroid2-web` · KiriKiri） · [KrKr2](cores/krkr2.md)（`krkr2` · KiriKiri 移动端） · [ReMinori](cores/reminori.md)（`ReMinori` · Musica） · [cmvs-rs](cores/cmvs-rs.md)（`cmvs-rs` · CMVS / CVNS）
- [impacto](cores/impacto.md)（`impacto` · MAGES.） · [Ren’Py](cores/renpy.md)（`renpy` · Ren’Py） · [whitealbum2-Android](cores/whitealbum2-android.md)（`whitealbum2-Android` · Leaf）
- [CrySirror](cores/crysirror.md)（`CrySirror` · 单库多引擎核心，涵盖 QLIE、AVG32、RealLive、CatSystem2、NScripter 等 33 个逻辑子核心）

实时发布版本见[核心目录](https://project-shinkirou.github.io/zh-cn/shinkiemu/cores/)，各作品实测状态见[兼容性列表](https://project-shinkirou.github.io/zh-cn/shinkiemu/compatibility/)。
