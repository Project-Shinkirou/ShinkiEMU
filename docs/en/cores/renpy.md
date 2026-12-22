---
title: Ren’Py
description: Formats, platform support, storage rules, native behavior, and limits of the Ren’Py core.
---

# Ren’Py

`plugin_id: renpy` · Engine family: Ren’Py (`renpy`)

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: renpy` · Display name `Ren’Py` · Engine family `renpy` |
| Source & version | Upstream [renpy/renpy](https://github.com/renpy/renpy/tree/39895c1e017f0b36ffea2447d97eccd69d76ee1c) (`8.5.3.26051504` @ `39895c1e`) · [Project-Shinkirou/renpy](https://github.com/Project-Shinkirou/renpy/tree/a4129b244ee4f189df2d8330d102c4b0289c6ade) (`shinki` @ `a4129b24`, `release_sequence = 10`); pinned revisions in [`build/core-producers.toml`](../../../build/core-producers.toml) and [`build/cores.toml`](../../../build/cores.toml) |
| License | `MIT AND LGPL-2.1-or-later` (see [`docs/licenses/renpy/README.md`](../../licenses/renpy/README.md) and the bundled `shinki/LICENSE` and source inventory) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | `aarch64` / `x86_64` (standalone dynamic core; `android_dynamic`: `minimum_release = 3`, `requires_context = false`) |
| iOS | Not currently supported (AppleNative iOS static Ren’Py runtime build has not yet been run) |
| OpenHarmony | Not currently supported (OpenHarmony Ren’Py runtime has not yet been built) |

## Formats and execution

This core embeds the official Ren’Py runtime rather than translating scripts into a new VM. Script execution, Screen Language, ATL, GL2 composition, media, and saves keep official behavior. The integration pins the official SDK, CPython 3.12.7, Cython 3.2.4, and SDL 2.0.20; DLL checksums and sources are recorded in `shinki/sdk.json`.

### Android standalone core

Android builds a standalone dynamic core for `arm64-v8a` and `x86_64`. The pinned official source recipes build CPython 3.12.8, Ren’Py, SDL2, and codecs from source without using desktop SDK binaries or RAPT shared libraries. `shinki/android_runtime.py` requires Ubuntu 24.04, plus the NDK r29 Linux archive and Cubism 4-r.6.2 header SDK listed in `shinki/sdk.json`. Cubism Core is supplied by the game and is not bundled with the core.

The core resolves `Resources/` beside the installed shared library. The display module remains a builtin, rendering through a private SDL2 EGL pbuffer and GLES while Manager handles presentation. Python resources use the inventoried pure-Python packages rather than host-native wheels. On a non-Linux build host, point `RENPY_STATIC_ROOT` to the complete runtime tree produced on Linux for the matching ABI. See [Android build prerequisites](../build-and-release.md#android).

## Storage

The adapter preserves Ren’Py 8.5.3 save-location behavior. When `config.save_directory` is set, the runtime synchronizes `<game>/game/saves` with `%APPDATA%/RenPy/<config.save_directory>`; when unset, saves use `<game>/game/saves`. Save tokens and backups follow the same upstream resolver, requiring no Shinki-specific data directory.

Beta.3 performs a one-time import from the former default `%LOCALAPPDATA%/ShinkiEMU/renpy/<game-hash>/saves` before loading tokens and persistent data, copying missing files byte-for-byte; an existing file in either native save directory wins. Tokens and backups use upstream paths. Old files remain intact, and a completion marker prevents deleted saves from being re-imported. On failure, a warning is logged, no completion marker is written, and the native storage location is left unchanged.

If you set a custom `data_directory` in beta.1/beta.2, close the game and copy missing files from `<old-directory>/<game-hash>/saves` into `<game>/game/saves`; copy its `tokens` and `backups` subdirectories into their corresponding upstream Ren’Py directories without overwriting existing files. Existing security keys are preserved, and Ren’Py may ask whether to trust imported saves signed with a different key. Manager displays the retired path once so you can locate it. Logs and generated caches use upstream locations, and Python bytecode writes remain disabled.

Storage changes are compared against upstream `39895c1e017f0b36ffea2447d97eccd69d76ee1c` (the adapter fork's merge base). `renpy.py`, `savelocation.py`, `loader.py`, `script.py`, and translation output paths are untouched; the five added lines in `main.py` only trigger the one-time legacy import before the native token and persistent loaders run.

## Native behavior and limits

Directory probing validates UTF-8 in native C++ before inspecting `.rpy`, `.rpyc`, and `.rpa` paths. Probing never calls Python or starts CPython; interpreter creation stays in the module-owner lifecycle. Invalid UTF-8, embedded NULs, and invalid directory paths still return `INVALID_ARGUMENT`.

Windows builds generate MSVC import libraries from the official SDK DLLs in the Rust build helper, then link those SDK libraries into both the display extension and the core; the package also includes the SDK-generated `renpy/vc_version.py`.

Linux builds use the official SDK's combined `librenpython.so` and native `display.so` extension, both resolving the runtime relative to the installed core path. Running `cargo build --locked --release --target x86_64-unknown-linux-gnu -p shinki-emu-core-renpy` in the [Project-Shinkirou/renpy](https://github.com/Project-Shinkirou/renpy) core repository (not the Manager workspace) builds the core and prepares the pinned host CPython/Cython interpreter without using Windows DLLs or the developer's system Python.

The runtime bridge stays inside the embedded interpreter. Native build outputs include the display extension and real shared core, and the package also requires matching SDK DLLs and `Resources/`. Session close and cross-game reopening continue to clean up interpreter and native state; copying only the core DLL is not sufficient.

Standalone cores can be built for Windows x64/MSVC, Linux x64/GNU, both macOS architectures, and both Android ABIs. Source and relinking materials must still be verified before public distribution; see [`build/cores.toml`](../../../build/cores.toml) for iOS and OpenHarmony build limits. Official archive readers remain unchanged, and edition-specific offline transformations belong in reviewed recipes. No Steam, Cubism, Bink, nvdrs, or redistributable D3DCompiler DLL is bundled.

The runtime carries multiple licenses, including LGPL dependencies with corresponding-source and relinking obligations. Preserve official notices rather than labeling the entire runtime MIT.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
