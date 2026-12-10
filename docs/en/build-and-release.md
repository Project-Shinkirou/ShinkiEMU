---
title: Build from Source
description: Local Manager builds, independent core producers and the supported build matrix.
---

# Build from Source

Build Manager and its tools with Cargo from the ShinkiEMU repository root. Each native core builds and produces packages in its own repository under the [CoreKit producer contract](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/tools/core-ci). See the [Release & Maintainer Runbook](release-runbook.md) for packaging, publication and historical releases, and [Headless execution](headless.md) for frame acceptance, replay and UI screenshots.

## Game-local on-disk layout

ShinkiEMU writes its own files inside game directories under `<game>/.shinki/`. Use `musica/saves/` for Musica, `patch/` for downloaded patch artifacts, `staging/` for transactions, `backup/<id>/` for original files and their manifest, and `patch-result.json` for the in-place patch result. Validate paths and resolve directories without following links. Third-party cores retain their upstream storage contracts.

## Inputs and prerequisites

[`Cargo.toml`](../../Cargo.toml) and [`Cargo.lock`](../../Cargo.lock) resolve Manager's dependencies, including the public [CoreKit](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) ABI and SDK. Core runtimes are outside the Manager workspace. See [native inputs](../../build/dependencies.toml), [core inventory](../../build/cores.toml), [reviewed producer identities](../../build/core-producers.toml) and [target definitions](../../build/targets.toml).

Clone with `git clone https://github.com/Project-Shinkirou/ShinkiEMU`. Install Git and rustup; [`rust-toolchain.toml`](../../rust-toolchain.toml) selects the toolchain. Add the Rust target and install the native compiler, CMake, Ninja and SDK needed for your target.

Install Git LFS and run `git lfs pull --include='Assets/Fonts/*.ttf'` from the repository root before building Manager. This fetches the bundled Chinese and Japanese fallback fonts.

Native build scripts bootstrap the pinned vcpkg checkout under `.work/vcpkg`, install per manifest and triplet under `.work/vcpkg-installs/<triplet>-<key>/installed/`, and cache downloads and binaries under `.work/vcpkg-downloads/` and `.work/vcpkg-binary-cache/`. Set `SHINKI_EMU_VCPKG_ROOT` to use a shared checkout at the pinned revision. Install host system packages and SDKs separately. Install any core-specific build tools in the producer checkout.

Install the pinned host license tool before packaging, running `ci`, or preparing a release:

```sh
cargo install cargo-about --version 0.9.3 --locked --features cli --bin cargo-about
```

### Windows x64

Run Cargo and packaging in an x64 Visual Studio developer shell (`vcvars64.bat`, or `Launch-VsDevShell.ps1 -Arch amd64` in PowerShell). Install the Visual Studio C++ tools, CMake, Ninja and NASM. The packager gets MSVC redistributables such as `VCRUNTIME140.dll` from `%VCToolsRedistDir%\x64`.

`Assets/Effects/dxc.lock.json` records exact ZIP member names, not filesystem paths. The pinned DXC archive uses backslashes in its raw member names; ZIP listing tools may display them as forward slashes.

