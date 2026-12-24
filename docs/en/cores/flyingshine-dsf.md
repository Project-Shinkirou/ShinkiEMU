---
title: FlyingShine DSF
description: Format recognition, platform support, save layout, and native runtime behavior for ShinkiEMU's first-party FlyingShine DSF core.
---

# FlyingShine DSF

`plugin_id: shinki.emu.flyingshine-dsf` · Engine family: FlyingShine DSF (`flyingshine-dsf`)

This is a first-party core maintained by the ShinkiEMU team in a standalone repository: [Project-Shinkirou/shinki-emu-flyingshine-dsf](https://github.com/Project-Shinkirou/shinki-emu-flyingshine-dsf).

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: shinki.emu.flyingshine-dsf` · Display name `FlyingShine DSF` · Engine family `flyingshine-dsf` |
| Source & manifests | Standalone first-party repository [Project-Shinkirou/shinki-emu-flyingshine-dsf](https://github.com/Project-Shinkirou/shinki-emu-flyingshine-dsf); build and packaging declarations in [`build/cores.toml`](../../../build/cores.toml) |
| License | `GPL-3.0-only`; bundled Noto Sans SC font under the SIL OFL |
| Desktop | Windows x64 standalone package; other desktop targets have no published package |
| Android | Not supported |
| iOS | Not supported |
| OpenHarmony | Not supported |

## Formats and recognition

Manager scans for a root-level `script.pd` (case-insensitive) and validates its `PackOnly` / `PackPlus` header, entry count, and `0x30`-byte entry index bounds without decoding packaged resources. Detection reports `packonly` or `packplus` as the format ID. The core reads the companion `cg.pd`, `cgx.pd`, `bgm.pd`, `se.pd`, and `voice.pd` packs when present.

The selected core executes the original `.dsf` text scripts and validates the actual script, image, audio, and video resources at launch. A directory match only confirms a structurally valid `script.pd`; it does not establish compatibility with every release or localization variant. Commercial game files must be supplied by the user.

## Native behavior and saves

The core implements the FlyingShine DSF text-script VM, 800×600 presentation, layer and text-window commands, menu screens, Ogg audio playback, and AVI movie playback through CoreKit. Headless runs support the clocked `nullaudiodevice` output.

Saves preserve the VM position, call stack, script variables, layers, text page, window style, and BGM. Native slot files follow the original layout: `player000.dat` is the auto-save, `player001.dat`–`player100.dat` are manual slots 01–100, and `player101.dat` is the quick slot. The core also mirrors slots under `<game>/.shinki/flyingshine/` and imports or updates original `global.dat` and `omake.dat` records while preserving unrelated entries.

Headless validation on the CARNIVAL GBK sample covers boot, title and scenario screens, text advance, slot save/load restoration, and original-format slot numbering. Japanese original releases, other platforms, and physical audio output remain unvalidated.

## Licensing and notices

The core is released under `GPL-3.0-only` and packages its license text, bundled Noto Sans SC OFL notice, third-party notices, and pinned source record. See [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
