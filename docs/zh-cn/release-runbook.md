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

常规 Android Manager 打包会将两个 ABI 放进同一个通用 APK。设置 `GRADLE_USER_HOME` 存放调试密钥。不提供发布签名材料时，生成调试签名的测试 APK。APK 随附 KiriKiri 的 Java 宿主。动态核心作为独立 ZIP 交付，不需要 Gradle 签名。

调试版和正式版使用同一套安装规则：从官方目录下载核心，或导入兼容的本地核心 ZIP。本地 ZIP 不必收录到官方目录。安装后重启 Manager。

两个 KiriKiri fork 分别生成 Java、AIDL、JAR 和许可文件。Manager 打包前从 `SHINKI_EMU_CORE_INPUTS` 读取输入，用 `SHINKI_EMU_CORE_INPUT_LOCK` 核对回执和文件哈希，再核对 `build/core-producers.toml` 中各自的 `host_commit`。
APK 通过随包适配器转发生命周期事件。核心专用 JNI 留在适配器内，原生核心在启用时仍通过现有 `AndroidContextV1` 获取进程级上下文。

分仓切换先发布 Manager；确认 Manager 发布可访问，再由各核心仓库发布已验收的目标包。在目录中新增对应组织仓库的公开 URL、大小和 SHA-256。不要覆盖旧标签、资产或已有序号。

制作正式 APK 时，`cargo xtask package` 核对正式签名证书、包名 `org.shinkirou.shinkiemu`、指定的 `versionName` 和 `versionCode`，以及 `minSdk` 28。私有签名构建须用 `SHINKI_EMU_ANDROID_VERSION_CODE` 指定高于上一公开版本的值，否则已安装的用户无法升级。

macOS 产出 `.app`。iOS 模拟器 `.app` 用 ad hoc 签名，真机测试 `.ipa` 用 Apple Development 证书和匹配的开发描述文件。Manager 签名时消费各核心仓库生成的已链接输入，并用产品提交分别核对宿主、各核心来源及文件哈希。普通 CI 不读取签名密钥，也不生成可安装的 IPA。

打包时用 `SHINKI_EMU_MANAGER_FEATURES` 追加 Cargo feature，以逗号分隔。OHOS 的 ARM64 HAP 随包提供独立的 Musica 库，使用 OpenHarmony SDK 测试 PKI 签名；x86_64 HAP 仍仅用于本地 QA。

Manager 和自研核心各自使用所属仓库的 SemVer。外部核心的版本由原项目的真实标签或分支、完整上游提交、适配仓库与提交、`adapter_branch` 和经审查的 `release_sequence` 计算；Manager 的 Cargo 依赖不参与计算。标签保持 `manager-v<semver>`、`core-<slug>-v<semver>` 和 `core-<slug>-<version>`。外部核心重新发行须使用未公开的经确认序号，目录按序号选最新版。

```sh
cargo xtask release --component manager --dry-run
cargo xtask release --component manager --target x86_64-pc-windows-msvc
```

`--dry-run` 只列出 Manager 版本、标签和目标；`--target` 将该目标的产物和 `release.json` 写入 `.work/release/<tag>/<target>/`。`--publish` 使用 `GH_TOKEN` 或 `GITHUB_TOKEN` 发布已审核的 Manager 文件，不发布核心，也不自动提交核心目录。只发 Windows/Android 时，三步均传 `--scope windows-android`。

每份发布记录都要标明本次发布的产品提交。记录来自其他提交，或未记录提交时，需要重新打包。

