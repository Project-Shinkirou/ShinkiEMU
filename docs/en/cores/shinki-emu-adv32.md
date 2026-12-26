---
title: Shinki ADV32
description: Platform support, format behavior, save layout, and local headless execution for ShinkiEMU's first-party CIRCUS ADV32 core.
---

# Shinki ADV32

`plugin_id: shinki.emu.adv32` · Engine family: ADV32 (`adv32`)

This is a first-party core maintained by the ShinkiEMU team in a standalone repository: [Project-Shinkirou/shinki-emu-adv32](https://github.com/Project-Shinkirou/shinki-emu-adv32). It reads MES instructions, CRX graphics, CRM/PCK archives, and native audio from a game's `AdvData` directory and outputs frames through C ABI.

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: shinki.emu.adv32` · Display name `Shinki ADV32` · Engine family `adv32` |
| Source & manifests | Standalone first-party repository [Project-Shinkirou/shinki-emu-adv32](https://github.com/Project-Shinkirou/shinki-emu-adv32); build and packaging declarations in [`build/cores.toml`](../../../build/cores.toml) |
| License | `GPL-3.0-only` (includes [`GARbro.txt`](../../licenses/shinki-emu-adv32/GARbro.txt), [`WINDOWS-FFMPEG.md`](../../licenses/shinki-emu-adv32/WINDOWS-FFMPEG.md), and SIL OFL notices for the bundled Noto Sans JP / SC fonts) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | `aarch64` only (standalone dynamic core; `android_dynamic`: `minimum_release = "0.1.0"`, `requires_context = true`); `x86_64` is not currently supported (no standalone Android package) |
| iOS | Not currently supported (no signed iOS Framework) |
| OpenHarmony | Bundled with OpenHarmony Manager as the signed HAP library `libshinki_emu_core_adv32.so` (`arm64-v8a`); standalone core package installation is not supported |

## Formats and behavior

The core recognizes and parses the MES dialect from `AdvData/MES/start.mes`, accepting `0x9e97`, `0x9f9a`, `0xa6b9`, `0xaab6`, and `0xabb6`; all other scripts must match the bootstrap dialect. Recognizing a directory does not establish VM coverage across its routes, menus, movies, or startup authorization paths; on encountering an unsupported instruction, the core reports the script name and byte offset. Supply your own legitimate game files and keep the original executable: the core reads save defaults, slot filename prefixes, music lists, and supported gallery data from it.

CPU compositing is the default. On Windows, Linux, macOS, and Android, enabling `hardware_compositing` uses the GPU to compose layers and text, with at most one frame in flight during continuous animation (hosts supporting GPU scene service v2 retain a native raster fallback, while the C ABI offscreen path still requires CPU readback). Video decoding and per-pixel masks run on the CPU. OpenHarmony uses CPU compositing and OHAudio.

When the typeface requested by the original executable is installed on the system, the core prefers it; you can also set `font_file` to pick a font inside the game directory (such as one shipped with a translation patch).

When a script requests startup authorization, the Windows core checks mounted optical discs for the volume label stored in the original executable; registry-based disc-free authorization is not supported. To launch directly from locally installed files without the disc check, explicitly enable `skip_disc_check` (off by default). For headless runs, place `[{"id":"skip_disc_check","value":{"Bool":true}}]` in the file passed to `--configuration`.

ADV32 is installed and tested as a standalone dynamic core. Before release, verify VM coverage and original save exchange for the selected game release, along with the [corresponding source, notices, and DLL replacement procedure](../../licenses/shinki-emu-adv32/WINDOWS-FFMPEG.md).

## Save formats

The core uses `<game>/AdvData/SAVEDATA`, reading and writing `system.dat` and native `<prefix><slot>.dat` checkpoints; newer dialect formats also write RGB PNG thumbnails. The layout is determined by the bootstrap script's MES dialect rather than the game folder name:

| MES dialect | `system.dat` bytes | Slot bytes | Written thumbnails |
| --- | ---: | ---: | --- |
| `0x9e97` | 17,692 | 55,296 | None |
| `0x9f9a` | 19,736 | 72,440 | None |
| `0xa6b9`, `0xaab6`, `0xabb6` | 21,368 | 356,324 | 128 × 72 RGB PNG |

Writing `system.dat` preserves unmodeled bytes in an existing file; writing a slot file reconstructs the checkpoint from VM state and does not retain every original field. Creating a new slot will not overwrite an unrecognized file at its native filename. Back up saves before moving or exchanging them. Reloading a save within Shinki only verifies the core's own resume path; true native save interoperability requires verifying both "Shinki loads an original save" and "the original executable loads a Shinki save" on the same release.

*Dal Segno* (MES `0x9f9a`, save prefix `DS`) is the current Windows acceptance candidate. No release has yet passed the standalone core product acceptance gate; a matching dialect or save byte count does not extend results automatically to other *Dal Segno* editions, patches, or titles.

## Local headless execution

You can test the desktop dynamic library with the standalone headless host. Build the core library in the [Project-Shinkirou/shinki-emu-adv32](https://github.com/Project-Shinkirou/shinki-emu-adv32) repository and the headless host in the `ShinkiEMU` Manager repository:

```sh
# Build the core dynamic library in the shinki-emu-adv32 repository
cargo build --locked -p shinki-emu-core-shinki-emu-adv32

# Build and run the headless host in the ShinkiEMU repository
cargo build --locked -p shinki-emu-headless --no-default-features
./target/debug/shinki-emu-headless run --audio-device nullaudiodevice --core "$core_library" --game-dir "$game_directory" --output "$temporary_output"
```

For native save tests, add `--copy-out AdvData/SAVEDATA` to export the runtime copy's save directory into `game-copy-out` inside the output directory after a clean session close.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
