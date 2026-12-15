---
title: ShinkiEMU Documentation
description: Complete ShinkiEMU documentation hub for visual novel players, community contributors, patch authors, and developers.
---

# ShinkiEMU Documentation

ShinkiEMU pairs a cross-platform library **Manager** with modular **native engine cores** so visual novels run natively on modern computers and phones. Manager handles library organization, automatic detection of 100 engine families, core installation, metadata sync, store downloads, real-time LLM translation, pure-WGSL GPU upscaling, and sandboxed Luau patches, while each core preserves its original engine's VM, rendering, audio, menus, and save behavior. Shared runtime libraries come from our sister project [RoukakuEngine](https://github.com/Project-Shinkirou/RoukakuEngine).

Open [Web Manager](https://project-shinkirou.github.io/shinkiemu/manager/stable/) in desktop Chrome or Edge. In **Cores**, install a compatible Web core, then select the game folder in **Library**. The browser starts without cores and cannot load desktop libraries.

## Start Here (Players)

- [Quick Start](quick-start.md): Download Manager, skip locale-emulator hassles, add games, install cores, and start playing in 3 minutes.
- [User Guide](user-guide.md): Library search & filters, core management, in-game menu & controller mapping, Steam/DLsite downloads, real-time AI translation, Anime4K/Real-ESRGAN/FSR filters, Luau patches, and original save compatibility.
- [Mobile Play & Core Assembly Guide](mobile-guide.md): Prepare PC visual novels for Android, iOS, and OpenHarmony, avoid Shift-JIS filename mojibake, configure storage permissions, and assemble mobile cores with `shinki-pack` or GitHub Actions.
- [Troubleshooting & FAQ](troubleshooting.md): Missing games, tofu/garbled text, controls & black screens, live translation, Linux AppImage runtime libraries, Android permissions, DLsite diagnostics, and safe log redaction.

## Community & Contributing

- [Player Community Guide](community-guide.md): **No coding or Git required!** Wish for games in 1 minute, submit compatibility reports straight from Manager, choose accurate grades, report bugs safely, and help translate in the browser.
- [Contributing Guide](contributing.md): AI-assisted participation, 4-tier contribution ladder, UI translations (`.po`), cross-repo PR routing, attribution rules, and licensing/data boundaries.
- [Metadata & Patches](metadata.md): Compatibility report standards, Luau patch submission, maintainer intake review, and `v1`/`v2`/`v3` snapshot architecture.
- [GitHub Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions): Ask questions, share filter chains and translation prompts, and exchange tips.

## Patch Authors & Developers

- [Architecture & Codebase Guide](architecture.md): Cross-repository ecosystem, all 21 Cargo workspace crates, and development entry points for Slint UI, engine detection (`shinki-emu-probe`), filters, translation, and store providers.
- [Build from Source](build-and-release.md): Cargo commands, pinned toolchains, vcpkg/CoreKit setup, and platform prerequisites (Windows, Linux, macOS, Android, iOS, OpenHarmony).
- [Core Development & Engine Porting Guide](core-development.md): Build a new standalone core from scratch with ShinkiEMU CoreKit (`tilefix` walkthrough) or adapt an existing open-source engine, plus acceptance gates.
- [Core ABI & SDK](core-abi.md) · CoreKit ABI v4 · Capability negotiation, sessions and packages
- [Luau Patch Authoring & Sandbox API](patch-authoring.md): Complete `ctx.*` sandbox reference for translators and patch authors, capability checks, `qlie-overlay` walkthrough, and local CLI testing.
- [Headless Runner & UI Captures](headless.md): `shinki-emu-headless` frame acceptance, input replay, null audio, pixel baseline comparison, and Manager light/dark trilingual UI screenshots.
- [CLI & Environment Variable Reference](cli-reference.md): Full command reference for `shinki-emu-manager`, `shinki-emu-headless`, `shinki-pack`, and `cargo xtask`, plus environment variables and data directories across all 6 platforms.
- [Release Runbook](release-runbook.md): Packaging, signing, 0-core mobile base bundles and two-stage releases, external core versioning, and historical deliveries.

## Core Concepts & Per-Core Notes

In ShinkiEMU, an **engine family** is the original engine or format family, a **core** is one concrete implementation of that engine, and **`plugin_id`** is the case-sensitive identifier used for installation, core catalogs, and compatibility reports (for example, `shinki.emu.musica` and `ReMinori` belong to the Musica family but keep independent runtimes, configs, and saves).

### First-Party Cores

- [Shinki Musica](cores/shinki-emu-musica.md) (`shinki.emu.musica` · Musica)
- [Shinki CMVS](cores/shinki-emu-cmvs.md) (`shinki.emu.cmvs` · CMVS)
- [Shinki ADV32](cores/shinki-emu-adv32.md) (`shinki.emu.adv32` · CIRCUS ADV32)
- [Shinki Lucifen](cores/shinki-emu-lucifen.md) (`shinki.emu.lucifen` · Lucifen)
- [LUCA System](cores/shinki-emu-luca.md) (`shinki.emu.luca` · LUCA System)
- [FlyingShine DSF](cores/flyingshine-dsf.md) (`shinki.emu.flyingshine-dsf` · FlyingShine DSF)

### Third-Party Adapter Cores

- [RFVP](cores/rfvp.md) (`rfvp` · FVP) · [Siglus](cores/siglus-rs.md) (`siglus_rs` · SiglusEngine) · [Art3m1s](cores/art3m1s-core.md) (`art3m1s-core` · Artemis) · [Sena](cores/sena-rs.md) (`sena-rs` · SoftPAL) · [ethornell-rs](cores/ethornell-rs.md) (`ethornell-rs` · BGI / Ethornell)
- [KiriKiri2](cores/kirikiroid2-web.md) (`kirikiroid2-web` · KiriKiri) · [KrKr2](cores/krkr2.md) (`krkr2` · KiriKiri mobile) · [ReMinori](cores/reminori.md) (`ReMinori` · Musica) · [cmvs-rs](cores/cmvs-rs.md) (`cmvs-rs` · CMVS / CVNS)
- [impacto](cores/impacto.md) (`impacto` · MAGES.) · [Ren’Py](cores/renpy.md) (`renpy` · Ren’Py) · [whitealbum2-Android](cores/whitealbum2-android.md) (`whitealbum2-Android` · Leaf)
- [CrySirror](cores/crysirror.md) (`CrySirror` · multi-engine library exposing 33 logical cores including QLIE, AVG32, RealLive, CatSystem2, and NScripter)

Live core releases appear in the [Core Catalog](https://project-shinkirou.github.io/en/shinkiemu/cores/), and per-game test results live in the [Compatibility Catalog](https://project-shinkirou.github.io/en/shinkiemu/compatibility/).
