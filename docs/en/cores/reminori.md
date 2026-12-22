---
title: ReMinori
description: Formats, platform support, native behavior, and save interoperability of ReMinori.
---

# ReMinori

`plugin_id: ReMinori` · Engine family: Musica (`musica`)

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: ReMinori` · Display name `ReMinori` · Engine family `musica` |
| Source & version | Upstream [luoyily/ReMinori](https://github.com/luoyily/ReMinori/tree/79b00990324404bfbd496e7fa76c690cf040f744) (`main` @ `79b00990`) · [Project-Shinkirou/ReMinori](https://github.com/Project-Shinkirou/ReMinori/tree/c13bd91b2c7c63dcd791cc71613fee649889fc06) (`shinki` @ `c13bd91b`, `release_sequence = 4`); pinned revisions in [`build/core-producers.toml`](../../../build/core-producers.toml) and [`build/cores.toml`](../../../build/cores.toml) |
| License | `AGPL-3.0-only` (retains `LICENSE`, `MODIFICATIONS.md`) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | Not currently supported (the ReMinori adapter build script does not yet support Android) |
| iOS | Bundled with iOS Manager as a signed Framework (standalone core packages are not supported) |
| OpenHarmony | Not currently supported (native OpenHarmony host and core adapter not yet implemented) |

## Formats

ReMinori is an independent Musica implementation. Its native PAZ reader supports versions 0/1/2 with per-role keys, transforms, and zlib entries. A private `shinki.emu.musica.keys.v2` profile may specify archive parameters; when omitted, upstream retail CD-ROM parameters apply. Script decoding strictly compares CP932/GBK validity and rejects any remaining invalid bytes.

## Native behavior and limits

The adapter retains the original VM/IR, GPU composition, CPAL mixer, Media Foundation video, menus, and save implementation. It publishes top-down BGRA8 CPU leases at the native 1024×640 raster; render extent is not adjustable. Three reusable CPU slots protect retained frames while native execution continues.

When embedded in ShinkiEMU, ReMinori uses `<game>/userdata/`, matching upstream's `userdata/` beside its executable. If that directory cannot be created or written, it falls back to upstream's `Documents/eden/userdata/`. ReMinori stores `edenNNNN.sav` along with `edenNNNN.png` thumbnails, `edenPMNNNN.sav` quick saves, encrypted/compressed `system.dat` progress, `settings.tsv`, `readflags.bin`, and `cgseen.tsv` there. Decoded movies use upstream's cache at `<OS cache dir>/eden/movies/`.

Pure CP932 saves preserve the native format. With GBK scripts, ReMinori uses its UTF-8 port save container to preserve dialogue and comments; do not assume those saves can be read by original *eden\**. Failed audio devices do not silently fall back to diagnostic NullAudio, and native modal dialogs require functioning typed host services.

The original Windows *eden\** executable stores saves under `Documents\minori\<title>\` (or `Documents\minori\eden (English edition)\` for the English edition). To use them in ReMinori, copy `edenNNNN.sav`, `edenNNNN.png`, and `system.dat` into the active `userdata/` directory; to return compatible retail-format saves to original *eden\**, copy them in reverse. Back up both directories first and do not overwrite existing files.

If you manually selected a `save_directory` in beta.1/beta.2, copy its files into the active `userdata/` directory by hand without overwriting existing files.

This *eden\**-oriented implementation does not extend automatically to every minori title or release. It does not replace the executor of [the first-party Musica core](shinki-emu-musica.md), and both keep independent configuration and save identities. ReMinori retains upstream `AGPL-3.0-only` obligations.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
