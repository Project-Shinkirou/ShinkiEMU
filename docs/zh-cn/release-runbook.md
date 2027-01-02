---
title: 发布与维护手册
description: Cargo 打包、签名、两阶段移动端发布流程、发布条件和历史交付记录。
---

# 发布与维护手册

本地构建和测试见[从源码构建](build-and-release.md)。本手册记录 Cargo 打包流程、签名、两阶段移动端装配、发布条件和历史交付。

[游戏目录中的磁盘布局](build-and-release.md#游戏目录中的磁盘布局)同时适用于本地构建和发行包。

## 打包与发布

Manager 的 `package` 构建并打包宿主，不构建核心。各核心由所属仓库的 CI 构建，按目标生成独立的 v2 核心包（含 `core.json`、ABI v4 原生库与逐文件 SHA-256）。许可、对应源码和重链接要求仍适用于实际交付的二进制文件。打包前先安装 `cargo-about`。

```sh
cargo xtask package --target x86_64-pc-windows-msvc --manager --version 0.1.0-qa.1 --out .work/manager-package
cargo xtask package --target aarch64-linux-android --manager --version 0.1.0-qa.1 --out .work/android-test
cargo xtask package --target x86_64-unknown-linux-gnu --manager --version 0.1.0-qa.1 --out .work/linux-manager
```

测试构建使用不同的 SemVer，例如 `0.1.0-qa.1`。Gradle 首次同步成功后，可设置 `SHINKI_EMU_GRADLE_OFFLINE=1` 离线打包。

### 桌面端与 Android

Android Manager 通用 APK 包含 `arm64-v8a` 与 `x86_64` 两个 ABI。测试包与发行包均使用生产证书签名；缺少签名材料时，可用 cargo-ndk 编译 Manager 原生库。APK 随附 KiriKiri 的 Java 宿主，动态核心作为各架构独立 ZIP 交付。

两个 KiriKiri fork 分别生成 Java、AIDL、JAR 和许可文件。Manager 打包前从 `SHINKI_EMU_CORE_INPUTS` 读取输入，用 `SHINKI_EMU_CORE_INPUT_LOCK` 核对回执和文件哈希，再核对 [`build/core-producers.toml`](../../build/core-producers.toml) 中各自的 `host_commit`。APK 通过随包适配器转发生命周期事件；核心专用 JNI 留在适配器内，原生核心在启用时仍通过 `AndroidContextV1` 获取进程级上下文。

打包 APK 时，`cargo xtask package` 核对[生产证书](../../Platforms/Android/production-certificate.sha256)、包名 `org.shinkirou.shinkiemu`、指定的 `versionName` 和 `versionCode`，以及 `minSdk` 28。用 `SHINKI_EMU_ANDROID_VERSION_CODE` 指定严格高于上一公开 APK 的值。密钥库和密码通过[签名环境变量](../../xtask/README.md#android-signing)提供。

桌面端和 Android 用户可从官方目录下载核心，或导入兼容的本地核心 ZIP，安装后重启 Manager 生效。

### 两阶段移动端发布（iOS 与 OpenHarmony）

自 Manager `0.4.0` 起，iOS 与 OpenHarmony 改为**两阶段发布与装配流程**：

1. **Manager 发布 0 核心基础包**：`cargo xtask package`、`cargo xtask release` 与发布工作流在 iOS/OHOS 上统一使用 `--bundled-cores none`，直接交付不含原生核心的基础 `.ipa` 与 `.hap`。macOS 产出 `.app`（发行时合成为 Universal DMG），iOS 模拟器产出 ad hoc 签名 `.app`，iOS 真机产出不含描述文件的 ad hoc 签名 `*-device-sideload.ipa`；OHOS ARM64 产出使用 OpenHarmony SDK 测试 PKI 签名的 0 核心基础 HAP（x86_64 HAP 仍仅用于本地 QA）。
2. **按需装配原生核心**：使用本机工具 `shinki-pack`（`cargo build --locked --release -p shinki-emu-pack`）或手动工作流 [`.github/workflows/assemble-mobile.yml`](../../.github/workflows/assemble-mobile.yml)（`Assemble mobile bundle`），将各核心仓库独立发布的同目标 v2 核心 ZIP 装配进基础 `.ipa` / `.hap` 并执行签名与 `shinki-pack verify` 完整性校验。iOS 真机侧载前，接收方仍须用自己的签名身份和描述文件重签应用及全部内置 Framework。详细步骤见[移动端游玩与装配指南](mobile-guide.md)。

[`build/cores.toml`](../../build/cores.toml) 中当前声明的 `ohos_hap` 核心共有 4 个：`shinki.emu.musica`、`shinki.emu.cmvs`、`shinki.emu.adv32` 与 `shinki.emu.lucifen`（后三项限定 `arm64-v8a`），均可通过 `shinki-pack` 或 `assemble-mobile.yml` 装配进基础 HAP。

分仓切换与日常迭代先发布 Manager；确认 Manager 发布可访问，再由各核心仓库发布已验收的目标包，并在目录中新增对应组织仓库的公开 URL、大小和 SHA-256。不要覆盖旧标签、资产或已有序号。

打包时用 `SHINKI_EMU_MANAGER_FEATURES` 追加 Cargo feature，以逗号分隔。

按[组织的发行标签规则](https://github.com/Project-Shinkirou/.github/blob/main/CHARTER.md#release-tags)命名：Manager 和自研核心直接用 SemVer，外部核心用 `<上游版本>-shinki-<维护序号>`。外部核心包和目录仍保留完整的来源、摘要与审查序号。

### 从 main 自动发布 Manager nightly

每次推送到 `main` 都会启动 `Manager nightly`。该流程按 `{version}-nightly.{提交的 UTC 时间}` 命名，必要时创建附注 tag，并在该 tag 上启动 `Manager release`。维护者不必再手动推送 nightly tag。公开的 GitHub Release 为 prerelease。Nightly 的 Android 构建复用最新已审核的私有输入 tag，并用提交时间生成更高的 `versionCode`。正式 Manager 发布仍使用明确的版本 tag 和同名私有输入 tag。

### 通过 tag 发布 Manager

在私有输入仓准备[同名 tag 与锁定输入](../../xtask/README.md#private-mobile-build-inputs)（当前 0 核心 iOS/OHOS 发布仅需准备 Android KiriKiri 宿主输入 ZIP 与 `mobile-inputs.json`）。Android、iOS 真机和 OHOS 分别用 GitHub 托管 Linux、macOS 和 Windows 构建，不注册本地工作站。

`manager-mobile-release` 仅允许 tag。私有输入仓的只读部署密钥和 Android 生产签名存为环境 secret。OHOS 参照 [HarmonyOS CI 示例](https://github.com/harmonyos-dev/harmonyos-github-action-example)，在 GitHub 托管 Windows runner 上按固定哈希下载 HarmonyOS 命令行 SDK，并生成 SDK 测试签名；不依赖本地 DevEco Studio。

Release 只附二进制，保留包内许可证及 GitHub 自带的 tag 源码链接。SDK、游戏数据和签名材料不进入公开附件。

在已进入 `main` 的审核提交上执行：

```sh
cargo xtask release --component manager --version "$VERSION" --dry-run
git tag -a "$VERSION" -m "ShinkiEMU Manager $VERSION"
git push origin "refs/tags/$VERSION"
```

七个构建目标通过后，CI 自动公开六个 `ShinkiEMU-Manager-*` 文件：Windows ZIP、Linux x86_64 AppImage、macOS Universal DMG、Android 双 ABI 正式签名 APK、iOS 真机 0 核心基础 IPA 与 OHOS ARM64 0 核心基础测试签名 HAP。DMG 内含 ad hoc 签名应用与 Applications 快捷方式，不做 Apple 公证。iOS 模拟器可继续用 `cargo xtask package` 测试，不进入 Release。如需向该发行附加已装配核心的移动端包，可在对应核心包发布后手动运行 `assemble-mobile.yml`（按需勾选 `publish_to_release`）。任务失败应修正配置后重跑，不移动已公开 tag。

### 通过 tag 发布独立核心

先公开 Manager。按 [CoreKit 发布契约](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/tools/core-ci#publishing-an-independent-core)在所属核心仓库推送版本 tag。CI 核对 Manager 已公开且全部独立构建目标通过后，只上传二进制 ZIP。确认公开下载地址、大小及 SHA-256 后再更新核心目录。

快照和目录命令见[元数据](metadata.md)，原生包格式见[核心 ABI](core-abi.md)。

## 发布历史

全部发布说明：[0.4.3](releases/manager-0.4.3.md)、[0.4.1](releases/manager-0.4.1.md)、[0.4.0](releases/manager-0.4.0.md)、[0.3.0](releases/manager-0.3.0.md)、[0.1.2](releases/manager-0.1.2.md)、[0.1.0-beta.8](releases/manager-0.1.0-beta.8.md)、[0.1.0-beta.6](releases/manager-0.1.0-beta.6.md)、[0.1.0-beta.5](releases/manager-0.1.0-beta.5.md)、[0.1.0-beta.4](releases/manager-0.1.0-beta.4.md)。

### 近期正式发行摘要（0.1.2 – 0.4.3）

- **Manager [0.4.3](releases/manager-0.4.3.md)**：Linux x86_64 改用 AppImage 分发；桌面端在 Manager 内下载更新时按 GitHub 发行记录校验文件大小与 SHA-256；核心详情单列能力并明确标注 CPU 帧输出，系统设置补齐常规、显示与诊断分组标题。同期 ADV32 `0.1.7` 与 CMVS `0.1.0-beta.11` 由各自核心仓库独立发布。
- **Manager [0.4.1](releases/manager-0.4.1.md)**：支持为多核心包（如 CrySirror 的 33 个子核心）下的每个逻辑子核心分别配置和重置全局默认值，并接入 `shinki.emu.config_paths` 校验与常用字段中/日/英三语本地化；新增 Steam/PC 版 MAGES. 作品识别（`USRDIR/script.mpk` + `USRDIR/system.mpk` 与 `data/script.cpk` + `data/mes00.cpk`，配套 `impacto 1.0.0-shinki-11`）；完整包含 0.4.0 全部图形、滤镜与两阶段装配升级。
- **Manager [0.4.0](releases/manager-0.4.0.md)**：OpenHarmony 接入 `wgpu 30.0.1` + `FemtoVGWGPURenderer` 硬件加速与异常软件回退；默认图形后端改为平台原生优先并新增启动崩溃回退看门狗；打通 Android/OHOS 同线程零回读 `GpuStage` 与 `GpuSceneServiceV3` 资源加载期按资产 GPU 过滤；内置纯 WGSL 滤镜套件大幅扩容（`realesr-animevideov3`、`Anime4K v4.0.1` 全套、`xBRZ`、AMD FSR 1.0、`Deband`、`SharpBilinear`）；引入 `shinki-pack` 与两阶段移动端发布流程（发布 0 核心基础 `.ipa`/`.hap`）；修复本地库扫描嵌套 SQLite 事务崩溃与单游戏隔离。
- **Manager [0.3.0](releases/manager-0.3.0.md)**：全面升级游戏库、核心页与补丁页的多关键词组合搜索和筛选；新增 45 款经典视觉小说引擎识别规则；游戏画面默认自适应窗口显示；修复 Windows 运行游戏后退出触发 `nvoglv64.dll` 访问冲突的问题并恢复桌面 Release stdout 日志输出。
- **Manager [0.1.2](releases/manager-0.1.2.md)**：游戏内「画面滤镜」菜单新增性能叠加层；移动端底部面板和桌面侧面板加入开合动画并遵循「减少动态效果」设置；Android 优先请求无缝转屏；核心页改用独立详情面板并优先使用系统字体。本次发布桌面端、Android 正式签名 APK 与 OHOS 包，跳过 iOS 构建。

### 历史 Beta 与早期核心交付记录

**历史发行版：Manager 0.1.0-beta.8。** tag [`manager-v0.1.0-beta.8`](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/manager-v0.1.0-beta.8) 指向源码提交 [`051a05bceff139e60ef6f973781ffa1f093fb2fc`](https://github.com/Project-Shinkirou/ShinkiEMU/commit/051a05bceff139e60ef6f973781ffa1f093fb2fc)。本版于 2026 年 11 月 3 日 07:04:31 UTC 公开，共有 19 个资产：九个平台包、九份对应源码包和 OHOS 交接记录。[同提交 CI](https://github.com/Project-Shinkirou/ShinkiEMU/actions/runs/41543961859) 全矩阵通过，[OHOS 交接 gate](https://github.com/Project-Shinkirou/ShinkiEMU/actions/runs/41576487998) 也已通过。

| 平台 | beta.8 实际交付 |
| --- | --- |
| Windows x86_64、Linux x86_64、macOS aarch64/x86_64 | Manager 桌面包，独立核心另行安装。 |
| Android | 一个通用正式发行 APK，包含 aarch64 和 x86_64 两个 ABI，内嵌 8 核：RFVP、Siglus、Artemis、Musica、KiriKiri2、CMVS（本版新增）、Impacto、Ren'Py。 |
| iOS | 三个测试包：aarch64 device-test、aarch64 simulator-test、x86_64 simulator-test。每包内嵌 6 核：RFVP、Siglus、Musica、Sena、Ethornell、ReMinori。 |
| OHOS aarch64 | debug-test 签名 HAP，内嵌 1 核 Musica，使用 OpenHarmony SDK 测试 PKI。设备/模拟器启动和零售设备安装性仍未验证。 |

该版本的 Android 证书 SHA-256 为 `c415bd462d26574758ed455055ff528a3bd6036e39d5ac6887308f8cf69e97fc`。发行资产清单和该源码提交的 [`build/cores.toml`](https://github.com/Project-Shinkirou/ShinkiEMU/blob/051a05bceff139e60ef6f973781ffa1f093fb2fc/build/cores.toml) 记录交付目标与内嵌核心；Android 的两个 ABI 共用一个 APK。新 Musica 补丁需要 Musica 核心 `0.1.0-beta.5` 或更高版本。**Manager beta.7 及更早的公开 tag 和资产保持不变。**

**历史发行版：Manager [0.1.0-beta.7](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/manager-v0.1.0-beta.7)。** 本版从 `fd9c78a4cabf1d80430744e4bb5d140c2a837bb9` 公开九个目标。Android 内嵌七核；iOS 的三个设备/模拟器测试包内嵌六核；OHOS 使用 SDK debug-test-PKI 测试签名。官方 Windows 二进制内部自报 `0.1.0-beta.6`。后续源码功能和核心 pin 更新不改变这些历史下载包。

[KiriKiri2 序号 2 发行版](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-kirikiroid2-web-branch-web-1e3603089b4951c8e2831d978ea6fe5a8097bceeb0a56fdeb65aa3953e67eecf) 已从产品 `fe4e6f2d82c8b61f3f14e13d48af6d57722b9952`、适配提交 `d72046c28e6ada623acdb1d72f7075edd488797d` 公开 Windows、Linux 和两种 macOS 架构。相同适配已静态嵌入 beta.7 Android，不代表 KiriKiri 已进入 iOS 或 OHOS。桌面包附对应源码和原许可证，FMOD 条款单独保留。

[Impacto 序号 3 发行版](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-impacto-tag-0-10-8-930-96de7434c8b1a57df7ff24dcee829282194873fe596677056fa168485cb1555e) 已公开 Windows、Linux 和两种 macOS 架构的包，产品提交为 `5b197c1c656186d3a535bb3486311623516166e5`，上游为 `0.10.8.930`，适配提交为 `34b89c29123d025d96f73ac9a746fb388e572065`。四个平台的对应源码、原生输入、许可和包审计均通过，八个公开二进制/源码附件也已无认证实际下载并核对哈希。此独立发行不替换 Manager6 内置的 `910a820ba3ea8d4dd8d6e19c560df1d5a3bc5157`/序号 2，也不改写已公开的序号 1 资产；目录按序号选中 3，不按发布完成先后排序。

[Ren’Py 序号 1 发行版](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-renpy-tag-8-5-3-26051504-5f537560e1a1b852070dec65946d6c027e9f4f7482bddd8349ed47960c383133) 已公开四个桌面平台，产品提交为 `05326439dcfafb81df79f3dabe0997fb696ad3f3`，上游为 `8.5.3.26051504`，适配提交为 `a52d9d9c006223c2b5a276c05e1b97ffeecbe66f`。每份真实对应源码包的固定重构建配方均逐项核验通过 389/389，包括 107 字节的符号链接目标。八个公开二进制/源码附件已无认证实际下载，哈希均与已验收记录一致；原生许可正文也已逐字节核对固定 fork 和原始输入。
