---
title: Artemis / Art3m1s
description: Formats, platform support, native behavior, and limits of Artemis / Art3m1s.
---

# Artemis / Art3m1s

`plugin_id: art3m1s-core` · Engine family: Artemis (`artemis`)

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: art3m1s-core` · Display name `Art3m1s` · Engine family `artemis` |
| Source & version | Upstream [Alphaly2K/art3m1s-core](https://github.com/Alphaly2K/art3m1s-core/tree/eead53799b3add392d8acd7a6f15a26e59147330) (`master` @ `eead5379`) · [Project-Shinkirou/art3m1s-core](https://github.com/Project-Shinkirou/art3m1s-core/tree/662ba51a248079b46b9175d4debf8cacd1781c30) (`shinki` @ `662ba51a`, `release_sequence = 17`); pinned revisions in [`build/core-producers.toml`](../../../build/core-producers.toml) and [`build/cores.toml`](../../../build/cores.toml) · The fork uses an untagged upstream snapshot. `snapshot-eead53799b3a-shinki-17` |
| License | `MPL-2.0` (retains `LICENSE`, `crates/shinki-emu-art3m1s-core/THIRD_PARTY_NOTICES.md`, `crates/shinki-emu-art3m1s-core/MODIFICATIONS.md`, `crates/pf8/LICENSE`) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | `aarch64` / `x86_64` (standalone dynamic core; `android_dynamic`: `minimum_release = 2`, `requires_context = true`) |
| iOS | Not currently supported (shared FFmpeg static closure and native build unverified) |
| OpenHarmony | Not currently supported (native OpenHarmony host and core adapter not yet implemented) |

## Formats

Artemis loads `system.ini`, PFS archives (PF6/PF8), and native scenario/tag/Lua resources. Standard numeric patch volumes `.pfs.000` through `.pfs.999` overlay the base package; higher active numbers override lower ones. Backup suffixes are not automatically mounted as patches, and native loose-file and archive precedence is preserved.

## Native behavior and limits

The core uses Luau on every platform, with an Artemis compatibility layer for legacy Lua APIs, alongside the native graphics path and FFmpeg. On activation, the standalone Android core binds its application context through `shinki.emu.android_context`. The adapter owns scheduling and device audio, delivering frames through bounded read-only CPU buffers. Native modal dialogs use typed host services, and exiting the game closes only the session.

`extra_archive` explicitly selects an additional relative PFS after the normal numeric patch chain. It does not scan backups or rewrite the base package. The descriptor does not offer adjustable render extent. An optional script `include` target that is absent is skipped, and a missing audio resource plays as silence; unsupported native UI/media commands remain errors. Manager owns the system cursor inside the window, and the script `mouse` tag's `hide` only enables idle auto-hiding: `autohide` specifies the delay in milliseconds, defaulting to one second when no positive delay is given. A clickable title screen alone does not establish full-game compatibility.

## Save paths

The adapter's writable root is `<game>/savedata/`. `SAVEPATH` in `system.ini` specifies a relative subdirectory underneath it, defaulting to `save` if absent or empty after normalization. Slots such as `save0001.dat`, along with `saveg.dat` and `system.dat`, go under `<game>/savedata/save/` by default, or `<game>/savedata/savedata/` when `SAVEPATH=savedata`. Absolute or CSIDL-style values are normalized to a logical prefix rather than used as system paths. Existing save paths remain unchanged.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
