---
title: Build from Source
description: Local Cargo builds, pinned native dependencies, two-stage mobile assembly, and the supported build matrix.
---

# Build from Source

The ShinkiEMU repository builds Manager and its companion tools (`shinki-emu-headless`, `shinki-emu-pack`) with Cargo. Each native core builds, tests, and packages independently in its own repository under the [CoreKit producer contract](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/tools/core-ci). Use `cargo xtask` to inspect the target matrix, validate metadata, and run Manager CI. See the [Release & Maintainer Runbook](release-runbook.md) for packaging, releases, and historical deliveries, [Headless execution](headless.md) for frame acceptance, replay, and UI screenshots, and the [CLI & Environment Reference](cli-reference.md) for command-line flags and environment variables.

## Game-local on-disk layout

Files written by ShinkiEMU inside game directories live under `<game>/.shinki/`. Musica saves use `musica/saves/`, downloaded patches use `patch/`, transactional staging uses `staging/`, original backups and manifests use `backup/<id>/`, and in-place patch results write to `patch-result.json`. Writes validate paths and never follow directory symlinks. Third-party cores retain their upstream storage conventions.

## Inputs and prerequisites

Manager's [`Cargo.toml`](../../Cargo.toml) and [`Cargo.lock`](../../Cargo.lock) pin the ABI, SDK, and shared libraries to a single commit of the public [ShinkiEMU CoreKit](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit). Manager's Cargo workspace excludes core runtimes. [`build/cores.toml`](../../build/cores.toml) tracks target support and loading strategy, and [`build/core-producers.toml`](../../build/core-producers.toml) records organization fork URLs and reviewed commits. See also [Manager dependencies](../../build/dependencies.toml) and [target definitions](../../build/targets.toml).

Clone with `git clone https://github.com/Project-Shinkirou/ShinkiEMU`. Install Git and rustup; [`rust-toolchain.toml`](../../rust-toolchain.toml) selects Rust `stable`. Install the required Rust targets along with the native compiler, CMake, Ninja, and platform SDKs for your target.

Install Git LFS and run `git lfs pull --include='Assets/Fonts/*.ttf'` from the repository root to fetch Manager's bundled Chinese and Japanese fallback fonts.

CoreKit build scripts bootstrap the pinned vcpkg checkout under `.work/vcpkg`, install per manifest and triplet under `.work/vcpkg-installs/<triplet>-<key>/installed/`, and cache downloads and binaries under `.work/vcpkg-downloads/` and `.work/vcpkg-binary-cache/`. Set `SHINKI_EMU_VCPKG_ROOT` to share a pinned vcpkg checkout. Install host system packages and SDKs separately, and prepare core-specific dependencies according to each core repository's build guide.

Install the pinned host license tool before packaging, running `ci`, or preparing a release:

```sh
cargo install cargo-about --version 0.9.3 --locked --features cli --bin cargo-about
```

### Two-stage mobile packaging and inputs

Starting with Manager `0.4.0`, iOS and OpenHarmony use a **two-stage packaging workflow**:

1. **Stage 1 (0-core base bundle)**: `cargo xtask package` defaults to `--bundled-cores none` on iOS and OpenHarmony targets, producing a base `.ipa` (or simulator `.app`) and `.hap` without embedded native cores. Passing the legacy `--bundled-cores configured` flag on iOS or OHOS fails and directs you to `shinki-pack assemble`.
2. **Stage 2 (on-demand core assembly)**: Use the in-repo `shinki-pack` tool (`cargo build --locked --release -p shinki-emu-pack`) or the manual [`.github/workflows/assemble-mobile.yml`](../../.github/workflows/assemble-mobile.yml) workflow to assemble matching-target v2 core ZIPs published by core repositories into the 0-core base bundle, then re-sign and verify it. See the [Mobile Play & Assembly Guide](mobile-guide.md) and [CLI & Environment Reference](cli-reference.md) for end-to-end steps.

