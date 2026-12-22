---
title: KrKr2
description: Independent native KrKr2 core for mobile Manager, including platform support, format probing, and build prerequisites.
---

# KrKr2

`plugin_id: krkr2` · Engine family: KiriKiri (`krkr`)

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: krkr2` · Display name `KrKr2` · Engine family `krkr` |
| Source & version | Upstream [2468785842/krkr2](https://github.com/2468785842/krkr2/tree/55cd95ed552b53fe9e6748fbe1f32478c3770d76) (`main` @ `55cd95ed`) · [Project-Shinkirou/krkr2](https://github.com/Project-Shinkirou/krkr2/tree/708768390f4505740bc876679869fb84b8b5490f) (`shinki` @ `70876839`, `release_sequence = 6`); pinned revisions in [`build/core-producers.toml`](../../../build/core-producers.toml) and [`build/cores.toml`](../../../build/cores.toml) |
| License | `LicenseRef-KiriKiri2` (original license and scope of changes in the adapter repository's `LICENSE` and `MODIFICATIONS.md`) |
| Desktop | Not currently supported (mobile-only build; use [`kirikiroid2-web`](kirikiroid2-web.md) for KiriKiri on desktop) |
| Android | `aarch64` / `x86_64` (standalone dynamic core ZIP; `android_dynamic`: `minimum_release = 2`, `requires_context = true`; companion Java/JNI host bundled in the Manager APK and verified by `host_commit`) |
| iOS | Bundled with iOS Manager as a signed Framework (`ios_resource_subdir = "cores/krkr2"`; standalone core packages are not supported) |
| OpenHarmony | Not currently supported (built only as an Android standalone core ZIP or iOS signed Framework) |

## Formats and selection

Probing recognizes loose `startup.tjs` at confidence 9400 and `data.xp3` at 9300. The existing [`kirikiroid2-web`](kirikiroid2-web.md) core uses a separate ID and remains preferred at 9500 when both match. On Android devices with both cores installed, select `krkr2` manually in game settings to use this implementation. Probe results identify a format, not game compatibility.

## Native behavior and packaging

The adapter runs this upstream's own modular C++ TJS VM, KAG, renderer, plugins, fonts, and save/preferences paths without forwarding to `kirikiroid2-web`. Original game textures are published through immutable CPU frame leases; pause, resume, and input go to the native owner thread, and cancellation and close wait for its worker threads to exit.

For packaging and delivery, KrKr2 is distributed on Android as a standalone dynamic core ZIP (`arm64-v8a` / `x86_64`) with a dedicated, separately named Java/JNI host integrated into the Manager APK. On iOS, it statically links an isolated native symbol closure, ships as a signed Framework bundled with iOS Manager, and uses the dedicated resource subdirectory `cores/krkr2`. This core does not provide desktop or OpenHarmony packages. Release acceptance and real-game compatibility are tracked separately.

## Build prerequisites

Building requires the target SDK, GNU Bison, and this core's vcpkg dependency closure:

- **Linux hosts**: Install Yasm (`apt-get install yasm` on Ubuntu); the pinned FFmpeg x86/x64 recipe checks for this assembler during dependency preparation.
- **macOS hosts**: Yasm is likewise required for x86/x64 inputs (`brew install yasm`).
- **GNU Bison**: The grammar files require GNU Bison 3.8.2 or newer. On macOS, install it with `brew install bison`; the adapter checks the actual version of `BISON_EXECUTABLE` and can also select Homebrew's keg-only Bison directly.
- **Apple static builds**: Run `rustup component add llvm-tools-preview`. The adapter checks the active Rust sysroot first, then looks for matching LLVM tool names on `PATH`, reporting missing tool paths before C++ compilation begins.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
