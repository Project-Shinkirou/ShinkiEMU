---
title: 移动端游玩与装配指南
description: 在 Android、iOS 与 OpenHarmony 设备上传输 PC 视觉小说、配置存储权限、装配核心与触屏游玩的完整指南。
---

# 移动端游玩与装配指南

ShinkiEMU 支持在 **Android 9+**、**iOS 16+** 与 **OpenHarmony** 设备上原生运行 PC 视觉小说。由于移动系统的安全沙箱、签名机制和存储权限与桌面端不同，这份指南专门面向手机和平板玩家，一步步说明如何准备游戏、安装或装配核心并顺利开玩。

---

## 一、通用准备：如何把 PC 游戏整理到手机上

无论使用 Android、iOS 还是 OpenHarmony，在把电脑里的视觉小说传到移动设备前，都建议先做这 4 步检查：

1. **先在电脑上完成安装或解压**
   - ShinkiEMU 不会执行 Windows 的 `setup.exe` 安装程序，也不会自动解压 `.rar` 或自解压包。
   - 如果游戏来自光盘或数字安装包，请先在电脑上安装出完整的游戏运行目录（里面能看到 `*.xp3`、`Scene.pck`、`*.hcb`、`*.pfs`、`*.paz`、`*.cpz`、`*.arc`、`game/*.rpa` 等游戏数据文件），再把**整个游戏文件夹**传到手机。
   - 不要只复制桌面快捷方式（`.lnk`）或单独复制一个 `.exe`。
2. **注意压缩包里的日文文件名编码（非常关键！）**
   - 很多老 Galgame 压缩包内部使用日文 Shift-JIS（代码页 `932`）记录文件名。直接用系统自带解压工具在中文系统或手机上解压，文件名很容易变成乱码，导致引擎找不到脚本或立绘。
   - **推荐做法**：在电脑上使用 **Bandizip** 或 **7-Zip**，显式选择代码页 `Shift-JIS (932)` 解压无乱码后，再直接复制文件夹到手机（或重新打包为 **UTF-8 编码的 ZIP** 再传输）。
3. **Android 玩家也可直接在手机上用商店下载**
   - Android 版 Manager 内置 **Steam** 与 **DLsite** 下载功能，已购的正版 PC 作品可以直接下载到手机本地目录，省去电脑中转。
4. **不要把游戏放进容易被系统清理的临时目录**
   - 建议在手机上新建一个固定、清晰的总目录（例如 `VisualNovels/`），每部作品单独一个子文件夹，避免和相册、微信缓存混在一起。

---

## 二、Android 完整指南（Android 9+ / API 28+）

### 1. 安装 Manager