实玩和 QA 结果供维护者发版时参考，不阻断编译。按实际二进制核对许可、对应源码和重链接材料，包括 [Ren’Py 的分发要求](../licenses/renpy/README.md)。把可公开的材料放进 `.work/release/<tag>/redistribution.zip`。根目录的 `SOURCE.md` 按产物列明许可、精确源码来源和适用的替换或重链接步骤。不要打包未获分发许可的 SDK、游戏资源或密钥。发布工具校验[绑定到本次二进制的收据](../../xtask/README.md#redistribution-review)，上传材料后才公开。

[发布工作流](../../.github/workflows/release.yml)只准备 Manager 桌面包。Android、iOS 和 OpenHarmony 由持有签名材料的构建机使用私有审查后的核心输入组装。维护者核对全部产物及对应源码后，在本地执行 `cargo xtask release --component manager --publish`。

公有仓库的 Actions 产物不是私测渠道。只有已核对所选二进制的上传许可，才使用 `upload_packages=true`；否则在本地或私有仓库准备。

可以用 `source_commit` 指定确切的 40 位产品提交。指定后，触发工作流的 SHA 与产品 SHA 分开记录。

发布全平台 Manager 时，选一次成功且未覆盖 `source_commit` 的运行，将运行编号设为 `RUN_ID`。确认下面两条命令输出的提交一致，再下载产物：

```sh
gh run view "$RUN_ID" --json headSha --jq .headSha
git rev-parse HEAD
gh run download "$RUN_ID" --pattern 'release-files-manager@*' --dir .work/release
```

所有受支持的目标都必须有可发布的包。调试签名的 Android APK 不能替代正式包。

下载会为每份产物创建一个目录。将 `<tag>/<target>/` 合并到 `.work/release/<tag>/`，再用同提交、同版本、同范围分别准备 Android、iOS 和 OHOS。核对全部产物并准备再分发材料后再发布。`VERSION` 设为该次运行的 Manager 版本：

```sh
cargo xtask release --component manager --target aarch64-unknown-linux-ohos --version "$VERSION"
cargo xtask release --component manager --version "$VERSION" --scope all --publish
```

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

Android 正式发行证书 SHA256 仍为 `c415bd462d26574758ed455055ff528a3bd6036e39d5ac6887308f8cf69e97fc`。发行资产清单和该源码提交的 [`build/cores.toml`](https://github.com/Project-Shinkirou/ShinkiEMU/blob/051a05bceff139e60ef6f973781ffa1f093fb2fc/build/cores.toml) 记录交付目标与内嵌核心；Android 的两个 ABI 共用一个 APK。新 Musica 补丁需要 Musica 核心 `0.1.0-beta.5` 或更高版本。**Manager beta.7 及更早的公开 tag 和资产保持不变。**

**历史发行版：Manager [0.1.0-beta.7](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/manager-v0.1.0-beta.7)。** 本版从 `fd9c78a4cabf1d80430744e4bb5d140c2a837bb9` 公开九个目标。Android 内嵌七核；iOS 的三个设备/模拟器测试包内嵌六核；OHOS 使用 SDK debug-test-PKI 测试签名。官方 Windows 二进制内部自报 `0.1.0-beta.6`。后续源码功能和核心 pin 更新不改变这些历史下载包。

[KiriKiri2 序号 2 发行版](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-kirikiroid2-web-branch-web-1e3603089b4951c8e2831d978ea6fe5a8097bceeb0a56fdeb65aa3953e67eecf) 已从产品 `fe4e6f2d82c8b61f3f14e13d48af6d57722b9952`、适配提交 `d72046c28e6ada623acdb1d72f7075edd488797d` 公开 Windows、Linux 和两种 macOS 架构。相同适配已静态嵌入 beta.7 Android，不代表 KiriKiri 已进入 iOS 或 OHOS。桌面包附对应源码和原许可证，FMOD 条款单独保留。

[Impacto 序号 3 发行版](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-impacto-tag-0-10-8-930-96de7434c8b1a57df7ff24dcee829282194873fe596677056fa168485cb1555e) 已公开 Windows、Linux 和两种 macOS 架构的包，产品提交为 `5b197c1c656186d3a535bb3486311623516166e5`，上游为 `0.10.8.930`，适配提交为 `34b89c29123d025d96f73ac9a746fb388e572065`。四个平台的对应源码、原生输入、许可和包审计均通过，八个公开二进制/源码附件也已无认证实际下载并核对哈希。此独立发行不替换 Manager6 内置的 `910a820ba3ea8d4dd8d6e19c560df1d5a3bc5157`/序号 2，也不改写已公开的序号 1 资产；目录按序号选中 3，不按发布完成先后排序。

[Ren’Py 序号 1 发行版](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-renpy-tag-8-5-3-26051504-5f537560e1a1b852070dec65946d6c027e9f4f7482bddd8349ed47960c383133) 已公开四个桌面平台，产品提交为 `05326439dcfafb81df79f3dabe0997fb696ad3f3`，上游为 `8.5.3.26051504`，适配提交为 `a52d9d9c006223c2b5a276c05e1b97ffeecbe66f`。每份真实对应源码包的固定重构建配方均逐项核验通过 389/389，包括 107 字节的符号链接目标。八个公开二进制/源码附件已无认证实际下载，哈希均与已验收记录一致；原生许可正文也已逐字节核对固定 fork 和原始输入。
