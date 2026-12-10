---
title: 发布与维护手册
description: Cargo 打包、签名、发布条件和历史交付记录。
---

# 发布与维护手册

本地构建和测试见[从源码构建](build-and-release.md)。本手册记录 Cargo 打包流程、签名、发布条件和历史交付。

[游戏目录中的磁盘布局](build-and-release.md#游戏目录中的磁盘布局)同时适用于本地构建和发行包。

## 打包与发布

Manager 的 `package` 构建并打包宿主，不构建核心。各核心由所属仓库的 CI 构建，按目标生成独立包或已链接的签名宿主输入。独立包仍使用 ABI v3、`core.json` 和逐文件哈希；许可、对应源码和重链接要求不变。打包前先安装 `cargo-about`。

```sh
cargo xtask package --target x86_64-pc-windows-msvc --manager --version 0.1.0-qa.1 --out .work/manager-package
cargo xtask package --target aarch64-linux-android --manager --version 0.1.0-qa.1 --out .work/android-test
cargo xtask package --target x86_64-unknown-linux-gnu --manager --version 0.1.0-qa.1 --out .work/linux-manager
```

测试构建使用不同的 SemVer，例如 `0.1.0-qa.1`。Gradle 首次同步成功后，可设置 `SHINKI_EMU_GRADLE_OFFLINE=1` 离线打包。

Android Manager 通用 APK 包含两个 ABI。测试包与发行包均使用生产证书签名。缺少签名材料时，可用 cargo-ndk 编译 Manager 原生库。APK 随附 KiriKiri 的 Java 宿主，动态核心作为独立 ZIP 交付。

从官方目录下载核心，或导入兼容的本地核心 ZIP。安装后重启 Manager。

两个 KiriKiri fork 分别生成 Java、AIDL、JAR 和许可文件。Manager 打包前从 `SHINKI_EMU_CORE_INPUTS` 读取输入，用 `SHINKI_EMU_CORE_INPUT_LOCK` 核对回执和文件哈希，再核对 `build/core-producers.toml` 中各自的 `host_commit`。
APK 通过随包适配器转发生命周期事件。核心专用 JNI 留在适配器内，原生核心在启用时仍通过现有 `AndroidContextV1` 获取进程级上下文。

分仓切换先发布 Manager；确认 Manager 发布可访问，再由各核心仓库发布已验收的目标包。在目录中新增对应组织仓库的公开 URL、大小和 SHA-256。不要覆盖旧标签、资产或已有序号。

打包 APK 时，`cargo xtask package` 核对[生产证书](../../Platforms/Android/production-certificate.sha256)、包名 `org.shinkirou.shinkiemu`、指定的 `versionName` 和 `versionCode`，以及 `minSdk` 28。用 `SHINKI_EMU_ANDROID_VERSION_CODE` 指定高于上一公开 APK 的值。密钥库和密码通过[签名环境变量](../../xtask/README.md#android-signing)提供。

macOS 产出 `.app`。iOS 模拟器 `.app` 和真机 `*-device-sideload.ipa` 使用 ad hoc 签名。真机 IPA 不内置描述文件，接收方用自己的签名身份和描述文件重签应用与内置 Framework 后侧载。Manager 只消费各核心仓库的已链接输入，分别核对宿主提交、核心来源和文件哈希。

打包时用 `SHINKI_EMU_MANAGER_FEATURES` 追加 Cargo feature，以逗号分隔。OHOS 的 ARM64 HAP 随包提供独立的 Musica 库，使用 OpenHarmony SDK 测试 PKI 签名；x86_64 HAP 仍仅用于本地 QA。

按[组织的发行标签规则](https://github.com/Project-Shinkirou/.github/blob/main/CHARTER.md#发行标签)命名：Manager 和自研核心直接用 SemVer，外部核心用 `<上游版本>-shinki-<维护序号>`。外部核心包和目录仍保留完整的来源、摘要与审查序号。

### 通过 tag 发布 Manager

在私有输入仓准备[同名 tag 与锁定输入](../../xtask/README.md#private-mobile-build-inputs)。Android、iOS 真机和 OHOS 分别用 GitHub 托管 Linux、macOS 和 Windows 构建，不注册本地工作站。

`manager-mobile-release` 仅允许 tag。私有输入仓的只读部署密钥和 Android 生产签名存为环境 secret。OHOS 参照 [HarmonyOS CI 示例](https://github.com/harmonyos-dev/harmonyos-github-action-example)，在 GitHub 托管 Windows runner 上按固定哈希下载 HarmonyOS 命令行 SDK，并生成 SDK 测试签名；不依赖本地 DevEco Studio。

Release 只附二进制，保留包内许可证及 GitHub 自带的 tag 源码链接。SDK、游戏数据和签名材料不进入公开附件。

在已进入 `main` 的审核提交上执行：

```sh
cargo xtask release --component manager --version "$VERSION" --dry-run
git tag -a "$VERSION" -m "ShinkiEMU Manager $VERSION"
git push origin "refs/tags/$VERSION"
```

七个构建目标通过后，CI 自动公开六个 `ShinkiEMU-Manager-*` 文件：Windows ZIP、Linux x86_64 AppImage、macOS Universal DMG、Android 双 ABI 正式签名 APK、iOS 真机 IPA 与 OHOS ARM64 测试签名 HAP。DMG 内含 ad hoc 签名应用与 Applications 快捷方式，不做 Apple 公证。iOS 模拟器可继续用 `cargo xtask package` 测试，不进入 Release。任务失败应修正配置后重跑，不移动已公开 tag。

### 通过 tag 发布独立核心

先公开 Manager。按 [CoreKit 发布契约](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/tools/core-ci#publishing-an-independent-core)在所属核心仓库推送版本 tag。CI 核对 Manager 已公开且全部独立构建目标通过后，只上传二进制 ZIP。确认公开下载地址、大小及 SHA-256 后再更新核心目录。

快照和目录命令见[元数据](metadata.md)，原生包格式见[核心 ABI](core-abi.md)。

## 发布历史

发布说明：[beta.4](releases/manager-0.1.0-beta.4.md)、[beta.5](releases/manager-0.1.0-beta.5.md)、[beta.6](releases/manager-0.1.0-beta.6.md)、[beta.8](releases/manager-0.1.0-beta.8.md)。

**历史发行版：Manager 0.1.0-beta.8。** tag [`manager-v0.1.0-beta.8`](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/manager-v0.1.0-beta.8) 指向源码提交 [`051a05bceff139e60ef6f973781ffa1f093fb2fc`](https://github.com/Project-Shinkirou/ShinkiEMU/commit/051a05bceff139e60ef6f973781ffa1f093fb2fc)。本版于 2026 年 11 月 3 日 07:04:31 UTC 公开，共有 19 个资产：九个平台包、九份对应源码包和 OHOS 交接记录。[同提交 CI](https://github.com/Project-Shinkirou/ShinkiEMU/actions/runs/41543961859) 全矩阵通过，[OHOS 交接 gate](https://github.com/Project-Shinkirou/ShinkiEMU/actions/runs/41576487998) 也已通过。

| 平台 | beta.8 实际交付 |
| --- | --- |
| Windows x86_64、Linux x86_64、macOS aarch64/x86_64 | Manager 桌面包，独立核心另行安装。 |
| Android | 一个通用正式发行 APK，包含 aarch64 和 x86_64 两个 ABI，内嵌 8 核：RFVP、Siglus、Artemis、Musica、KiriKiri2、CMVS（本版新增）、Impacto、Ren'Py。 |
| iOS | 三个测试包：aarch64 device-test、aarch64 simulator-test、x86_64 simulator-test。每包内嵌 6 核：RFVP、Siglus、Musica、Sena、Ethornell、ReMinori。 |
| OHOS aarch64 | 实验性 debug-test 签名 HAP，内嵌 1 核 Musica，使用 OpenHarmony SDK 测试 PKI。设备/模拟器启动和零售设备安装性仍未验证。 |

该版本的 Android 证书 SHA-256 为 `c415bd462d26574758ed455055ff528a3bd6036e39d5ac6887308f8cf69e97fc`。发行资产清单和该源码提交的 [`build/cores.toml`](https://github.com/Project-Shinkirou/ShinkiEMU/blob/051a05bceff139e60ef6f973781ffa1f093fb2fc/build/cores.toml) 记录交付目标与内嵌核心；Android 的两个 ABI 共用一个 APK。新 Musica 补丁需要 Musica 核心 `0.1.0-beta.5` 或更高版本。**Manager beta.7 及更早的公开 tag 和资产保持不变。**

**历史发行版：Manager [0.1.0-beta.7](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/manager-v0.1.0-beta.7)。** 本版从 `fd9c78a4cabf1d80430744e4bb5d140c2a837bb9` 公开九个目标。Android 内嵌七核；iOS 的三个设备/模拟器测试包内嵌六核；OHOS 使用 SDK debug-test-PKI 测试签名。官方 Windows 二进制内部自报 `0.1.0-beta.6`。后续源码功能和核心 pin 更新不改变这些历史下载包。

[KiriKiri2 序号 2 发行版](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-kirikiroid2-web-branch-web-1e3603089b4951c8e2831d978ea6fe5a8097bceeb0a56fdeb65aa3953e67eecf) 已从产品 `fe4e6f2d82c8b61f3f14e13d48af6d57722b9952`、适配提交 `d72046c28e6ada623acdb1d72f7075edd488797d` 公开 Windows、Linux 和两种 macOS 架构。相同适配已静态嵌入 beta.7 Android，不代表 KiriKiri 已进入 iOS 或 OHOS。桌面包附对应源码和原许可证，FMOD 条款单独保留。

[Impacto 序号 3 发行版](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-impacto-tag-0-10-8-930-96de7434c8b1a57df7ff24dcee829282194873fe596677056fa168485cb1555e) 已公开 Windows、Linux 和两种 macOS 架构的包，产品提交为 `5b197c1c656186d3a535bb3486311623516166e5`，上游为 `0.10.8.930`，适配提交为 `34b89c29123d025d96f73ac9a746fb388e572065`。四个平台的对应源码、原生输入、许可和包审计均通过，八个公开二进制/源码附件也已无认证实际下载并核对哈希。此独立发行不替换 Manager6 内置的 `910a820ba3ea8d4dd8d6e19c560df1d5a3bc5157`/序号 2，也不改写已公开的序号 1 资产；目录按序号选中 3，不按发布完成先后排序。

[Ren’Py 序号 1 发行版](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-renpy-tag-8-5-3-26051504-5f537560e1a1b852070dec65946d6c027e9f4f7482bddd8349ed47960c383133) 已公开四个桌面平台，产品提交为 `05326439dcfafb81df79f3dabe0997fb696ad3f3`，上游为 `8.5.3.26051504`，适配提交为 `a52d9d9c006223c2b5a276c05e1b97ffeecbe66f`。每份真实对应源码包的固定重构建配方均逐项核验通过 389/389，包括 107 字节的符号链接目标。八个公开二进制/源码附件已无认证实际下载，哈希均与已验收记录一致；原生许可正文也已逐字节核对固定 fork 和原始输入。