Android universal APK packaging still stages the reviewed KiriKiri Java host inputs in a private environment: point `SHINKI_EMU_CORE_INPUTS` to the input root and `SHINKI_EMU_CORE_INPUT_LOCK` to a separately reviewed lock file (schema `shinki.emu.core-input-lock.v1`, mapping each receipt relative path under `receipts` to its SHA-256). A receipt alone does not grant trust; manage the lock file separately from staged artifacts:

| Platform | Packaging stage & inputs | What Manager / `shinki-pack` verifies |
| --- | --- | --- |
| Android | `xtask package` consumes `android-host/<core>/host.json` | Java, AIDL, JAR, and license files for `kirikiroid2-web` and `krkr2`; verifies repository, `host_commit`, Activity adapter, and per-file hashes before Gradle runs |
| iOS, OpenHarmony | `xtask package --bundled-cores none` produces the base bundle; `shinki-pack assemble` consumes matching-target v2 core ZIPs | Target architecture, ABI v4, `core.json` manifest and per-file SHA-256 digests, signing receipt, and embedded native library integrity |

### Windows x64

Install Visual Studio C++ tools, CMake, Ninja, and NASM. Run Cargo and packaging commands in an x64 Visual Studio developer shell (`vcvars64.bat`, or `Launch-VsDevShell.ps1 -Arch amd64` in PowerShell). Packaging copies redistributable MSVC runtimes such as `VCRUNTIME140.dll` from `%VCToolsRedistDir%\x64`.

`Assets/Effects/dxc.lock.json` records exact raw ZIP entry names rather than filesystem paths. The pinned DXC archive uses backslashes in raw entry names, which some ZIP tools display as forward slashes.

