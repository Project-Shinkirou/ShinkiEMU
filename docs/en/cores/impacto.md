---
title: impacto
description: Formats, platform support, profile configuration, native behavior, and limits of the impacto (MAGES.) core.
---

# impacto

`plugin_id: impacto` · Engine family: MAGES. (`mages`)

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: impacto` · Display name `impacto` · Engine family `mages` |
| Source & version | Upstream [CommitteeOfZero/impacto](https://github.com/CommitteeOfZero/impacto/tree/4e2f8b4d948c1fd86a59d4bca591601a2a1f3cac) (`master` @ `4e2f8b4d`) · [Project-Shinkirou/impacto](https://github.com/Project-Shinkirou/impacto/tree/ba73423fede46693533b715f4d07280776a67a69) (`shinki` @ `ba73423f`, `release_sequence = 15`); pinned revisions in [`build/core-producers.toml`](../../../build/core-producers.toml) and [`build/cores.toml`](../../../build/cores.toml) |
| License | `GPL-2.0-only` (retains `LICENSE`, `THIRDPARTY.md`, `licenses/Tyranor-Next-MAGES-GPL-2.0.txt`, `licenses/Tyranor-Next-MAGES-ATTRIBUTION.md`, `licenses/NotoSansCJK-OFL.txt`, and `vendor/libbink2/LICENSE`) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | `aarch64` / `x86_64` (standalone dynamic core; `android_dynamic`: `minimum_release = 4`, `requires_context = false`) |
| iOS | Not currently supported (static CMake adapter lacks a verified iOS native dependency and packaging path) |
| OpenHarmony | Not currently supported (native OpenHarmony host and core adapter not yet implemented) |

## Formats and execution

impacto retains its MAGES SC3 VM, native resource readers, and game-specific configuration. The C++ integration remains under `src/shinki`, with the Cargo/CMake build entry under `shinki`. OpenGL composition, OpenAL audio, FFmpeg movies, game UI, and save behavior continue to run in the native engine.

When recognizing MAGES. game directories, in addition to standard MPK v2 archives, Manager also recognizes paired PC / Steam release layouts: `usrdir/script.mpk` with `usrdir/system.mpk` (MPK), and `data/script.cpk` with `data/mes00.cpk` (CRI CPK). A recognition match identifies the directory as part of the MAGES. engine family; whether a title launches still depends on selecting a matching game profile and having intact assets.

### Android core packages

In Manager, download Impacto from the official catalog or import a compatible local ZIP (`arm64-v8a` or `x86_64`). Android accepts release sequence 4 or later. Profiles, shaders, resources, runtime libraries, and notices are packaged inside the core ZIP. When `resources_root` is empty, the core resolves the `Resources/` directory beside the installed library; an explicit path takes precedence.

Impacto uses an SDL offscreen event queue and an EGL pbuffer on the session worker thread. Manager retains ownership of the Android Activity, input, and application lifecycle; no SDL Activity or Android context extension is required (`requires_context = false`). The core's Lua and other native dependency symbols remain hidden from other modules in the process.

## Select a game profile

In the game's engine options, select an Impacto profile bundled with the core package, such as:

- Steam edition of *CHAOS;CHILD*: `cc-steam`
- Steam / PC edition of *STEINS;GATE*: `sg-pc`
- Steam / PC edition of *STEINS;GATE 0*: `sg0-pc`
- PC edition of *Memories Off 6: T-wave*: `mo6tw-pc`

Launching without a valid profile returns an error. Import the directory that contains the original data layout expected by that profile. Enable `use_backup_archives` when a Steam patch retained usable backup archives.

## Storage

Set `save_root` to a separate writable directory outside the game data and the core's `Resources/`. Both desktop and Android use `<save_root>/userconfig.toml`. Users who already point to an isolated directory should continue using that path; the core does not migrate configuration automatically.

The current *CHAOS;CHILD* profile sets `SaveDataType` to `None` and has no native slot save files. Writing configuration or reopening the game does not verify native save/load support.

## Native behavior and limits

The adapter exposes C ABI v3 and CPU frame ownership rather than reimplementing MAGES scripts in Manager. The fork retains ownership fixes for concurrent DDS reads and movie-audio release. Steam font resources are read from the user's actual game DDS files and are never distributed as replacement assets.

The open-source dependency path does not bundle or load Bink DLLs. Game-specific system-data errors and unexercised routes must still be tracked separately; a successful query does not establish that a title's system page, movies, or saves work. The core as a whole is released under `GPL-2.0-only` and retains the Tyranor-Next-MAGES GPL-2.0 attribution notice, `vendor/libbink2/LICENSE`, and component notices; binary distribution requires a complete review of native dependencies and corresponding source.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
