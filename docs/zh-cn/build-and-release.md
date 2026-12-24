---
title: 从源码构建
description: Cargo 本地构建、固定原生依赖、两阶段移动端装配与构建目标矩阵。
---

# 从源码构建

ShinkiEMU 仓库用 Cargo 构建 Manager 及配套工具（`shinki-emu-headless`、`shinki-emu-pack`）。各原生核心在自己的仓库按 [CoreKit 生产规范](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/tools/core-ci)构建、测试和打包。`cargo xtask` 用于查看目标矩阵、校验元数据与运行 Manager CI。打包发布和历史交付记录见[发布与维护手册](release-runbook.md)，出帧验收、回放和界面截图见[无窗口运行](headless.md)，命令行参数与环境变量汇总见[CLI 与环境变量参考](cli-reference.md)。

## 游戏目录中的磁盘布局

ShinkiEMU 自己写入游戏目录的文件统一放在 `<game>/.shinki/` 下。Musica 存档用 `musica/saves/`，下载的补丁用 `patch/`，事务暂存用 `staging/`，原文件和清单用 `backup/<id>/`，原位覆盖的结果写进 `patch-result.json`。写入时校验路径，不跟随目录链接。第三方核心沿用各自上游的存储约定。

## 输入与依赖

Manager 的 [`Cargo.toml`](../../Cargo.toml) 和 [`Cargo.lock`](../../Cargo.lock) 将 ABI、SDK 和共用库固定在公开的 [ShinkiEMU CoreKit](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) 同一个提交上。Manager 的 Cargo 依赖不包含核心运行时。[`build/cores.toml`](../../build/cores.toml) 记录目标支持和加载策略，[`build/core-producers.toml`](../../build/core-producers.toml) 记录组织 fork 的 URL 和经审查的提交。另见 [Manager 依赖](../../build/dependencies.toml)与[目标定义](../../build/targets.toml)。

用 `git clone https://github.com/Project-Shinkirou/ShinkiEMU` 克隆。安装 Git 和 rustup，由 [`rust-toolchain.toml`](../../rust-toolchain.toml) 选用 Rust `stable`。按需安装 Rust 目标和对应的原生编译器、CMake、Ninja、SDK。

安装 Git LFS，在仓库根目录运行 `git lfs pull --include='Assets/Fonts/*.ttf'`，获取 Manager 内置的中文和日文回退字体。

CoreKit 构建工具会在 `.work/vcpkg` 准备固定版本的 vcpkg，按清单和 triplet 安装到 `.work/vcpkg-installs/<triplet>-<key>/installed/`。下载和二进制缓存分别在 `.work/vcpkg-downloads/`、`.work/vcpkg-binary-cache/`。如需共用一份固定版本的 vcpkg，设置 `SHINKI_EMU_VCPKG_ROOT`。系统包和 SDK 要单独安装。核心专用依赖按各核心仓库的构建说明准备。

打包、运行 `ci` 或准备发布前，先安装固定版本的许可证工具：

```sh
cargo install cargo-about --version 0.9.3 --locked --features cli --bin cargo-about
```

### 移动端两阶段打包与输入

自 Manager `0.4.0` 起，iOS 与 OpenHarmony 采用**两阶段打包流程**：

1. **阶段一（0 核心基础包）**：Manager 仓库的 `cargo xtask package` 在 iOS 和 OpenHarmony 目标上默认使用 `--bundled-cores none`，直接生成不内置原生核心的基础 `.ipa`（或模拟器 `.app`）与 `.hap`。若在 iOS/OHOS 上传入旧参数 `--bundled-cores configured`，`xtask` 会直接报错并提示改用 `shinki-pack assemble`。
2. **阶段二（按需核心装配）**：使用仓库内置工具 `shinki-pack`（`cargo build --locked --release -p shinki-emu-pack`）或手动工作流 [`.github/workflows/assemble-mobile.yml`](../../.github/workflows/assemble-mobile.yml)，将各核心仓库独立发布的同目标 v2 核心包自由装配进 0 核心基础包并重新签名校验。端到端操作步骤见[移动端游玩与装配指南](mobile-guide.md)与[CLI 与环境变量参考](cli-reference.md)。

Android 通用 APK 仍需在私有构建环境中暂存经审查的 KiriKiri Java 宿主输入：`SHINKI_EMU_CORE_INPUTS` 指向输入根目录，`SHINKI_EMU_CORE_INPUT_LOCK` 指向单独审查过的锁文件（`schema` 为 `shinki.emu.core-input-lock.v1`，`receipts` 将每份回执相对路径映射到其 SHA-256）。回执本身不授予信任，锁文件应独立于输入产物管理：

