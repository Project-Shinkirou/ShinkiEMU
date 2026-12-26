---
title: Shinki Lucifen
description: Format recognition, platform support, and native runtime behavior for ShinkiEMU's first-party Lucifen core.
---

# Shinki Lucifen

`plugin_id: shinki.emu.lucifen` · Engine family: Lucifen (`lucifen`)

This is a first-party core maintained by the ShinkiEMU team in a standalone repository: [Project-Shinkirou/shinki-emu-lucifen](https://github.com/Project-Shinkirou/shinki-emu-lucifen).

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: shinki.emu.lucifen` · Display name `Shinki Lucifen` · Engine family `lucifen` |
| Source & manifests | Standalone first-party repository [Project-Shinkirou/shinki-emu-lucifen](https://github.com/Project-Shinkirou/shinki-emu-lucifen); build and packaging declarations in [`build/cores.toml`](../../../build/cores.toml) |
| License | `GPL-3.0-only` (MPL-2.0 Rust dependency sources in [`docs/licenses/shinki-emu-lucifen/SOURCE.md`](../../licenses/shinki-emu-lucifen/SOURCE.md); LPK/ELG/SOB reference notices in [`THIRD_PARTY_NOTICES.md`](../../../THIRD_PARTY_NOTICES.md)) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | `aarch64` / `x86_64` (standalone dynamic core; `android_dynamic`: `minimum_release = "0.1.0"`, `requires_context = true`) |
| iOS | Not currently supported (no signed iOS Framework) |
| OpenHarmony | Bundled with OpenHarmony Manager as the signed HAP library `libshinki_emu_core_lucifen.so` (`arm64-v8a`); standalone core package installation is not supported |

## Formats and recognition

When scanning a game directory, Manager looks for a root-level `SCRIPT.LPK` (case-insensitive) and validates its `LPK1` file header, standard `SCRIPT` mask flags, and index-length bounds (recognition format ID: `lucifen.lpk1-sob`).

Full decryption of the encrypted index, the `gameinit.sob` entry script, and the remaining startup assets are validated by the selected core at launch. A directory match only confirms the presence of a structurally valid LPK archive; it does not establish compatibility across every route, menu, or encryption variant of a specific title. Commercial game files and translation assets must be supplied by the user and are not distributed with the core or patch recipes.

## Native behavior and headless execution

The core runs over C ABI: native rendering draws into a mutable CPU canvas and publishes immutable frame snapshots to the host via `shinki_emu_sdk::native::lease_cpu`, without submitting GPU scene commands to the host (the host GPU scene service is not used).

For offline testing or frame acceptance with `shinki-emu-headless` on Windows, pass `--audio-device nullaudiodevice` to switch to the SDK clock-driven null audio output so sessions advance reliably without a physical audio device.

## Licensing and notices

The core is released under `GPL-3.0-only`. Core packages include the full license text, SIL OFL notices for the bundled Noto Sans JP / SC fonts, and the Rust dependency license inventory `licenses/rust-licenses.html`. Source archive links for MPL-2.0 Rust crates used by the core are recorded in [`docs/licenses/shinki-emu-lucifen/SOURCE.md`](../../licenses/shinki-emu-lucifen/SOURCE.md), and LPK/ELG/SOB format references (MIT notices for GARbro and Lucifen-Tools) are recorded in [`THIRD_PARTY_NOTICES.md`](../../../THIRD_PARTY_NOTICES.md).

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
