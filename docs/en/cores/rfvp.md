---
title: RFVP
description: Formats, platform support, native behavior, and save paths of the RFVP (FVP engine) core.
---

# RFVP

`plugin_id: rfvp` · Engine family: FVP (`fvp`)

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: rfvp` · Display name `RFVP` · Engine family `fvp` |
| Source & version | Upstream [xmoezzz/rfvp](https://github.com/xmoezzz/rfvp/tree/1f0c2795f26e3a7d705980f7de2a8891a513281c) (`main` @ `1f0c2795`) · [Project-Shinkirou/rfvp](https://github.com/Project-Shinkirou/rfvp/tree/9c4bfc773009fbfb97942030dac1d9bbbfb182e5) (`shinki` @ `9c4bfc77`, `release_sequence = 7`); pinned revisions in [`build/core-producers.toml`](../../../build/core-producers.toml) and [`build/cores.toml`](../../../build/cores.toml) |
| License | `MPL-2.0` (retains `LICENSE`, `crates/shinki-emu-rfvp/THIRD_PARTY_NOTICES.md`, `crates/shinki-emu-rfvp/MODIFICATIONS.md`) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | `aarch64` / `x86_64` (standalone dynamic core; `android_dynamic`: `minimum_release = 4`, `requires_context = true`) |
| iOS | Bundled with iOS Manager as a signed Framework (standalone core packages are not supported) |
| OpenHarmony | Not currently supported (RFVP's kira audio via cpal selects ALSA on `aarch64-unknown-linux-ohos` without an OHAudio backend, and the MP4 movie path via `video-sys` depends on GStreamer under `target_os = "linux"`) |

## Formats

FVP uses HCB bytecode. The first little-endian u32 is the system-descriptor offset, and code begins at byte 4 rather than after a magic string. The descriptor supplies the entry point, global variables, and syscall table. Length-prefixed C strings count their terminating NUL in the length; encoding is chosen explicitly in core configuration.

## Native behavior and limits

The fork retains its App, VM, GPU renderer, device audio, and saves. The adapter delivers final scenes through immutable CPU leases; Manager does not reimplement syscalls or drive a host tick. Translations are written directly into HCB and read by the ordinary script reader under an explicit encoding; external translation tables and runtime replacement have been removed. `font_path` selects the preferred native primary font consistently for names, dialogue, ruby, and native UI. Movie/BGM ASS mappings retain explicit fonts and original media clocks.

Native conversion profiles declare `required_capabilities:192` at the top level, requiring `CAP_NATIVE_SCRIPT_IDENTITY` (64) and `CAP_CONFIGURED_FONT_PRIORITY` (128) on the actual core. Manager verifies the loaded core's descriptor before accepting or launching this profile; if capabilities are missing, it rejects the launch and requires a core update rather than guessing support from a font file or config key name. Legacy profiles without declared requirements keep their existing behavior.

On Android, RFVP is distributed as a standalone dynamic core package and loaded at runtime (`android_dynamic` requires release sequence ≥ 4 and binds the application context via `shinki.emu.android_context`), rather than being statically linked into the Manager APK. Native WMV decoding uses the Rust API with optional `c-abi` exports disabled.

WMV/ASF/WMA playback uses the fork's native movie and decoder paths. Requested native fonts and game resources remain real inputs; recognizing an HCB file does not establish full syscall coverage or compatibility across all releases.

## Save paths and format

The original RFVP engine stores numbered saves at `<game>/save/sNNN.bin` and global HCB data at `<game>/save/save.bin` (`crates/rfvp/src/script/global.rs:134-136` and the `setsumei/` reverse-engineering notes). The fork's `SaveItem` appends its own runtime-state block after the original header, and its global file wraps `GlobalSaveDataV1` in an `RFVG` envelope, so neither file is a byte-level implementation of the original format. The fork keeps its own filenames, `<game>/save/rfvp_sNNN.bin` and `<game>/save/rfvp_global.bin`, while retaining a compatibility path to read older `<game>/save/sNNN.bin` files; these belong to the game directory and are not migrated into `.shinki`.

Sakura conversion recipe 2 outputs native GBK literals covering names, ruby, and long lines, preferring a locally supplied HanaMinA font. Growing literals use standard `Jmp`/`PushString` code islands so original instruction, call, and thread-entry PCs stay unchanged, while the new literal addresses create a new read identity. The output `shinki-native-script.json` holds only `version=1` and the full HCB SHA-256—never translated text or PC mappings. After verifying it against the loaded HCB, RFVP isolates this converted output's saves and read state under `<game>/.shinki/rfvp/<hash>/save`; mismatches fail startup explicitly. Unmarked games keep the paths above. Do not reuse saves or read history from older Japanese or external-table editions. Convert into a separate output directory and keep original data intact; fonts and subtitles remain private local inputs under their existing copyright and license terms.

The same GBK setting also decodes BIN resource names. The recipe transcodes standard archive name tables from CP932 to GBK, requiring unchanged encoded byte lengths, unique native lookup names, and valid entry and payload bounds; data offsets, sizes, and payload bytes remain untouched. Unrepresentable names, length changes, or name collisions fail conversion. The chosen HanaMinA bytes match the [public Hanazono font](https://github.com/googlefonts/chinese/tree/gh-pages/fonts/HanaMin), dual-licensed under the [Hanazono Font License / SIL OFL](https://github.com/googlefonts/chinese/blob/gh-pages/fonts/HanaMin/LICENSE.txt); other private patch fonts keep their own terms and are not redistributed with the source.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
