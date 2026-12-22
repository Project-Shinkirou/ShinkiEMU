---
title: CrySirror
description: Multi-core architecture, all 33 logical sub-cores, configuration options, and usage notes for the CrySirror multi-engine core.
---

# CrySirror

`plugin_id: CrySirror` (package ID) · Multi-engine core (`family_id: crysirror`, covering 33 logical sub-cores)

This external core is based on [xmoezzz/CrySirror](https://github.com/xmoezzz/CrySirror) and integrated into ShinkiEMU via the adapter repository [Project-Shinkirou/CrySirror](https://github.com/Project-Shinkirou/CrySirror/tree/codex/shinkiemu-all-engines). It delivers native runtimes for 33 visual novel and game engine families inside a single core package.

## Overview

| Field | Details |
| --- | --- |
| Core identity | Package `plugin_id: CrySirror` (`family_id: crysirror`), exporting 33 independent logical core IDs at runtime |
| Source & version | Upstream [xmoezzz/CrySirror](https://github.com/xmoezzz/CrySirror/tree/f838310b3951eebe49a072a7fe4813c2a8dcacec) (`main` @ `f838310b`) · [Project-Shinkirou/CrySirror](https://github.com/Project-Shinkirou/CrySirror/tree/25151a42dd4ef6a140b1904d72fdd34b118a01f1) (`Shinki` @ `25151a42`, `release_sequence = 13`); pinned revisions in [`build/core-producers.toml`](../../../build/core-producers.toml) and [`build/cores.toml`](../../../build/cores.toml) |
| License | `MPL-2.0` (retains `LICENSE`, `crates/crysirror-shinkiemu/MODIFICATIONS.md`, `crates/crysirror-formats-arc/LICENSE.md`) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | `aarch64` / `x86_64` (standalone dynamic core; `android_dynamic`: `minimum_release = 2`, `requires_context = true`) |
| iOS | Not currently supported (no signed iOS Framework) |
| OpenHarmony | Not currently supported (no OpenHarmony core build) |

## Multi-core architecture and configuration

Through the C ABI v3 `shinki.emu.multi_core` v1 extension, CrySirror exposes **33 logical cores** to Manager from a **single dynamic library**. Installing, updating, and uninstalling operate on the `CrySirror` core package as a whole, while game bindings and engine settings target each specific logical sub-core:

- **Per-sub-core global defaults (Manager 0.4.1+)**: Expand the `CrySirror` package on Manager's **Cores** page to configure or reset global default parameters for each logical sub-core individually. When a logical core declares path-type filtering (`shinki.emu.config_paths`), Manager validates selected files or directories immediately.
- **Core ID for compatibility reports**: When filing a compatibility report or troubleshooting note, always report the exact **logical core ID** that ran (for example `crysirror-qlie` or `crysirror-ethornell`), **not the package name `CrySirror`**.
- **Coexistence with dedicated cores**: When an engine family has both a dedicated core (such as `rfvp`, `siglus_rs`, `ethornell-rs`, or `shinki.emu.cmvs`) and a CrySirror logical sub-core, both remain independent and can be switched freely in game settings.

## All 33 logical sub-cores

The table below matches the declarations in [`build/cores.toml`](../../../build/cores.toml):

| Logical core ID (`id`) | Engine family ID (`family_id`) | Family name (`family_name`) |
| --- | --- | --- |
| `crysirror-qlie` | `qlie` | QLIE |
| `crysirror-avg32` | `avg32` | AVG32 |
| `crysirror-reallive` | `reallive` | RealLive |
| `crysirror-krkr` | `krkr` | KiriKiri |
| `crysirror-siglus` | `siglus` | Siglus |
| `crysirror-ethornell` | `ethornell` | BGI |
| `crysirror-softpal` | `softpal` | SoftPAL |
| `crysirror-fvp` | `fvp` | RFVP |
| `crysirror-onscripter` | `onscripter` | NScripter |
| `crysirror-adv32` | `adv32` | CIRCUS |
| `crysirror-catsystem2` | `catsystem2` | CatSystem2 |
| `crysirror-majiro` | `majiro` | Majiro |
| `crysirror-system4` | `system4` | System4 |
| `crysirror-system-nnn` | `system-nnn` | System-NNN |
| `crysirror-sugarpot` | `sugarpot` | SugarPot |
| `crysirror-rscript` | `rscript` | codeX RScript |
| `crysirror-n-system` | `n-system` | N-System |
| `crysirror-n2system` | `n2system` | N2System |
| `crysirror-malie` | `malie` | Malie |
| `crysirror-willplus` | `willplus` | WillPlus |
| `crysirror-cmvs` | `cmvs` | CMVS |
| `crysirror-cvns` | `cvns` | CVNS |
| `crysirror-exhibit` | `exhibit` | ExHibit |
| `crysirror-musica` | `musica` | minori |
| `crysirror-cm3d2` | `cm3d2` | CM3D2 |
| `crysirror-com3d2` | `com3d2` | COM3D2 |
| `crysirror-amanatsu` | `amanatsu` | AmanatsuLocation |
| `crysirror-renpy` | `renpy` | Ren'Py |
| `crysirror-cocos2d-x` | `cocos2d-x` | Cocos2d-x |
| `crysirror-tyranoscript` | `tyranoscript` | TyranoScript |
| `crysirror-unity` | `unity` | Unity |
| `crysirror-flash` | `flash` | Flash |
| `crysirror-naughty-dog` | `naughty-dog` | Naughty Dog (Uncharted 2) |

Manager recognizes these engine families through bounded file headers, directory layouts, and startup configuration (see [Core ABI — Directory recognition](../core-abi.md#directory-recognition)). Listing a logical core here indicates that the package supplies a frontend and runtime entry point for that family; it does not establish compatibility across every commercial title, encryption variant, or feature in that engine family.

## Common engine configuration and testing notes

### QLIE (`crysirror-qlie`)

- **`skip_disc_check`**: Skips physical disc verification; defaults to `false` (disabled). Enable this explicitly if your legitimate copy is installed locally and needs to bypass the disc check.
- **`font_locale`**: Sets the preferred font locale; set to `zh-Hans` when running Simplified Chinese localized editions.
- **`mixed_resource_names`**: Enables mixed-encoding resource name handling. Turn this on for releases such as Silvana GBK translation launchers that mix non-original encoded paths into resource packs.
- **Offline overlay patch recipe**: The repository includes a built-in Luau recipe example at [`Source/Tools/shinki-emu-patch/examples/qlie-overlay/qlie-overlay-local.luau`](../../../Source/Tools/shinki-emu-patch/examples/qlie-overlay/qlie-overlay-local.luau) to package local `translation.pack` or Silvana launcher translation assets offline into a standalone overlay volume while keeping original game files untouched.

### NScripter / ONScripter (`crysirror-onscripter`)

For titles recognized by Manager as belonging to the NScripter family, `crysirror-onscripter` is the currently available native logical core. Select `crysirror-onscripter` under `CrySirror` in game settings to load and test them.

### Headless fast-forward

When running automated regressions or long-sequence frame acceptance with `shinki-emu-headless`, configure `headless_steps_per_frame` to control steps per frame (valid range `1..=8`) and pair it with `--audio-device nullaudiodevice` to advance faster using the null audio device.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
