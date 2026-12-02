# Origins

ShinkiEMU starts a clean Git history. Its initial code and data were migrated from earlier repositories by the same authors, where the original histories remain preserved.

## Initial Migration Sources

| Source | Revision | Scope |
| :--- | :--- | :--- |
| https://github.com/2018wzh/AstraEngine (`master`) | `1576884396ce7803c267dbc5119135cc7eb6a715` | `Emulator/` lifted to the repository root (`Source/`, `Assets/Effects`, `Platforms/`, `Schemas/`), `Tools/AstraEMU` research scripts → `Tools/Research`, FFmpeg vcpkg manifest → `build/vcpkg/ffmpeg` |
| same repository, branch `codex/cmvs-independent-host-20261011` | `8b6a31f6123ec14cfb9236ee3b7c9095b7c8ce66` (+ uncommitted `scene.rs`/`session.rs` on 2026-10-23) | Initial CMVS core (`shinki-emu-cmvs`, later moved to its own core repository) |
| same repository, branch `emu/reminori-impacto-20261023` | `54306c903954dadca7d3d65de486a1736bff40e3` | ReMinori & impacto integration, Metadata core registration |
| same repository, branch `emu/renpy-embed` | `39c81a31be241965866dff146f56616f1e873846` | Ren'Py integration, pickle/RPA support in `shinki-emu-patch` |
| https://github.com/2018wzh/AstraEMU-metadata (`cores/renpy-20261023`) | `cdf46716b30d35c0ea1ec46b310dec48748e5c5d` | `Metadata/` (imported as a plain directory) |
| AstraEngine `Examples/NativeVN/Assets/Fonts`, `Engine/Fixtures/PublicDomainFonts` | as above | `Assets/Fonts` (Noto Sans JP/SC, SIL OFL 1.1) |
| https://github.com/Project-Shinkirou/Project-Shinkirou.github.io (`main`) | `59853af07f2a6ed32bc21b4ab6d014287f8f3814` | `docs/assets/readme-banner-{dark,light}.png`, rendered from the portal's `MirageScene.astro` night scene, `theme.css` tokens, and `LogoMark.astro` mark |
| https://github.com/Shizuku-in/cmvs-rs (`main`) | `b9fed68ba05f80444338331bb3999f14c8f4f976` | External CMVS/CVNS core `cmvs-rs` alongside `shinki.emu.cmvs`; fork `Project-Shinkirou/cmvs-rs` (`shinki` branch, adapter pin `b8de741dca3737d03351a5a45531616dff7ea39a`). Copyright 2026 gkouen, MIT OR Apache-2.0; third-party MIT work attributed to X'moe in upstream notices. |

## Core Repositories & Architecture Notes

- **Standalone core repositories**: Engine cores live in dedicated organization repositories or forks that preserve upstream history and attribution. This repository tracks their reviewed producer commits in [`build/core-producers.toml`](build/core-producers.toml) and target/policy metadata in [`build/cores.toml`](build/cores.toml), without using Git submodules.
- **Independent KiriKiri cores**: The `krkr2` core uses [2468785842/krkr2](https://github.com/2468785842/krkr2) at `dca7264572a63e753c1b07ca7053513d1751ce70`, hosted at [Project-Shinkirou/krkr2](https://github.com/Project-Shinkirou/krkr2/tree/shinki). Its adapter ports the MIT OR Apache-2.0 embedding seams from the organization's `kirikiroid2-web` fork to KrKr2's modular engine. Both cores keep separate IDs, VM implementations, and native symbol closures.
- **Identifier rename & save isolation**: All first-party identifiers were renamed (`astra-emu-*` → `shinki-emu-*`, `astra_emu_query` → `shinki_emu_query`, `astra.emu.*` → `shinki.emu.*`, shared crates `astra-*` → `roukaku-*` from [RoukakuEngine](https://github.com/Project-Shinkirou/RoukakuEngine)). Data directories, packages, caches, and saves written by AstraEMU are not read by ShinkiEMU; original game saves remain untouched.