从[官方下载页](https://project-shinkirou.github.io/zh-cn/shinkiemu/#download)或 [GitHub Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases) 下载 `ShinkiEMU-Manager-<版本>-android-universal.apk`。

- 该 APK 为正式生产证书签名的**通用安装包**，同时包含 `arm64-v8a`（绝大多数真机）与 `x86_64`（部分平板/模拟器）两个 ABI。
- **升级提示**：如果设备上残留非常早期的旧签名测试包导致无法覆盖安装，请先备份数据后卸载旧版再安装新版。

### 2. 配置游戏库目录与存储权限（SAF vs 所有文件访问）

Android 提供了两种文件访问机制，理解它们的区别可以避开 90% 的启动问题：

| 权限方式 | 适用情况 | 注意事项 |
|---|---|---|
| **系统文件夹选择器（SAF）** | 添加文件夹时系统弹出的授权框 | Manager 本身可以扫描识别作品，但**部分原生引擎核心需要直接用操作系统路径读取大文件**，仅靠 SAF 可能无法启动。 |
| **所有文件访问权限（Android 11+）** | 推荐绝大多数玩家开启 | 在首次引导或**设置 → 库目录 → 允许访问共享存储**点击授权，跳转到 Android 系统设置开启。开启后，核心可以直接读取共享存储中的游戏目录。 |

- **游戏卡片上出现“划掉的文件夹”图标怎么办？**
  这表示选中的引擎核心无法通过当前权限直接访问该文件夹。点击该游戏查看详情页的提示原因，通常在**设置 → 库目录 → 允许访问共享存储**授予权限，或将游戏移动到应用可直访的共享目录即可解决。
- Manager 会在库目录中自动创建 `.nomedia` 文件，防止游戏里的数千张 CG 和立绘污染你的手机系统相册。

### 3. 安装与更新核心

Android 版 Manager 采用**按需动态安装核心**（APK 本身不内置庞大的引擎核心，以保持体积精简）：

1. **在线安装（推荐）**：打开底部导航栏的**核心**页，筛选或搜索需要的引擎核心，点击**安装**。Manager 会自动下载匹配你设备架构的官方核心包并校验 SHA-256。
2. **本地 ZIP 导入**：如果你从官方核心仓库下载了离线包，可在核心页点击**从文件安装**选择核心 ZIP。
   - **务必匹配设备架构（ABI）**：绝大多数 Android 手机是 `arm64-v8a`（对应 `aarch64-linux-android`）；`x86_64` 模拟器或设备必须安装 `x86_64-linux-android` 的核心包，混用会被校验拒绝。
3. **重启生效**：Android 上安装、更新或卸载核心后，需要**完全关闭并重新打开 Manager** 才能加载新核心。

### 4. Android 游玩操作与排错提示

- **呼出游戏内菜单**：点击屏幕右上角半透明圆形菜单按钮（手指按住画面时会自动隐藏以免遮挡视线），或直接按 Android 系统**返回键 / 侧滑返回**。
- **查看或分享诊断信息**：如果遇到崩溃或黑屏，进入**设置 → 关于 → 分享诊断日志**，通过系统分享面板导出**已脱敏的诊断摘要**（不会包含原始全量日志、账号凭据或游戏内容）。
- **显卡后端设置**：Android 默认使用 Vulkan（`auto`），可在**设置 → 系统**查看当前 GPU 信息。如使用电脑上的 Android 模拟器测试，务必开启硬件加速（`-gpu host`），不要使用软件渲染（SwiftShader），否则界面可能停留在首帧。
- **暂不支持项**：Android 版暂不支持手柄映射（`gilrs` 仅桌面端可用）与 Bangumi 进度同步（因上游 TLS 依赖限制）。

---

## 三、iOS 装配与侧载指南（iOS 16+）

### 为什么 iOS 需要“装配核心”？

iOS 系统不允许应用在安装后从网络动态下载并加载新的原生动态库（Framework）。自 Manager `0.4.0` 起，ShinkiEMU 采用**两阶段灵活装配**方案：

- GitHub Releases 发布轻量化的 **0 核心基础 IPA**（`ShinkiEMU-Manager-<版本>-ios-aarch64-device-sideload.ipa`）。
- 你可以自由选择自己想玩的引擎核心（例如只装 Musica + Siglus + KrKr2，或者装齐全部支持 iOS 的核心），将它们装配进 IPA 后再进行个人签名与侧载。这样既能减小安装包体积，也不用等 Manager 发版就能升级单个核心！

目前支持 iOS Framework 的核心详见[`build/cores.toml`](../../build/cores.toml)（带 `ios_framework = true` 标记，如 `rfvp`、`siglus_rs`、`shinki.emu.musica`、`shinki.emu.cmvs`、`sena-rs`、`ethornell-rs`、`ReMinori`、`krkr2` 等）。

### 方式一：通过 GitHub Actions 云端一键装配（无需 Mac，最简单）

如果你没有 macOS 电脑，可以直接用 GitHub 提供的云端工作流装配 IPA：

1. Fork [`Project-Shinkirou/ShinkiEMU`](https://github.com/Project-Shinkirou/ShinkiEMU) 到你自己的 GitHub 账号。
2. 打开你 Fork 仓库的 **Actions** 标签页，启用工作流后选择 **Assemble Mobile Package**（`.github/workflows/assemble-mobile.yml`）。
3. 点击 **Run workflow**，填写以下参数：
   - `manager_version`：目标 Manager 版本号（例如 `0.4.3`，不含前缀 `v`）。
   - `platform`：选择 `ios`。
   - `cores`：填 `all`（装配全部可用 iOS 核心），或用英文逗号指定需要的核心（如 `rfvp,siglus_rs,krkr2`，也可精确指定版本 `rfvp@0.7.0-shinki-4`）。
   - `publish_to_release`：保持 `false`（普通玩家只需下载构建产物 Artifact）。
4. 等待几分钟任务完成后，在工作流运行页底部的 **Artifacts** 中下载已经装配好的 `.ipa`。

### 方式二：在 macOS 本机使用 `shinki-pack` 装配

如果你使用 macOS 且具备开发环境，可以用仓库内置的 `shinki-pack` 工具直接装配：

```sh
# 1. 构建 shinki-pack
cargo build --locked --release -p shinki-emu-pack

# 2. 将一个或多个 aarch64-apple-ios 核心 ZIP 装配到 0 核心基础 IPA 中
./target/release/shinki-pack assemble \
  --base ShinkiEMU-Manager-0.4.3-ios-aarch64-device-sideload.ipa \
  --core rfvp-aarch64-apple-ios.zip \
  --core krkr2-aarch64-apple-ios.zip \
  --codesign-identity - \
  --out ShinkiEMU-iOS-assembled.ipa

# 3. 校验装配产物完整性
./target/release/shinki-pack verify ShinkiEMU-iOS-assembled.ipa
```

### 重签与侧载到 iPhone / iPad

官方与云端工作流产出的真机 IPA 使用 **ad hoc 签名**，**不包含个人描述文件（Provisioning Profile）**。安装到真机前：

1. 使用你自己的 Apple ID 或开发者证书，通过 **AltStore**、**SideStore**、**Sideloadly** 或 **Xcode / ios-app-signer** 对 `.ipa` 进行重签并安装（请确保签名工具同时重签 `Payload/ShinkiEMU.app/Frameworks/` 下的全部内置核心 Framework）。
2. 首次打开前，按 iOS 提示在「设置 → 通用 → VPN 与设备管理」信任签名证书（iOS 16+ 如需侧载开发版还需开启「开发者模式」）。
3. **导入游戏到 iPhone / iPad**：通过 iOS 系统「文件（Files）」应用，或连接电脑用 Finder / iTunes 文件共享，将整理好的 PC 游戏文件夹放入 ShinkiEMU 可访问的目录，再在 Manager 中添加该文件夹即可。

---

## 四、OpenHarmony / HarmonyOS 指南

> [!NOTE]
> OpenHarmony 是正式支持的平台。官方构建使用 SDK 测试 PKI 签名，面向具备开发者模式与测试设备的用户。

### 1. 支持的核心与架构

- 发布页提供 **0 核心基础 HAP**（`ShinkiEMU-Manager-<版本>-ohos-aarch64-debug-test-signed.hap`）。
- 支持装配的核心在 [`build/cores.toml`](../../build/cores.toml) 中带有 `ohos_hap` 声明，当前包括 `shinki.emu.musica`、`shinki.emu.cmvs`、`shinki.emu.adv32`、`shinki.emu.lucifen`。
- 自 Manager `0.4.0` 起，OpenHarmony 已接入 `wgpu 30.0.1` + `FemtoVGWGPURenderer` 硬件加速，初始化异常时会自动回退到软件渲染器；也可在**设置 → 系统**手动切换 `auto` / `software`，或通过环境变量 `SHINKI_EMU_OHOS_SOFTWARE=1` 强制软件渲染。

### 2. 装配与安装 HAP

- **云端装配**：与 iOS 相同，运行 Fork 仓库中的 **Assemble Mobile Package**（`.github/workflows/assemble-mobile.yml`），将 `platform` 设为 `ohos`、`cores` 设为 `all` 或指定核心列表，工作流会自动下载 HarmonyOS 命令行工具并生成临时测试签名 HAP。
- **本机装配与安装**：使用 `shinki-pack assemble` 传入 8 个 `--ohos-*` 签名参数（详见 [CLI 与环境变量参考](cli-reference.md#三shinki-packsourcetoolsshinki-emu-pack)），再通过 `hdc` 安装到已信任对应签名且开启开发者调试的 ARM64 设备：

```sh
hdc -t <device_id> install ShinkiEMU-ohos-assembled.hap
```

> 若设备拒绝测试签名，请停止安装并改用你自己的合法调试签名配置，不要强行修改设备信任设置。

---

## 五、移动端常见问题速查

- **游戏太大，手机空间不够怎么办？** 应用 Luau 汉化补丁时默认会输出到新目录（占用两份空间）。确认补丁输出正常后，可在保留电脑备份的前提下删掉手机上的未打补丁目录，或先在电脑上用 Manager 做好补丁输出再传到手机。
- **发热或掉帧怎么调？** 进入**设置 → 系统**将「帧率上限」设为 `30` 或 `60`；在**滤镜**页选择「原画」或轻量级 `SharpBilinear` / `Anime4K S`，关闭较重的 `VL` 或 `Real-ESRGAN` 滤镜；游戏内打开**性能叠加**可实时查看耗时。
- **存档怎么和电脑互通？** 先关闭手机和电脑上的游戏，再按[用户指南 → 数据与存档](user-guide.md#十数据目录与存档管理)和对应核心文档中的存档路径复制存档目录即可。

更多故障排查请参见[故障排查与常见问题](troubleshooting.md)。
