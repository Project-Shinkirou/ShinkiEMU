---
title: Ethornell / BGI
description: Formats, platform support, native behavior, and limits of the Ethornell / BGI core.
---

# Ethornell / BGI

`plugin_id: ethornell-rs` · Engine family: Ethornell / BGI (`ethornell`)

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: ethornell-rs` · Display name `ethornell-rs` · Engine family `ethornell` |
| Source & version | Upstream [xmoezzz/ethornell-rs](https://github.com/xmoezzz/ethornell-rs/tree/b1d5f3a0038fdcb272d1b307db9c63a4a76fadfa) (`main` @ `b1d5f3a0`) · [Project-Shinkirou/ethornell-rs](https://github.com/Project-Shinkirou/ethornell-rs/tree/aeba34d9378644413c311a4f2a39786dd58b1d5a) (`shinki` @ `aeba34d9`, `release_sequence = 11`); pinned revisions in [`build/core-producers.toml`](../../../build/core-producers.toml) and [`build/cores.toml`](../../../build/cores.toml) |
| License | `MPL-2.0` (retains `LICENSE-MPL-2.0`, `MODIFICATIONS.md`) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | `aarch64` / `x86_64` (standalone dynamic core; `android_dynamic`: `minimum_release = 2`, `requires_context = true`) |
| iOS | Bundled with iOS Manager as a signed Framework (standalone core packages are not supported) |
| OpenHarmony | Not currently supported (native OpenHarmony host and core adapter not yet implemented) |

## Formats

BGI script detection examines decoded bytes rather than extensions alone. Archive entries may first be wrapped in `DSC FORMAT 1.00`. BCS begins with `BurikoCompiledScriptVer1.00`, while BP system programs often use `._bp`. Headerless scenarios are a distinct variant. BCS body-relative addresses and BP file/code offsets are different coordinate systems and must not be mixed.

## Native behavior and limits

The fork owns its VM dispatch, graphics, text, audio, and save state; the native adapter publishes final CPU frames. System, graph, sound, and user dispatch groups retain their native argument-stack semantics. CP932 source text and localized encodings require configuration matching the actual release rather than an assumed global conversion.

Recognized archive/script headers do not imply every dispatch or early-engine variant is implemented. Keep error reports to numeric command IDs, locations, and reproduction steps without dumping commercial strings. Distribution retains the full MPL-2.0 license text and modification attribution from the fork.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