| 平台 | 打包阶段与输入 | Manager / `shinki-pack` 校验内容 |
| --- | --- | --- |
| Android | `xtask package` 消费 `android-host/<core>/host.json` | `kirikiroid2-web` 和 `krkr2` 的 Java、AIDL、JAR 和许可文件；运行 Gradle 前核对仓库、`host_commit`、Activity 适配器与逐文件哈希 |
| iOS、OpenHarmony | `xtask package --bundled-cores none` 生成基础包；`shinki-pack assemble` 消费同目标 v2 核心 ZIP | 核对目标架构、ABI v3、`core.json` 清单与逐文件 SHA-256，以及签名凭据与包内原生库完整性 |

### Windows x64

安装 Visual Studio C++ 工具、CMake、Ninja 和 NASM。在 x64 Visual Studio 开发者环境中运行 Cargo 和打包命令（`vcvars64.bat`，PowerShell 用 `Launch-VsDevShell.ps1 -Arch amd64`）。打包从 `%VCToolsRedistDir%\x64` 取 `VCRUNTIME140.dll` 等可再分发的 MSVC 运行库。

`Assets/Effects/dxc.lock.json` 记录的是 ZIP 内的原始条目名，不是文件系统路径。当前 DXC 压缩包的条目名使用反斜杠，部分 ZIP 工具会显示成正斜杠。

