---
title: cmvs-rs
description: Upstream coverage, platform support, configuration, and host limits of the external CMVS/CVNS core.
---

# cmvs-rs

The fork tag `snapshot-7887d98425ad-shinki-5` uses an untagged upstream snapshot. v0.2.2 is the upstream baseline only. Settings and saves are separate from ShinkiEMU CMVS.

`plugin_id: cmvs-rs` · Engine family: CMVS / CVNS (`cmvs`)

This external core integrates [Shizuku-in/cmvs-rs](https://github.com/Shizuku-in/cmvs-rs) through the adapter repository [Project-Shinkirou/cmvs-rs](https://github.com/Project-Shinkirou/cmvs-rs/tree/shinki). It coexists with ShinkiEMU's first-party [`shinki.emu.cmvs`](shinki-emu-cmvs.md); selecting one does not replace or configure the other. Their VM, renderer, compatibility scope, and save policies are independent.

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: cmvs-rs` · Display name `cmvs-rs` · Engine family `cmvs` |
| Source & version | Upstream [Shizuku-in/cmvs-rs](https://github.com/Shizuku-in/cmvs-rs/tree/7887d98425ad15e22f993111d293fbc7a41ab54c) (`main` @ `7887d984`) · Adapter [Project-Shinkirou/cmvs-rs](https://github.com/Project-Shinkirou/cmvs-rs/tree/b6b8e76a154f2e4d1681eef6d98732e6d7f9b599) (`shinki` @ `b6b8e76a`, `release_sequence = 5`); pinned revisions in [`build/core-producers.toml`](../../../build/core-producers.toml) and [`build/cores.toml`](../../../build/cores.toml) |
| License | `MIT OR Apache-2.0` (retains `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD_PARTY_NOTICES.txt`, `MODIFICATIONS.md`) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | Not currently supported (`cmvs-desktop` and `cmvs-audio` native backends lack Android Activity and audio lifecycle support) |
| iOS | Not currently supported (`cmvs-native` lacks iOS font hosting, native audio, and session lifecycle support) |
| OpenHarmony | Not currently supported (`cmvs-audio` lacks an OHAudio backend, and the adapter lacks OpenHarmony lifecycle support) |

The standalone adapter pins the upstream engine crates directly. A Windows headless smoke test opened *Amatsutsumi* and captured nonblank frames. Full-route and cross-platform compatibility remain unverified.

## Coverage

Only upstream-registered CMVS/CVNS releases are supported. See the [upstream game registry](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/crates/cmvs-profile-research/profiles/games.txt) and [upstream status report](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/docs/games/README.md) for specific release versions, format branches, and runtime limits. A PS2A probe match indicates only that engine data was found, not that the release is supported or playable. Upstream rejects unregistered data or executables at open; the adapter keeps that check and adds no title whitelist.

Open maps upstream `UnknownGame` and `UnknownBinary` to `NO_MATCH`. I/O, missing-resource, and decoding failures remain `CORE_ERROR`.

The worker thread reuses the upstream runtime, CPU compositor, and native audio. Published frames remain valid after core close until released by the host.

## Configuration and saves

- `encoding`: Defaults to `auto`, checking `encoding.txt`, `conversion.json`, and the script in order before falling back to Shift-JIS. Explicit values are `shift-jis`, `gbk`, and `utf-8`.
- `profile`: Optional upstream engine profile override for research; leave empty to use upstream detection.
- `font` and `font-face`: Select a font file and face index. When left empty, system fonts are chosen—preferring Simplified Chinese for GBK and Japanese otherwise. If no usable font is found, the adapter logs a warning and continues.
- `user-data-dir`: Optional upstream user data directory outside the game directory; defaults to empty. Passed verbatim to upstream without adding a managed save root or redirecting into `.shinki`. When unset, upstream's write/save barriers stay active. The adapter never migrates or overwrites existing saves.
- `block-unreviewed` / `block-presumed`: Upstream command gates, both `false` by default. Allowing a command does not establish compatibility.

## Host ABI limits

C ABI v3 has no custom cursor bitmap, monitor enumeration/selection, or aspect/filter policy fields. Cosmetic cursor shape requests keep the Host default cursor and emit one diagnostic; other unavailable requests return `UNSUPPORTED` with the missing capability in the error. Dialogs use the host window service and can be cancelled; a headless host never invents a user choice. The core creates no native game window.

The adapter preserves upstream save formats and licensing notices. [`build/core-producers.toml`](../../../build/core-producers.toml) pins the adapter commit, and the [adapter lockfile](https://github.com/Project-Shinkirou/cmvs-rs/blob/shinki/Cargo.lock) pins the engine sources.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).