When Impacto and KiriKiri run in the same process on Windows, Windows reuses already loaded DLLs by basename, so both `fmt.dll` builds must stay ABI compatible. Impacto uses fmt 11.2.0 to address [#37](https://github.com/Project-Shinkirou/ShinkiEMU/issues/37).

### Linux desktop

On Ubuntu 24.04, desktop builds require these development packages:

```sh
sudo apt-get install -y --no-install-recommends build-essential cmake ninja-build pkg-config nasm yasm patchelf autoconf automake libtool libltdl-dev autoconf-archive python3-jinja2 python3-venv libxtst-dev libxxf86vm-dev libxinerama-dev bison flex gperf libssl-dev libasound2-dev libudev-dev libx11-dev libx11-xcb-dev libxcb1-dev libxrandr-dev libxi-dev libxcursor-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libfontconfig1-dev libegl1-mesa-dev libgl1-mesa-dev libvulkan-dev libgtk-3-dev libwebkit2gtk-4.1-dev mesa-vulkan-drivers xvfb xauth unzip jq
```

RFVP discovers GStreamer and GLib via `pkg-config` in its own repository; its core ZIP does not bundle them. On Ubuntu runtime systems, install `libgstreamer1.0-0 libgstreamer-plugins-base1.0-0 libglib2.0-0t64 gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-libav` (use `libglib2.0-0` on releases prior to the t64 transition).

Linux x86_64 releases ship as an AppImage. Mark it executable with `chmod +x` and run it on X11 or Wayland with a graphics driver; when FUSE is unavailable, launch with `APPIMAGE_EXTRACT_AND_RUN=1`. From a local `cargo xtask package` staging directory, run `./shinki-emu-manager` directly. Manager links against the distribution's glibc, libstdc++, fontconfig, udev, and ALSA, and requires GTK 3 and WebKitGTK 4.1 at launch (installing `libwebkit2gtk-4.1-0` on Ubuntu pulls in GTK 3). Impacto additionally needs `libdrm2`. KiriKiri2 uses system OpenGL, X11, OpenMP, Pango, and GTK (`libgl1 libglx0 libopengl0 libx11-6 libgomp1 libpangocairo-1.0-0 libpangoft2-1.0-0 libgtk-3-0t64` on Ubuntu 24.04).

### Android

Building the universal Manager APK requires cargo-ndk 4.1.2 and both Rust targets. Point `ANDROID_HOME` to the SDK root and `ANDROID_NDK_HOME` to its `ndk/30.0.16248370` directory. APK packaging requires JDK 27 (set `JAVA_HOME` and add its `bin` to `PATH`), SDK platform 37.2, and build-tools 37.0.0. The repository includes the Gradle wrapper.

The [Gradle 9.8.2 compatibility matrix](https://docs.gradle.org/9.8.2/userguide/compatibility.html#java_runtime) confirms the wrapper runs on JDK 27. [Android Gradle Plugin 9.4](https://developer.android.com/build/releases/agp-9-4-0-release-notes) requires at least JDK 17; this project uses AGP 9.4.1 while targeting JVM 17 bytecode for Java and Kotlin.

```sh
cargo install cargo-ndk --locked --version 4.1.2
rustup target add aarch64-linux-android x86_64-linux-android
sdkmanager --sdk_root="$ANDROID_HOME" --channel=0 "platforms;android-37.2" "build-tools;37.0.0" "ndk;30.0.16248370"
```

`xtask package` passes the NDK CMake toolchain to Cargo using the same ABI and API 28 configuration as cargo-ndk, covering dependencies such as shaderc that invoke CMake from Cargo build scripts.

Before packaging the APK, stage the two KiriKiri host inputs as described in [Two-stage mobile packaging and inputs](#two-stage-mobile-packaging-and-inputs). The APK contains no native cores. [Impacto](https://github.com/Project-Shinkirou/impacto), [Ren’Py](https://github.com/Project-Shinkirou/renpy), and other cores publish separate `aarch64-linux-android` and `x86_64-linux-android` standalone ZIPs from their own repositories; install the ZIP matching your process ABI (see [Ren’Py](cores/renpy.md) for its runtime requirements).

Both test and release Manager APKs use [production signing](../../xtask/README.md#android-signing). Without signing credentials, build the Manager native library with cargo-ndk.

### Apple

On macOS, install Xcode, select it with `xcode-select`, and accept its license. Minimum deployment targets are macOS 13 and iOS 16. Install `x86_64-apple-darwin` or `aarch64-apple-darwin` for macOS, `aarch64-apple-ios` for iOS devices, and `aarch64-apple-ios-sim` or `x86_64-apple-ios` for iOS simulators.

Cross-building desktop macOS Manager on Linux requires Docker with Buildx, cross 0.2.5, and apple-codesign 0.29.0 (`rcodesign`). Locate the `macosx` SDK on a macOS host with [Xcode](https://developer.apple.com/download/all/) via `xcrun --sdk macosx --show-sdk-path`, transfer it privately, and set `SHINKI_APPLE_SDK_DIR` to the extracted directory containing `SDKSettings.json`, `System/`, and `usr/`. Build private per-target images and never publish SDKs or images containing them. Package iOS natively on macOS with Xcode.

The pinned [Buildx v0.38.1 Linux x86_64 binary](https://github.com/docker/buildx/releases/download/v0.38.1/buildx-v0.38.1.linux-amd64) has SHA-256 `e25d5cd675092bb5d1d03632fdc46cdf3fede7b514dc5f023a105e00d3ce5ad4`. After verifying the download, place it at `$DOCKER_CONFIG/cli-plugins/docker-buildx` and mark it executable without sudo. Verify with `docker buildx version` and keep at least 8 GiB free on `/` before building an image.

```sh
cargo xtask apple-image --target aarch64-apple-darwin
cross build --locked --release --target aarch64-apple-darwin -p shinki-emu-manager
```

#### iOS base package and core assembly

Select `aarch64-apple-ios` for physical devices and `aarch64-apple-ios-sim` or `x86_64-apple-ios` for simulators. `cargo xtask package` defaults to `--bundled-cores none` and generates a signed 0-core base package; Manager loads only ABI v4 Frameworks listed in the bundle's signed receipt and never downloads iOS cores at runtime.

Install `cargo-about` first. Both device and simulator base packages are ad hoc signed without reading Apple signing credentials or bundling a provisioning profile:

```sh
target=aarch64-apple-ios
version=0.1.0-qa.1
cargo xtask package \
  --target "$target" --manager --version "$version" --out ".work/ios-base-$target"
```

Simulators output `ShinkiEMU-simulator-test.app`; devices output `*-device-sideload.ipa` containing `Payload/ShinkiEMU.app`. To assemble cores (listed with `ios_framework = true` in [`build/cores.toml`](../../build/cores.toml)), build `shinki-pack` and assemble matching-target v2 core ZIPs into the base IPA, or use cloud assembly via `.github/workflows/assemble-mobile.yml` (see [Mobile Play & Assembly Guide](mobile-guide.md)):

```sh
cargo build --locked --release -p shinki-emu-pack
./target/release/shinki-pack assemble \
  --base ".work/ios-base-$target/ShinkiEMU-${version}-ios-aarch64-device-sideload.ipa" \
  --core rfvp-aarch64-apple-ios.zip \
  --codesign-identity - \
  --out ".work/ShinkiEMU-${version}-ios-assembled.ipa"
./target/release/shinki-pack verify ".work/ShinkiEMU-${version}-ios-assembled.ipa"
```

Re-sign the app and all embedded Frameworks with your own signing identity and matching provisioning profile before sideloading onto a device. `ios.json` records hashes for the delivered archive, so verify the original IPA before re-signing.

For runtime acceptance, confirm that launching Manager and scanning games do not load core code. For each bundled core, open a playable title to verify ABI v4 selection and first-frame rendering, then close and reopen it in the same process. Check logs for dyld errors or duplicate Objective-C class names.

### OpenHarmony Manager

Use DevEco Studio's OpenHarmony Native SDK 5.0.5 (API 17). Install the `aarch64-unknown-linux-ohos` Rust target and point `OHOS_SDK_NATIVE` to `sdk/default/openharmony/native`. Set `SHINKI_EMU_OHOS_SIGNING_DIR` to a directory outside the repository. Packaging configures the SDK linker and defaults to `--bundled-cores none`, generating a 0-core base HAP signed with the SDK test PKI. Retail-device installation and launch remain unverified.

Starting with Manager `0.4.0`, the OpenHarmony host uses **`wgpu 30.0.1`** (EGL/GLES) with **`FemtoVGWGPURenderer`** hardware acceleration and falls back automatically to software rendering on GPU initialization or rendering errors. Set `SHINKI_EMU_OHOS_SOFTWARE=1` (or switch to software rendering in Settings) to force software rendering for debugging or driver triage.

#### HAP core roster and device acceptance

[`build/cores.toml`](../../build/cores.toml) currently declares four cores supporting `ohos_hap`:

- `shinki.emu.musica` (`libshinki_emu_core_musica.so`)
- `shinki.emu.cmvs` (`libshinki_emu_core_cmvs.so`, `arm64-v8a` only)
- `shinki.emu.adv32` (`libshinki_emu_core_adv32.so`, `arm64-v8a` only)
- `shinki.emu.lucifen` (`libshinki_emu_core_lucifen.so`, `arm64-v8a` only)

Manager resolves receipt-listed ABI v4 cores from the OS-installed library directory or the same signed HAP; writable resources cannot supply executable paths. The [OpenHarmony musl loader](https://github.com/openharmony/third_party_musl/blob/OpenHarmony-5.0.0-Release/ldso/linux/dynlink.c) requires directly loaded HAP entries to be uncompressed and page-aligned, resolving `DT_NEEDED` shared dependencies within the app linker namespace.

Assembly and packaging verify the signing certificate and profile, bundle version, source commit, ABI, ELF entry points, and SHA-256 digests of every library and resource. Identical shared dependencies with matching basenames and contents are packaged once; conflicting files with the same basename are rejected. `ohos.json` and release records track each core's provenance in `bundled_cores`, list archive paths and SHA-256 digests for Manager, cores, and shared dependencies in `native_libraries`, and bind them to the signed HAP digest.

Use a dedicated ARM64 device on API 12 or later with Vulkan/GLES, audio output, developer debugging enabled, and existing trust for the SDK test PKI. Stop immediately if the device rejects the test signature—never alter device trust policies. With the SDK's `hdc` on `PATH`, build the 0-core base HAP first, then assemble the desired cores with `shinki-pack assemble` (passing `--ohos-*` signing flags; see [CLI & Environment Reference](cli-reference.md)) or `.github/workflows/assemble-mobile.yml`:

```powershell
$version = '0.1.0-qa.1'
cargo xtask package --target aarch64-unknown-linux-ohos --manager --version $version --out .work/ohos-base-qa
```

After assembly, connect the test device, obtain its identifier from `hdc list targets`, and set `$device`:

```powershell
$hap = ".work/ShinkiEMU-${version}-ohos-arm64-v8a-assembled.hap"
hdc -t $device install $hap
```

Once `hdc` confirms installation, start the app in debug mode:

```powershell
hdc -t $device shell aa start -D -a EntryAbility -b org.shinkirou.shinkiemu
```

The walkthrough below uses Musica as an example (other assembled OHOS cores follow the same lazy-loading and frame verification flow):

1. Attach the DevEco native debugger at startup. Run LLDB `image list -f` before resuming and again after opening the core list and scanning a lawfully owned Musica game. Neither list should show `libshinki_emu_core_musica.so`, and the current run log in `filesDir/ShinkiEMU/diagnostics` should contain no `shinki.emu.ohos.core_open`.
2. If manually selecting Musica, avoid opening core settings first. Launch the game with original PAZ/SC files and a valid private `key.toml`. Expect one `shinki.emu.ohos.core_open` followed by `shinki.emu.ohos.core_abi_ready` confirming `shinki.emu.musica` (ABI 4) loaded from the installed path; `image list -f` should now list the library.
3. Advance to a recognizable game frame, confirm music or voice output against `shinki.emu.ohos.audio_started`, and close and reopen the game within the same Manager process to confirm playback resumes without reloading the module. Record the device, OS build, and results without sharing keys or game data.

#### Private x86_64 simulator QA

For testing on a dedicated HarmonyOS x86_64 simulator, build a 0-core base HAP with the local `x86_64-unknown-linux-ohos` Manager target and assemble the matching-architecture Musica core package (`cmvs`, `adv32`, and `lucifen` are restricted to `arm64-v8a` in the manifest). This target is excluded from hosted CI, public releases, and the public core catalog; keep the HAP and `ohos.json` internal.

Use DevEco's API 26 OpenHarmony Native SDK containing x86_64 sysroot libraries and `libc++_shared.so`, and configure `OHOS_SDK_NATIVE`, the private signing directory, and `cargo-about` as above.

From a clean committed checkout in an x64 Visual Studio developer shell:

```powershell
rustup target add --toolchain stable x86_64-unknown-linux-ohos
cargo xtask package --target x86_64-unknown-linux-ohos --manager --version 0.1.0-qa.1 --out .work/ohos-x64-qa
```

The output HAP name contains `ohos-x86_64-local-qa`. Before installing, confirm approval for a fresh isolated API 26 simulator instance with separate writable storage, an `x86_64` guest ABI, existing SDK test PKI trust, debugging, graphics acceleration, and audio. Target that exact `hdc` identifier and stop on signature rejection. An image named `x86` does not prove guest ABI, nor does API 26 toolchain support validate an API 17 image. Successful packaging or launching the Manager UI does not substitute for gameplay video and audio verification.

## Build, check and test

From the Manager repository root, build `shinki-emu-manager` and the mobile assembly tool `shinki-pack`:

```sh
cargo build --locked --release -p shinki-emu-manager
cargo build --locked --release -p shinki-emu-pack
cargo check --locked -p shinki-emu-manager
cargo test --locked -p xtask
```

Pass `--target <triple>` for a specific native target, and run host tests directly against the crate implementing the behavior. Cargo features control local build variants—for example `--features no-core-download` on Manager. Set `SHINKI_EMU_PRODUCT_VERSION` to override Manager's product version; otherwise the package version is used.

To build only the Android host library without assembling an APK, use cargo-ndk with API 28 (ARM64 example):

```sh
cargo ndk -t arm64-v8a -P 28 build --locked --release -p shinki-emu-manager --lib
```

Desktop and Android Manager accept standalone v2 core ZIPs matching the exact process target. Package manifests declare available implementations and Android context requirements, so neither local import nor third-party distribution requires changing Manager's core inventory. iOS and OHOS load only cores listed in the signed app bundle receipt, supporting both 0-core base bundles and `shinki-pack`-assembled multi-core bundles. [`build/cores.toml`](../../build/cores.toml) records official build targets, not runtime admission. Build support does not imply verified gameplay compatibility.

For desktop frame acceptance, obtain a matching core ZIP from its producer, set `CORE_ZIP` and `GAME_DIR`, and run the headless runner:

```sh
cargo run --locked --release -p shinki-emu-headless -- \
  run --core "$CORE_ZIP" --game-dir "$GAME_DIR" --frames 60 --output .work/acceptance
```

To validate or build metadata snapshots, use `cargo xtask metadata`:

```sh
cargo xtask metadata validate
cargo xtask metadata build --out .work/metadata-snapshot
cargo xtask metadata build-runtime --out .work/metadata-runtime
```

`build` produces the full snapshot, whereas `build-runtime` emits the v2-only runtime feed without legacy v1 core packages. See [Metadata](metadata.md) for schema and snapshot rules.

### Compile-in stores

Manager enables `store-steam`, `store-dlsite`, and `store-dmm` by default. To enable Steam only, pass `--no-default-features --features store-steam` to Cargo. To integrate a new store, add a crate implementing the `shinki-emu-store` traits, wire its optional dependency and Cargo feature, and register it in `manager_app/store.rs`. Store providers return opaque plans, fixed secret-free errors, and owned titles, write temporary files into the provided `.shinki/store/<provider>/` directory, and store credentials via `SecretStore`.

## Building cores and updating pins

First-party cores live in standalone repositories: [Musica](https://github.com/Project-Shinkirou/shinki-emu-musica), [CMVS](https://github.com/Project-Shinkirou/shinki-emu-cmvs), [ADV32](https://github.com/Project-Shinkirou/shinki-emu-adv32), and [Lucifen](https://github.com/Project-Shinkirou/shinki-emu-lucifen). Third-party cores use organization forks pinned in [`build/core-producers.toml`](../../build/core-producers.toml). For example, in a Musica checkout:

```sh
cargo build --locked --release -p shinki-emu-core-shinki-emu-musica
cargo test --locked -p shinki-emu-musica --lib
```

Each core repository owns its adapter, CoreKit commit pin, native dependencies, notices, and `Cargo.lock`. Ensure the exact built commit is publicly reachable before publishing. Standalone cores need no Manager changes; update [`build/cores.toml`](../../build/cores.toml) or [`build/core-producers.toml`](../../build/core-producers.toml) only when maintaining official build matrices or mobile host inputs.

### Working on an upstream or core fork locally

Make and build changes inside a local checkout of the owning core repository. Test standalone core packages by importing the generated v2 ZIP into a local Manager build or passing it to the [headless runner](headless.md#core-acceptance-and-captures). To test an iOS or OpenHarmony bundle locally, build a 0-core base package with `cargo xtask package` (default `--bundled-cores none`), assemble the target core ZIP with locally built `shinki-pack` (`cargo build --locked --release -p shinki-emu-pack`), and run `shinki-pack verify` using the same manifest and hash verification pipeline as official assembly.

## Matrix and CI

```sh
cargo xtask matrix
cargo xtask matrix --json --ci --since origin/main
cargo xtask ci --target x86_64-pc-windows-msvc --component manager --report .work/reports/manager-windows.json
```

`matrix` displays target support and block reasons for Manager and cores; `matrix --json` and `ci` operate on Manager rows only. `--ci` omits the duplicate Android x86_64 row when ARM64 drives the universal APK, and `--since` keeps only rows affected by changed inputs. Without reviewed mobile inputs, CI compiles Manager without assembling installable signed packages. OpenHarmony runs on local DevEco hosts or release workflows. Core CI runs in each core's own repository.

## Application icons

**Canonical application icon**: Windows, macOS, iOS, Android, and Linux packages use `Assets/Branding/shinkiemu-icon.svg`. Android renders the adaptive foreground and background separately; OpenHarmony keeps separate icon resources. See [Brand Kit](../../Assets/Branding/BRANDING.md).

## Package and release

See [Package and release](release-runbook.md#package-and-release) for package commands, signing, two-stage mobile assembly, external core versions, and release gates.