Windows reuses loaded DLLs by basename, so Impacto and KiriKiri producers must keep their `fmt.dll` ABI compatible; see [#37](https://github.com/Project-Shinkirou/ShinkiEMU/issues/37).

### Linux desktop

On Ubuntu 24.04, install the packages used by the Manager desktop build:

```sh
sudo apt-get install -y --no-install-recommends build-essential cmake ninja-build pkg-config nasm yasm patchelf autoconf automake libtool libltdl-dev autoconf-archive python3-jinja2 python3-venv libxtst-dev libxxf86vm-dev libxinerama-dev bison flex gperf libssl-dev libasound2-dev libudev-dev libx11-dev libx11-xcb-dev libxcb1-dev libxrandr-dev libxi-dev libxcursor-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libfontconfig1-dev libegl1-mesa-dev libgl1-mesa-dev libvulkan-dev mesa-vulkan-drivers xvfb xauth unzip jq
```

RFVP discovers GStreamer and GLib through `pkg-config`; its core ZIP does not include them. On an Ubuntu runtime system install `libgstreamer1.0-0 libgstreamer-plugins-base1.0-0 libglib2.0-0t64 gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-libav` (use `libglib2.0-0` on releases before the t64 transition).

The Linux release ships as an x86_64 AppImage. Make the downloaded file executable and launch it on X11 or Wayland with a graphics driver. On systems without usable FUSE, set `APPIMAGE_EXTRACT_AND_RUN=1` when launching it. For a local staging directory made with `cargo xtask package`, run `./shinki-emu-manager` from that directory. The package uses the distribution's glibc, libstdc++, fontconfig, udev and ALSA libraries, plus GTK 3 and WebKitGTK 4.1 at launch (`libwebkit2gtk-4.1-0` on Ubuntu pulls in GTK 3). Impacto also needs `libdrm2`. KiriKiri2 uses system OpenGL, X11, OpenMP, Pango and GTK (`libgl1 libglx0 libopengl0 libx11-6 libgomp1 libpangocairo-1.0-0 libpangoft2-1.0-0 libgtk-3-0t64` on Ubuntu 24.04).

### Android

Install cargo-ndk 4.1.2 and both Rust targets for the universal Manager APK. Set `ANDROID_HOME` to the SDK directory and `ANDROID_NDK_HOME` to its `ndk/30.0.16248370` directory. APK packaging needs JDK 27 (`JAVA_HOME` and its `bin` on `PATH`), SDK platform 37.2 and build-tools 37.0.0. The project supplies the Gradle wrapper.

The [Gradle 9.8.2 compatibility matrix](https://docs.gradle.org/9.8.2/userguide/compatibility.html#java_runtime) confirms JDK 27 can run the wrapper. [Android Gradle Plugin 9.4](https://developer.android.com/build/releases/agp-9-4-0-release-notes) requires at least JDK 17; this project uses AGP 9.4.1 and still targets JVM 17 for Java and Kotlin bytecode.

```sh
cargo install cargo-ndk --locked --version 4.1.2
rustup target add aarch64-linux-android x86_64-linux-android
sdkmanager --sdk_root="$ANDROID_HOME" --channel=0 "platforms;android-37.2" "build-tools;37.0.0" "ndk;30.0.16248370"
```

For Android `xtask package`, Cargo uses the NDK's CMake toolchain with the same ABI and API 28 as cargo-ndk. This also covers dependencies such as shaderc that invoke CMake from a Cargo build script.

To package the universal APK, stage the two reviewed KiriKiri Java hosts and set `SHINKI_EMU_CORE_INPUTS` and `SHINKI_EMU_CORE_INPUT_LOCK` as described in the [release runbook](release-runbook.md#package-and-release). APK packaging consumes these host files without building either native core.

Test and public Manager APKs require [production signing](../../xtask/README.md#android-signing). Without signing credentials, build the native Manager library with cargo-ndk.

Android core ZIPs are built separately for each ABI in the owning repository. For example, [Impacto](https://github.com/Project-Shinkirou/impacto) produces a ZIP with its native library, dependencies, notices and `Resources/` for each supported ABI. [Ren’Py](https://github.com/Project-Shinkirou/renpy) also supplies its matching runtime tree; see [Ren’Py](cores/renpy.md) for the runtime and redistribution requirements.

### Apple

For native builds, install Xcode, select it with `xcode-select` and accept its license. Deployment minimums are macOS 13 and iOS 16. Install the relevant Rust target: `x86_64-apple-darwin` or `aarch64-apple-darwin` for macOS, `aarch64-apple-ios` for iOS devices, and `aarch64-apple-ios-sim` or `x86_64-apple-ios` for simulators.

On Linux, Apple cross-images support desktop macOS builds only. Package iOS on macOS with native Xcode.

For a Linux-hosted macOS build, install Docker with Buildx, cross 0.2.5 and apple-codesign 0.29.0 (`rcodesign`). Locate the `macosx` SDK from [Xcode](https://developer.apple.com/download/all/) using `xcrun --sdk macosx --show-sdk-path` on macOS and transfer it privately. Point `SHINKI_APPLE_SDK_DIR` to the extracted SDK directory containing `SDKSettings.json`, `System/` and `usr/`. Keep SDKs and SDK images private.

On Linux x86_64, the pinned [Buildx v0.38.1 binary](https://github.com/docker/buildx/releases/download/v0.38.1/buildx-v0.38.1.linux-amd64) has SHA-256 `e25d5cd675092bb5d1d03632fdc46cdf3fede7b514dc5f023a105e00d3ce5ad4`. Verify the download, then install it as the executable `$DOCKER_CONFIG/cli-plugins/docker-buildx` for a private Docker configuration without sudo. Confirm with `docker buildx version`. Leave at least 8 GiB free on `/` to build the image.

```sh
cargo xtask apple-image --target aarch64-apple-darwin
cross build --locked --release --target aarch64-apple-darwin -p shinki-emu-manager
```

#### iOS test distribution

iOS test packaging takes already linked ABI v3 core inputs from the owning repositories. Choose `aarch64-apple-ios` for devices or `aarch64-apple-ios-sim` / `x86_64-apple-ios` for simulators. Manager signs and loads the cores as Frameworks in its app bundle. It does not download iOS cores or fall back to static integrations.

By default the packager uses `ios_framework` in [`build/cores.toml`](../../build/cores.toml). Stage every selected v2 input for the target and set `SHINKI_EMU_CORE_INPUTS` and `SHINKI_EMU_CORE_INPUT_LOCK` as described in the [release runbook](release-runbook.md#package-and-release). `--bundled-cores none` instead creates a signed empty composition. Manager discovers Frameworks from the receipt in the signed app.

Install `cargo-about` as above. Both device and simulator packages use ad hoc signatures for the app and every Framework. Packaging does not read Apple signing credentials or include a provisioning profile.

```sh
target=aarch64-apple-ios-sim
version=0.1.0-qa.1
cargo xtask package \
  --target "$target" --manager --version "$version" --out ".work/ios-test-$target"
```

The simulator output is `ShinkiEMU-simulator-test.app`; the device output is a `*-device-sideload.ipa` containing `Payload/ShinkiEMU.app`. Re-sign the app and all embedded Frameworks with your own signing identity and matching provisioning profile before sideloading on a device. Check the original archive hash before re-signing: `ios.json` records the delivered images, and signing changes their bytes.

For runtime acceptance, verify that opening Manager and scanning games do not load core code. For each core, open a known game, confirm ABI v3 selection and a first frame, then close and reopen in the same process. Check for dyld errors or duplicate Objective-C classes.

### OpenHarmony Manager

Use DevEco Studio and its OpenHarmony native SDK 5.0.5 (API 17). Install the `aarch64-unknown-linux-ohos` Rust target and set `OHOS_SDK_NATIVE` to `sdk/default/openharmony/native`. Set `SHINKI_EMU_OHOS_SIGNING_DIR` to a directory outside the checkout and stage the already linked producer inputs for the HAP architecture using the [reviewed input lock](release-runbook.md#package-and-release). The packager configures the SDK linker for Manager and signs the HAP with the SDK's test PKI. The HAP is experimental; retail installation and on-device launch are unverified.

#### HAP core roster and Musica device acceptance

For configured builds, `ohos_hap` in [`build/cores.toml`](../../build/cores.toml) specifies a native basename and can limit the selection to `arm64-v8a` or `x86_64`. `--bundled-cores none` creates a signed HAP without cores. Manager resolves receipt-listed images beside the OS-installed Manager library or in the same signed HAP. Extracted resources cannot supply executable paths. The [OpenHarmony musl loader](https://github.com/openharmony/third_party_musl/blob/OpenHarmony-5.0.0-Release/ldso/linux/dynlink.c) requires directly loaded HAP entries to be uncompressed and page-aligned. It resolves `DT_NEEDED` in the app linker namespace without preloading dependencies in Manager.

Packaging verifies the selected signing certificate and profile, bundle version, source provenance, ABI, ELF entry points and hashes for every staged library and resource. Shared native dependencies with the same basename and bytes are packaged once; conflicting files are rejected. The signed `bundled/ohos.json` and release record distinguish the Manager commit from each producer commit. The `bundled_cores` array records core provenance, and `native_libraries` maps archive paths to SHA-256 digests, including Manager and shared dependencies. The HAP hash binds these records to the signed archive.

Use a dedicated ARM64 device on API 12 or later with Vulkan, audio output, developer debugging enabled and existing trust for the SDK test PKI. If installation rejects the test signature, stop there; do not change device trust. With the SDK’s `hdc` on `PATH`, build the HAP in PowerShell:

```powershell
$version = '0.1.0-qa.1'
cargo xtask package --target aarch64-unknown-linux-ohos --manager --version $version --out .work/ohos-musica-qa
```

After packaging succeeds, connect the test device, select its key from `hdc list targets`, and set `$device` to that key:

```powershell
$hap = ".work/ohos-musica-qa/ShinkiEMU-${version}-ohos-arm64-v8a-debug-test-signed.hap"
hdc -t $device install $hap
```

After `hdc` reports a successful install, start the app in debug mode:

```powershell
hdc -t $device shell aa start -D -a EntryAbility -b org.shinkirou.shinkiemu
```

1. Attach the DevEco native debugger at startup. Run LLDB `image list -f` before resuming and again after opening the core list and scanning a lawful Musica game. Neither list should show `libshinki_emu_core_musica.so`. Check `filesDir/ShinkiEMU/diagnostics` for the current run: there should be no `shinki.emu.ohos.core_open` yet.
2. If needed, select Musica without opening core settings. Press **Play** with the original PAZ/SC files and a valid private `key.toml`. Expect one `shinki.emu.ohos.core_open`, then `shinki.emu.ohos.core_abi_ready` for `shinki.emu.musica`, ABI 3, from the installed path. `image list -f` should now include the library.
3. Advance past boot to a recognizable frame and listen for music or voice; compare this with `shinki.emu.ohos.audio_started`. Close and reopen the game in the same Manager process. Playback should restart without another module load. Report the device, OS build and result without sharing keys or game data.

#### Private x86_64 simulator QA

Use the local `x86_64-unknown-linux-ohos` Manager row for a dedicated HarmonyOS x86_64 simulator. It uses the same bundled Musica path as ARM64. Keep the HAP and `ohos.json` receipt private: this row is excluded from hosted CI, releases and the public core catalog.

Use DevEco's API 26 OpenHarmony native SDK with x86_64 sysroot libraries and `libc++_shared.so`. Set `OHOS_SDK_NATIVE` and the private signing directory as above, and install `cargo-about`.

Use the linked x86_64 producer inputs and their reviewed receipt hashes; the ARM64 inputs cannot be reused for this row.

From a committed checkout and an x64 Visual Studio developer shell:

```powershell
rustup target add --toolchain stable x86_64-unknown-linux-ohos
cargo xtask package --target x86_64-unknown-linux-ohos --manager --version 0.1.0-qa.1 --out .work/ohos-x64-qa
```

The HAP name includes `ohos-x86_64-local-qa`. Before installation, confirm that a newly created, approved API 26 simulator has separate writable data, reports an x86_64 guest ABI, already trusts the SDK test PKI, and has debugging, a usable Vulkan adapter and audio. Use its exact `hdc` identifier; stop on signature rejection. An image labelled `x86` does not establish the guest ABI, and API 26 toolchain support does not validate an API 17 image. Successful packaging or a visible Manager UI is not evidence of gameplay.

## Build, check and test

Build, check or test the Manager packages from this repository. Build and test native cores in their owning checkouts using the targets and commands defined by each producer.

```sh
cargo build --locked --release -p shinki-emu-manager
cargo check --locked -p shinki-emu-manager
cargo test --locked -p xtask
```

Use `--target <triple>` for a specific native target, and run host tests against the crate that owns the behavior. Cargo features control local build variants, for example `--features no-core-download` for Manager. `SHINKI_EMU_PRODUCT_VERSION` optionally sets the Manager build's product version; a local build without a version override uses the Manager package version.

For Android, use cargo-ndk with API 28. For example, build the ARM64 Manager library without assembling an APK:

```sh
cargo ndk -t arm64-v8a -P 28 build --locked --release -p shinki-emu-manager --lib
```

Desktop and Android Manager accept standalone v2 core ZIPs for the exact process target. The package declares its implementations and Android context requirement; neither local import nor third-party distribution requires a Manager core entry. iOS and OHOS load only the cores described by the signed bundle receipt, including an explicitly empty bundle. [`build/cores.toml`](../../build/cores.toml) records official build targets, not runtime admission. Build support is not a gameplay compatibility result.

For a desktop frame check, obtain the matching core ZIP from its producer and set `CORE_ZIP` and `GAME_DIR` to the paths of the ZIP and a known game:

```sh
cargo run --locked --release -p shinki-emu-headless -- \
  run --core "$CORE_ZIP" --game-dir "$GAME_DIR" --frames 60 --output .work/acceptance
```

### Compile-in stores

Manager enables `store-steam`, `store-dlsite` and `store-dmm` by default. For Steam only, pass `--no-default-features --features store-steam` to Cargo. Add a provider crate implementing the `shinki-emu-store` traits, wire its optional dependency and feature, and register it in `manager_app/store.rs`. Providers return opaque plans, fixed secret-free errors and owned titles. Put temporary files in the supplied `.shinki/store/<provider>/` directory, and store credentials through `SecretStore`.

## Add or update a core pin

1. Build and test the ABI v3 adapter in its owning repository. Each owner maintains its target matrix, build options and exact provenance. Use the [CoreKit producer contract](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/tools/core-ci) to stage a standalone package or linked mobile input for the selected target.
2. Standalone cores need no Manager change. Update [`build/cores.toml`](../../build/cores.toml) for the official build matrix and [`build/core-producers.toml`](../../build/core-producers.toml) for reviewed source pins when maintaining official builds or signed mobile inputs. These entries do not add Cargo dependencies.
3. Review the actual package or linked input and its provenance. Before publication, make the exact producer source publicly reachable as required and follow the [release runbook](release-runbook.md#package-and-release) to publish and update the catalog.

### Work on a fork locally

Build changes in a local checkout of the owning repository. Test a standalone package by importing its ZIP into Manager or passing it to the [headless runner](headless.md#core-acceptance-and-captures). For mobile composition, test reviewed producer outputs for the exact target using the same receipt and source checks as release packaging.

## Matrix and CI

```sh
cargo xtask matrix
cargo xtask matrix --json --ci --since origin/main
cargo xtask ci --target x86_64-pc-windows-msvc --component manager --report .work/reports/manager-windows.json
```

`matrix` displays support and block reasons for all declared components; `matrix --json` schedules Manager only. `--ci` omits the duplicate Android x86_64 Manager row when ARM64 drives the universal APK build. `--since` filters the CI rows by affected build inputs. `ci` reports the selected Manager row's build or package result; mobile CI without reviewed inputs compiles Manager without assembling the app. OpenHarmony is a local DevEco row.

## Application icons

**Canonical application icon**: Windows, macOS, iOS, Android, and Linux packages use `Assets/Branding/shinkiemu-icon.svg`. Android draws only the adaptive foreground over a separate indigo background. OpenHarmony keeps its own application resources. See [Brand Kit](../../Assets/Branding/BRANDING.md).

## Package and release

See [Package and release](release-runbook.md#package-and-release) for package commands, signing, external core versions and release gates.
