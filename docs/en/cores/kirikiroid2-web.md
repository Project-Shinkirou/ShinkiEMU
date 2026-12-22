---
title: KiriKiri / Kirikiroid2-web
description: Formats, platform support, native behavior, and limits of KiriKiri / Kirikiroid2-web.
---

# KiriKiri / Kirikiroid2-web

`plugin_id: kirikiroid2-web` · Engine family: KiriKiri (`krkr`)

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: kirikiroid2-web` · Display name `KiriKiri2` · Engine family `krkr` |
| Source & version | Upstream [fenghengzhi/kirikiroid2-web](https://github.com/fenghengzhi/kirikiroid2-web/tree/443ccb37b181cebe2cdc4472f0aa8c58b88ed51e) (`web` @ `443ccb37`) · [Project-Shinkirou/kirikiroid2-web](https://github.com/Project-Shinkirou/kirikiroid2-web/tree/86069aaaec8105b0a5ff9ba697e6c7a361397fa4) (`shinki` @ `86069aaa`, `release_sequence = 10`); pinned revisions in [`build/core-producers.toml`](../../../build/core-producers.toml) and [`build/cores.toml`](../../../build/cores.toml) |
| License | `(MIT OR Apache-2.0) AND LicenseRef-KiriKiri2` (retains `LICENSE`, `shinki/README.md`, and bundled notices for `layerExImage`, `DroidSansFallback`, `libbpg`, `minizip`, `UnRAR`, `FMOD`, and related components) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | `aarch64` / `x86_64` (standalone dynamic core; `android_dynamic`: `minimum_release = 3`, `requires_context = true`; companion Java/JNI host bundled in the Manager APK and verified by `host_commit`) |
| iOS | Not currently supported (iOS KiriKiri integration is handled by a separate candidate and is not part of this release; use [`krkr2`](krkr2.md) on iOS) |
| OpenHarmony | Not currently supported (native OpenHarmony host and core adapter not yet implemented) |

## Formats

KiriKiri storage combines XP3 archives, loose files, and native KAG/TJS resources; the retained native engine also handles its PSB/KBAD paths. Mount order follows native boot/mount rules and cannot be replaced by alphabetical filename sorting. A patch script carrying the `TJS2100` header is bytecode, not an XP3 archive or plain text.

## Native behavior and limits

The C++ core exports the common ABI directly and retains its native VM, rendering, fonts, menus, and save behavior. Cargo's query binding and build script drive the real native shared target. WindowEx overlay ownership and reentrant cleanup remain native lifecycle responsibilities; no child-process or IPC game host is used.

The full package requires actual native dependencies and required resources, not just a Rust binding library. FFmpeg 3.3.9 is dynamically linked, carrying corresponding-source and relinking obligations. Successfully loading XP3 does not mean third-party native plugins or edition-specific archive filters are compatible.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