同一进程运行 Impacto 和 KiriKiri 时，Windows 会按文件名复用已加载的 DLL，两者的 `fmt.dll` 必须 ABI 兼容。Impacto 使用 fmt 11.2.0 处理 [#37](https://github.com/Project-Shinkirou/ShinkiEMU/issues/37)。

### Linux 桌面

Ubuntu 24.04 上的桌面构建需要以下开发包：

```sh
sudo apt-get install -y --no-install-recommends build-essential cmake ninja-build pkg-config nasm yasm patchelf autoconf automake libtool libltdl-dev autoconf-archive python3-jinja2 python3-venv libxtst-dev libxxf86vm-dev libxinerama-dev bison flex gperf libssl-dev libasound2-dev libudev-dev libx11-dev libx11-xcb-dev libxcb1-dev libxrandr-dev libxi-dev libxcursor-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libfontconfig1-dev libegl1-mesa-dev libgl1-mesa-dev libvulkan-dev libgtk-3-dev libwebkit2gtk-4.1-dev mesa-vulkan-drivers xvfb xauth unzip jq
```

RFVP 的构建在自己的仓库通过 `pkg-config` 找到 GStreamer 和 GLib，核心 ZIP 不包含这些库。在运行 Ubuntu 的设备上安装 `libgstreamer1.0-0 libgstreamer-plugins-base1.0-0 libglib2.0-0t64 gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-libav`。尚未切换到 t64 的发行版使用 `libglib2.0-0`。

Linux x86_64 发行包为 AppImage。下载后用 `chmod +x` 赋予执行权限，在带图形驱动的 X11 或 Wayland 环境中运行。FUSE 不可用时，用 `APPIMAGE_EXTRACT_AND_RUN=1` 启动。本地 `cargo xtask package` 暂存目录可直接运行 `./shinki-emu-manager`。Manager 使用发行版的 glibc、libstdc++、fontconfig、udev 和 ALSA，启动时也需要 GTK 3 和 WebKitGTK 4.1（Ubuntu 安装 `libwebkit2gtk-4.1-0` 会同时装上 GTK 3）。Impacto 另需 `libdrm2`。KiriKiri2 使用系统的 OpenGL、X11、OpenMP、Pango 和 GTK（Ubuntu 24.04 上为 `libgl1 libglx0 libopengl0 libx11-6 libgomp1 libpangocairo-1.0-0 libpangoft2-1.0-0 libgtk-3-0t64`）。

### Android

构建通用 Manager APK 需要 cargo-ndk 4.1.2 和两个 Rust 目标。将 `ANDROID_HOME` 指向 SDK 目录，`ANDROID_NDK_HOME` 指向其中的 `ndk/30.0.16248370`。APK 打包需要 JDK 27（设置 `JAVA_HOME`，将其 `bin` 加入 `PATH`）、SDK platform 37.2 和 build-tools 37.0.0。仓库自带 Gradle wrapper。

[Gradle 9.8.2 兼容性表](https://docs.gradle.org/9.8.2/userguide/compatibility.html#java_runtime)确认 wrapper 可以在 JDK 27 下运行。[Android Gradle Plugin 9.4](https://developer.android.com/build/releases/agp-9-4-0-release-notes) 最低要求 JDK 17。项目使用 AGP 9.4.1，Java 和 Kotlin 仍生成 JVM 17 字节码。

```sh
cargo install cargo-ndk --locked --version 4.1.2
rustup target add aarch64-linux-android x86_64-linux-android
sdkmanager --sdk_root="$ANDROID_HOME" --channel=0 "platforms;android-37.2" "build-tools;37.0.0" "ndk;30.0.16248370"
```

`xtask package` 把 NDK 的 CMake 工具链传给 Cargo，ABI 与 API 28 均沿用 cargo-ndk 的目标设置。shaderc 等从 Cargo 构建脚本调用 CMake 的依赖也使用同一套配置。

打包 APK 前，按[移动端两阶段打包与输入](#移动端两阶段打包与输入)准备两套 KiriKiri 宿主文件。APK 不含原生核心。[Impacto](https://github.com/Project-Shinkirou/impacto)、[Ren’Py](https://github.com/Project-Shinkirou/renpy) 等核心由各自的仓库分别生成 `aarch64-linux-android` 和 `x86_64-linux-android` 的独立 ZIP。安装时使用与进程 ABI 一致的 ZIP。

Manager 测试 APK 与发行 APK 均使用[生产签名](../../xtask/README.md#android-signing)。缺少签名材料时，可用 cargo-ndk 编译 Manager 原生库。

### Apple

在 macOS 上安装 Xcode，用 `xcode-select` 选中并接受许可。最低部署版本为 macOS 13、iOS 16。macOS 安装 `x86_64-apple-darwin` 或 `aarch64-apple-darwin`，iOS 实机安装 `aarch64-apple-ios`，模拟器安装 `aarch64-apple-ios-sim` 或 `x86_64-apple-ios`。

在 Linux 上交叉构建 macOS 桌面 Manager 需要带 Buildx 的 Docker、cross 0.2.5、apple-codesign 0.29.0（`rcodesign`）。在安装了 [Xcode](https://developer.apple.com/download/all/) 的 macOS 上，用 `xcrun --sdk macosx --show-sdk-path` 找到 SDK，再私下传输。`SHINKI_APPLE_SDK_DIR` 指向解压后含 `SDKSettings.json`、`System/` 和 `usr/` 的目录。按目标生成私有镜像，不公开 SDK 或含 SDK 的镜像。iOS 包须在 macOS 上用 Xcode 制作。

固定版本的 [Buildx v0.38.1 Linux x86_64 二进制](https://github.com/docker/buildx/releases/download/v0.38.1/buildx-v0.38.1.linux-amd64) 的 SHA-256 是 `e25d5cd675092bb5d1d03632fdc46cdf3fede7b514dc5f023a105e00d3ce5ad4`。核对下载后，可将它放到私有 Docker 配置的 `$DOCKER_CONFIG/cli-plugins/docker-buildx` 并赋予执行权限，无需 sudo。用 `docker buildx version` 检查；创建镜像前在 `/` 留出至少 8 GiB。

```sh
cargo xtask apple-image --target aarch64-apple-darwin
cross build --locked --release --target aarch64-apple-darwin -p shinki-emu-manager
```

#### iOS 基础包与核心装配

真机选 `aarch64-apple-ios`，模拟器选 `aarch64-apple-ios-sim` 或 `x86_64-apple-ios`。`cargo xtask package` 默认采用 `--bundled-cores none`，生成签名的 0 核心基础包；Manager 只加载应用包内签名凭据列出的 ABI v3 Framework，不在运行时下载 iOS 核心。

先按上文安装 `cargo-about`。真机和模拟器基础包都对应用做 ad hoc 签名，打包不读取 Apple 签名凭据，也不内置描述文件：

```sh
target=aarch64-apple-ios
version=0.1.0-qa.1
cargo xtask package \
  --target "$target" --manager --version "$version" --out ".work/ios-base-$target"
```

模拟器产出 `ShinkiEMU-simulator-test.app`；真机产出 `*-device-sideload.ipa`，含 `Payload/ShinkiEMU.app`。需要装配核心时，构建 `shinki-pack` 并将目标架构对应的 v2 核心 ZIP（清单见 [`build/cores.toml`](../../build/cores.toml) 中标记 `ios_framework = true` 的条目）装入基础 IPA，或使用 `.github/workflows/assemble-mobile.yml` 云端装配（详见[移动端游玩与装配指南](mobile-guide.md)）：

```sh
cargo build --locked --release -p shinki-emu-pack
./target/release/shinki-pack assemble \
  --base ".work/ios-base-$target/ShinkiEMU-${version}-ios-aarch64-device-sideload.ipa" \
  --core rfvp-aarch64-apple-ios.zip \
  --codesign-identity - \
  --out ".work/ShinkiEMU-${version}-ios-assembled.ipa"
./target/release/shinki-pack verify ".work/ShinkiEMU-${version}-ios-assembled.ipa"
```

侧载前请使用自己的签名身份和匹配的描述文件重签应用及所有内置 Framework。`ios.json` 中的哈希对应交付原件，请在重签前验证原始 IPA。

验收时，先确认打开 Manager 或扫描游戏不会加载核心。再用各核心已有的可玩样本验证 ABI v3 和首帧，在同一进程内关闭并重开游戏。查看日志中是否有 dyld 错误或 Objective-C 类名冲突。

### OpenHarmony Manager

使用 DevEco Studio 自带的 OpenHarmony Native SDK 5.0.5（API 17）。安装 Rust 目标 `aarch64-unknown-linux-ohos`，将 `OHOS_SDK_NATIVE` 指向 `sdk/default/openharmony/native`。打包 HAP 时，将 `SHINKI_EMU_OHOS_SIGNING_DIR` 设为仓库外的目录。打包工具会配置 SDK 链接器，默认以 `--bundled-cores none` 生成用 SDK 测试 PKI 签名的 0 核心基础 HAP。尚未验证在零售设备上的安装或真机启动。

自 Manager `0.4.0` 起，OpenHarmony 宿主接入了 **`wgpu 30.0.1`**（EGL/GLES）与 **`FemtoVGWGPURenderer`** 硬件加速，GPU 初始化或渲染异常时自动回退到软件渲染器。如需强制软件渲染进行调试或排查驱动问题，可设置环境变量 `SHINKI_EMU_OHOS_SOFTWARE=1`（或在设置页切换为软件渲染）。

#### HAP 核心清单与真机验收

[`build/cores.toml`](../../build/cores.toml) 中当前共有 4 个支持 `ohos_hap` 的核心：

- `shinki.emu.musica`（`libshinki_emu_core_musica.so`）
- `shinki.emu.cmvs`（`libshinki_emu_core_cmvs.so`，限定 `arm64-v8a`）
- `shinki.emu.adv32`（`libshinki_emu_core_adv32.so`，限定 `arm64-v8a`）
- `shinki.emu.lucifen`（`libshinki_emu_core_lucifen.so`，限定 `arm64-v8a`）

Manager 按包内签名凭据从系统安装的同目录或同一 HAP 解析 ABI v3 核心；可写资源不能指定可执行路径。[OpenHarmony musl 加载器](https://github.com/openharmony/third_party_musl/blob/OpenHarmony-5.0.0-Release/ldso/linux/dynlink.c)要求直接加载的 HAP 成员不压缩、按页对齐；应用链接器命名空间按 `DT_NEEDED` 解析共享依赖。

装配和打包时核对签名证书、签名配置、版本、源码提交、ABI、ELF 入口及全部随包库和资源的哈希。同名且内容一致的共享依赖只打包一次，同名但内容不同则拒绝装配。`ohos.json` 和发布记录通过 `bundled_cores` 数组记载各核心的来源，通过 `native_libraries` 列出 Manager、核心和共享依赖的路径及 SHA-256，并记录签名 HAP 的哈希。

用专用的 ARM64、API 12 或更新版本设备，确认 Vulkan/GLES、音频输出和开发者调试可用，且设备已信任 SDK 测试 PKI。若设备拒绝测试签名，停止安装，不要修改设备信任设置。将 SDK 的 `hdc` 加入 `PATH` 后，先构建 0 核心基础 HAP，再用 `shinki-pack assemble` 装配所需核心（传入 `--ohos-*` 签名参数，详见[CLI 与环境变量参考](cli-reference.md)）或使用 `.github/workflows/assemble-mobile.yml`：

```powershell
$version = '0.1.0-qa.1'
cargo xtask package --target aarch64-unknown-linux-ohos --manager --version $version --out .work/ohos-base-qa
```

完成基础构建与核心装配后连接测试机，从 `hdc list targets` 找到设备标识并设为 `$device`：

```powershell
$hap = ".work/ShinkiEMU-${version}-ohos-arm64-v8a-assembled.hap"
hdc -t $device install $hap
```

确认 `hdc` 报告安装成功，再以调试模式启动：

```powershell
hdc -t $device shell aa start -D -a EntryAbility -b org.shinkirou.shinkiemu
```

以下以 Musica 核心为例说明真机验收步骤（其他已装配的 OHOS 核心遵循相同的延迟加载与出帧验证逻辑）：

1. 启动时附加 DevEco 原生调试器。先在恢复进程前运行一次 LLDB 的 `image list -f`，再打开核心列表、扫描合法持有的 Musica 游戏后运行一次。两次都不应出现 `libshinki_emu_core_musica.so`，`filesDir/ShinkiEMU/diagnostics` 中本次运行的日志也不应有 `shinki.emu.ohos.core_open`。
2. 如需手动选择 Musica，不要先打开核心设置。用原版 PAZ/SC 文件和有效的私有 `key.toml` 启动游戏。应先出现一次 `shinki.emu.ohos.core_open`，再出现 `shinki.emu.ohos.core_abi_ready`，标明从安装路径加载 `shinki.emu.musica`、ABI 3。此时 `image list -f` 应列出该库。
3. 推进到可辨认的游戏画面，确认听到音乐或语音，并对照 `shinki.emu.ohos.audio_started`。在同一 Manager 进程内关闭并重开游戏，确认恢复播放且未再次加载模块。记录设备、系统版本和结果，不分享密钥或游戏数据。

#### x86_64 模拟器本地验收

在专用 HarmonyOS x86_64 模拟器上测试时，使用本地的 `x86_64-unknown-linux-ohos` Manager 目标构建 0 核心基础 HAP，再装配同架构的 Musica 核心包（`cmvs`、`adv32`、`lucifen` 在清单中限定 `arm64-v8a`）。该目标不进入托管 CI、公开发布或公开核心目录，HAP 和 `ohos.json` 只在内部保存。

使用带 x86_64 sysroot 库和 `libc++_shared.so` 的 DevEco OpenHarmony API 26 Native SDK。按上文配置 `OHOS_SDK_NATIVE`、私有签名目录和 `cargo-about`。

在 x64 Visual Studio 开发者终端中，从已提交的工作树运行：

```powershell
rustup target add --toolchain stable x86_64-unknown-linux-ohos
cargo xtask package --target x86_64-unknown-linux-ohos --manager --version 0.1.0-qa.1 --out .work/ohos-x64-qa
```

生成的 HAP 文件名包含 `ohos-x86_64-local-qa`。安装前须获准新建独立的 API 26 模拟器实例，确认它有单独的可写数据目录，来宾 ABI 为 x86_64，已信任 SDK 测试 PKI，且调试、图形驱动和音频可用。安装时指定该实例的 `hdc` 标识；签名被拒就停止。镜像名称里的 `x86` 不能证明来宾 ABI，API 26 工具链能识别目标也不能证明 API 17 镜像可用。打包成功或 Manager 界面能打开，都不能代替游戏画面和音频验收。

## 构建、检查与测试

在 Manager 仓库根目录构建 `shinki-emu-manager` 与移动端装配工具 `shinki-pack`：

```sh
cargo build --locked --release -p shinki-emu-manager
cargo build --locked --release -p shinki-emu-pack
cargo check --locked -p shinki-emu-manager
cargo test --locked -p xtask
```

要指定原生目标，传入 `--target <triple>`。宿主测试直接选实现相应行为的 crate。本地构建通过 Cargo feature 选择变体，例如给 Manager 加 `--features no-core-download`。可用 `SHINKI_EMU_PRODUCT_VERSION` 指定 Manager 的产品版本，未指定时使用 Manager 的包版本。

只构建 Android 宿主库时，用 cargo-ndk 指定 API 28。以下以 ARM64 为例：

```sh
cargo ndk -t arm64-v8a -P 28 build --locked --release -p shinki-emu-manager --lib
```

桌面端和 Android 可导入与当前进程目标一致的 v2 核心 ZIP。包内清单声明可用实现和 Android context 要求，本地导入和第三方分发均不需要修改 Manager 的核心清单。iOS 和 OHOS 只加载签名应用包内凭据列出的核心，支持 0 核心空基础包与 `shinki-pack` 装配后的多核心包。[`build/cores.toml`](../../build/cores.toml) 记录官方构建目标，不参与运行时准入。能构建不等于游戏已验证可玩。

桌面端出帧验收可从对应核心仓库取得目标平台 ZIP，设置 `CORE_ZIP` 与 `GAME_DIR` 后运行无窗口验收工具：

```sh
cargo run --locked --release -p shinki-emu-headless -- \
  run --core "$CORE_ZIP" --game-dir "$GAME_DIR" --frames 60 --output .work/acceptance
```

校验或生成元数据快照时，使用 `cargo xtask metadata` 子命令：

```sh
cargo xtask metadata validate
cargo xtask metadata build --out .work/metadata-snapshot
cargo xtask metadata build-runtime --out .work/metadata-runtime
```

其中 `build` 生成完整快照，`build-runtime` 仅生成不含旧版 v1 核心包的 v2 运行时数据流。详细规则见[元数据](metadata.md)。

### 编译进程序的商店插件

Manager 默认启用 `store-steam`、`store-dlsite` 和 `store-dmm`。只启用 Steam 时，给 Cargo 传 `--no-default-features --features store-steam`。要接入新商店，添加实现 `shinki-emu-store` trait 的 crate，接上可选依赖和 feature，再到 `manager_app/store.rs` 注册。商店插件返回不透明的计划、不含凭据的固定错误和账号拥有的作品。临时文件写进传入的 `.shinki/store/<provider>/` 目录，凭据通过 `SecretStore` 保存。

## 构建核心与更新来源

自研核心分别维护在 [Musica](https://github.com/Project-Shinkirou/shinki-emu-musica)、[CMVS](https://github.com/Project-Shinkirou/shinki-emu-cmvs)、[ADV32](https://github.com/Project-Shinkirou/shinki-emu-adv32) 和 [Lucifen](https://github.com/Project-Shinkirou/shinki-emu-lucifen) 仓库。第三方核心使用 [`build/core-producers.toml`](../../build/core-producers.toml) 指定的组织 fork。例如，在 Musica 的工作副本中运行：

```sh
cargo build --locked --release -p shinki-emu-core-shinki-emu-musica
cargo test --locked -p shinki-emu-musica --lib
```

适配器、CoreKit 固定提交、原生依赖、许可和 `Cargo.lock` 均由核心仓库维护。发布前须确保构建所用提交公开可取。独立核心不需要改 Manager；维护官方构建矩阵或移动端宿主输入时，才更新 [`build/cores.toml`](../../build/cores.toml) 或 [`build/core-producers.toml`](../../build/core-producers.toml)。

### 本地调试上游或核心 Fork

在所属核心仓库的本地工作副本中完成改动与构建。测试独立核心包时，可将产出的 v2 ZIP 直接导入本地 Manager，或交给[无窗口运行器](headless.md#构建与核心验收)做自动出帧检查。测试 iOS 或 OpenHarmony 移动端组合时，先用 `cargo xtask package`（默认 `--bundled-cores none`）生成 0 核心基础包，再用本机构建的 `shinki-pack`（`cargo build --locked --release -p shinki-emu-pack`）装配目标核心 ZIP 并执行 `shinki-pack verify`，使用与正式装配一致的清单和哈希核验流程。

## 矩阵与 CI

```sh
cargo xtask matrix
cargo xtask matrix --json --ci --since origin/main
cargo xtask ci --target x86_64-pc-windows-msvc --component manager --report .work/reports/manager-windows.json
```

`matrix` 展示 Manager 与核心的目标支持情况和阻塞原因。`matrix --json` 和 `ci` 只处理 Manager 行。ARM64 行负责通用 APK 时，`--ci` 会去掉重复的 Android x86_64 行；`--since` 只保留受改动影响的行。缺少经审查的移动端输入时，CI 只编译 Manager，不产出可安装的签名包。OpenHarmony 在装有 DevEco 的本地机器或发行工作流中处理。核心 CI 在各自的仓库运行。

## 应用图标

**应用图标**：Windows、macOS、iOS、Android 和 Linux 安装包使用 `Assets/Branding/shinkiemu-icon.svg`。Android 自适应图标的前景和背景分开绘制，OpenHarmony 仍使用独立的图标资源。详见[品牌规范](../../Assets/Branding/BRANDING.md)。

## 打包与发布

打包命令、签名、两阶段移动端装配、外部核心版本和发布条件见维护手册的[打包与发布](release-runbook.md#打包与发布)。
