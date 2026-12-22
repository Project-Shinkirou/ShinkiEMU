---
title: Leaf / whitealbum2-Android
description: Format recognition, platform support, and licensing for the experimental native Leaf core (whitealbum2-Android).
---

# Leaf / whitealbum2-Android

`plugin_id: whitealbum2-Android` · Engine family: Leaf (`leaf`) · Display name: `Leaf native (experimental)`

This external core is based on [dorakyuraduang/whitealbum2-Android](https://github.com/dorakyuraduang/whitealbum2-Android) and integrated into ShinkiEMU C ABI v3 through the adapter repository [Project-Shinkirou/shinki-leaf](https://github.com/Project-Shinkirou/shinki-leaf).

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: whitealbum2-Android` · Display name `Leaf native (experimental)` · Engine family `leaf` |
| Source & version | Upstream [dorakyuraduang/whitealbum2-Android](https://github.com/dorakyuraduang/whitealbum2-Android/tree/bf4c1b400962baff13213395f23c668dff7fa60c) (`main` @ `bf4c1b40`) · [Project-Shinkirou/shinki-leaf](https://github.com/Project-Shinkirou/shinki-leaf/tree/093725ab2e317f9b118d914f4e54cabfa1bd3c53) (`main` @ `093725ab`, `release_sequence = 6`); pinned revisions in [`build/core-producers.toml`](../../../build/core-producers.toml) and [`build/cores.toml`](../../../build/cores.toml) |
| License | `MIT` (shipped with upstream and third-party component notices) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | Build targets include `aarch64` and `x86_64`; [`build/cores.toml`](../../../build/cores.toml) does not yet declare an `android_dynamic` admission policy, so Android Manager dynamic-core admission is not yet open |
| iOS | Not currently supported (no signed iOS Manager Framework) |
| OpenHarmony | Not currently supported (no signed OpenHarmony Manager core) |

## Formats and recognition

To recognize Leaf titles, Manager inspects only root-level `KCAP` or `LAC` (`LAC\0`) archives in the candidate directory, verifies valid index-entry bounds, and checks that the archive contains at least one non-empty `.bnr` and `.txt` scenario pair sharing the same stem (filenames and extensions are matched case-insensitively; recognition format ID: `leaf.bnr`).

Recognition does not rely on executable filenames or title whitelists. Archive reading, script decoding, and startup asset validation are performed by the selected core at launch.

## Experimental status and limits

This core is experimental (shown in the UI as `Leaf native (experimental)`, `release_sequence = 6`). A directory match confirms only a structurally valid Leaf scenario archive and does not imply that a specific release, route, movie, or save-file exchange has passed acceptance. Keep an independent backup of original game files and existing saves before use.

## Upstream attribution and licensing

The core itself is licensed under `MIT`. Distribution packages retain `LICENSE`, `NOTICE.md`, `THIRD_PARTY_NOTICES.md`, and `MODIFICATIONS.md` from the adapter repository, along with notices for the bundled third-party components:

- `stb_vorbis` (`third_party/stb/README.md`, `stb_vorbis.c`)
- `wa2_subtitles` and its font notice (`third_party/wa2_subtitles/LICENSE`, `FONT-NOTICE.txt`)
- `SDL 2.32.10` (`tools/SDL-release-2.32.10/LICENSE.txt`)
- `shinki-emu-abi` (`MIT OR Apache-2.0`)

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
