---
title: Sena
description: Formats, platform support, native behavior, and save paths of the Sena (SoftPAL engine) core.
---

# Sena

`plugin_id: sena-rs` · Engine family: SoftPAL (`softpal`)

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: sena-rs` · Display name `Sena` · Engine family `softpal` |
| Source & version | Upstream [xmoezzz/sena-rs](https://github.com/xmoezzz/sena-rs/tree/5ea58b0a02bd591b0267c8b48b6969147c76ccd3) (`main` @ `5ea58b0a`) · [Project-Shinkirou/sena-rs](https://github.com/Project-Shinkirou/sena-rs/tree/97302d80689e60102f16628f3ef98a7f0b78fc97) (`shinki` @ `97302d80`, `release_sequence = 5`); pinned revisions in [`build/core-producers.toml`](../../../build/core-producers.toml) and [`build/cores.toml`](../../../build/cores.toml) |
| License | `MPL-2.0` (retains `LICENSE-MPL-2.0` and bundled font notice [`MS-PGothic.txt`](../../licenses/sena-rs/MS-PGothic.txt)) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | Not currently supported (the `sena-rs` adapter build script does not yet support Android targets) |
| iOS | Bundled with iOS Manager as a signed Framework (standalone core packages are not supported) |
| OpenHarmony | Not currently supported (native OpenHarmony host and core adapter not yet implemented) |

## Formats

SoftPAL interprets `SCRIPT.SRC` bytecode alongside `POINT.DAT` branch/call targets, `FILE.DAT` resource names, `TEXT.DAT` text, and `MEM.DAT` initial data. The `Sv20` header is 12 bytes and carries an explicit entry PC. Instructions and data use little-endian words; `extcall` pops arguments in native stack order rather than documentation display order.

## Native behavior and limits

The fork owns the SoftPAL VM, wait semantics, native rendering/audio, and saves. A successful native load must keep subsequent saving enabled. The adapter exposes `text_language=jp/cn/tc`; multilingual field selection preserves the original single-field Japanese behavior. Fonts come from native game paths or explicit native configuration, and render extent is requested through ABI v3.

At launch, the core verifies that the game contains native startup assets and a valid `Sv20` entry point without relying on title or executable names. Passing probing does not establish compatibility for all SoftPAL titles; unknown external calls and indirect-memory paths still need verification during actual execution.

## Save paths

Numbered native slots remain `<game>/save/saveNNN.dat`. Reverse-engineering notes confirm that the metadata `SaveFolder` is the directory used by `VmTask_WriteSystemDat`, which for shipped layouts writes `<game>/save/system.dat` (`reverse/GAME_VM_RE.md:489-492`, `reverse/IDB_CHANGELOG.md:782-801`). The fork's own files—`system.ini`, `system_mem.bin`, `read_lines.bin`, and `history/`—are fork state rather than files written by the original engine, so they remain under `<game>/save/sena_rs/`.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
