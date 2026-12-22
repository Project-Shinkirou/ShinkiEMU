---
title: Siglus
description: Formats, platform support, native behavior, and save paths of the Siglus (siglus-rs) core.
---

# Siglus

`plugin_id: siglus_rs` · Engine family: SiglusEngine (`siglus`)

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: siglus_rs` · Display name `siglus-rs` · Engine family `siglus` |
| Source & version | Upstream [xmoezzz/siglus_rs](https://github.com/xmoezzz/siglus_rs/tree/04deac3433ded8b9847eb930cbdcf8249e2e39b5) (`main` @ `04deac34`) · [Project-Shinkirou/siglus_rs](https://github.com/Project-Shinkirou/siglus_rs/tree/b75f05edbe0d4b413477b59132526e4ecb56f214) (`shinki` @ `b75f05ed`, `release_sequence = 10`); pinned revisions in [`build/core-producers.toml`](../../../build/core-producers.toml) and [`build/cores.toml`](../../../build/cores.toml) |
| License | `MPL-2.0` (retains `LICENSE-MPL-2.0`, `shinki/THIRD_PARTY_NOTICES.md`, `shinki/MODIFICATIONS.md`, `kira` MIT/Apache-2.0 notices, and `OFL-NotoSansSC.txt`) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | `aarch64` / `x86_64` (standalone dynamic core; `android_dynamic`: `minimum_release = 4`, `requires_context = true`) |
| iOS | Bundled with iOS Manager as a signed Framework (standalone core packages are not supported) |
| OpenHarmony | Not currently supported (native OpenHarmony host and core adapter not yet implemented) |

## Formats

`Scene.pck` groups scene chunks and package-level include properties and commands. Package offsets are relative to the package start, whereas offsets inside each decoded `.ss` chunk are relative to that chunk's start. String index offsets and lengths count UTF-16 code units rather than bytes, and stored strings carry an index-dependent per-word transform. Scene, label, and command-entry tables each feed into VM control flow.

## Native behavior and limits

The fork retains the Siglus VM, renderer, text/keyboard input, and native saves. The adapter owns the execution loop and publishes CPU frames. Native configuration supports paired original/chs resources and G01/movie selection.

Scene restarts preserve the session's image and movie resource language. CHS mode selects native G01 and `mov_chs` replacement assets without overwriting original G00 files.

Android Manager loads Siglus from its standalone core package when launching a game. Scanning reads only the core package metadata and never loads the library. On activation, Manager passes the Android context via the ABI extension; Siglus continues to deliver CPU frames.

The standalone Android core's Oboe audio uses the NDK's `libc++_shared.so`; packaging bundles the matching ABI runtime library and NDK notices.

## Saves and keys

The core writes saves to an isolated directory. By default, it starts at `%LOCALAPPDATA%` on Windows, `~/Library/Application Support` on macOS, `$XDG_DATA_HOME` or `~/.local/share` on Linux, and the app's private files directory on Android, then appends `siglus_rs/saves/<canonical-game-path-hash>/`.

An explicit `save_root` replaces that entire base path and must be an absolute path separate from both the game directory and original save directory. In either case, the core appends `siglus-<original|chs>-<resource-pair-identity>/`. Native saves and settings go under its `savedata/`, and screenshots and exports are written relative to the same directory. Original and CHS resources do not automatically share saves.

The core never imports or renames old saves. To try compatible saves from another path, close the game, keep the originals intact, and copy them into the save directory for the same resource pair without overwriting existing files. Verify a cold start can load the copy. Recovered keys stay local.

The core does not apply machine-code patches from localized launchers. CJK glyph fallback fills missing characters but cannot recreate a missing game font. Confirm resource and runtime compatibility for the exact release.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
