<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-banner-dark.png">
  <img src="docs/assets/readme-banner-light.png" alt="ShinkiEMU — Cross-platform library manager and native cores for visual novels">
</picture>

# ShinkiEMU

**One native home for your visual novel library — across desktop and mobile.**

[![Release](https://img.shields.io/github/v/release/Project-Shinkirou/ShinkiEMU?include_prereleases&sort=date&label=release&color=0284c7)](https://github.com/Project-Shinkirou/ShinkiEMU/releases)
[![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-0f244d)](LICENSE-MIT)
[![Discussions](https://img.shields.io/github/discussions/Project-Shinkirou/ShinkiEMU?color=d97706)](https://github.com/Project-Shinkirou/ShinkiEMU/discussions)

English · [简体中文](README.zh-CN.md) · [日本語](README.ja.md)

[Portal](https://project-shinkirou.github.io/en/shinkiemu/) · [Download](https://project-shinkirou.github.io/en/shinkiemu/#download) · [Compatibility](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) · [Cores](https://project-shinkirou.github.io/en/shinkiemu/cores/) · [Patches](https://project-shinkirou.github.io/en/shinkiemu/patches/) · [Docs](docs/en/index.md) · [Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions)

</div>

---

ShinkiEMU is a cross-platform library manager and modular native runtime host for visual novels. Organize local games, install native engine cores on demand, fetch Bangumi & VNDB metadata, download owned PC titles, and apply sandboxed community patches — all in one place.

> [!IMPORTANT]
> **Free & Open Source · Active Beta**
> - **ShinkiEMU is 100% free and open source.** Download it only from our [official portal](https://project-shinkirou.github.io/en/shinkiemu/#download) or [GitHub Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases). If you paid someone for this software, request a refund and report the seller.
> - Detecting an engine does not guarantee a title is playable end-to-end. Check the [Compatibility Catalog](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-game, per-platform test reports.

## Highlights

- **Modular Native Cores** — Each core preserves the original engine's VM, rendering, audio, menus, and save behavior. Desktop and Android install verified core packages on demand; iOS and OpenHarmony load signed cores bundled with the app.
- **Unified Library & Metadata** — Automatically detects game engines in local folders, looks up artwork and metadata from Bangumi & VNDB, and offers a trilingual UI (English, Simplified Chinese, Japanese) with light and dark themes.
- **Built-in Store Downloads** — Sign in directly to **Steam** or **DLsite** inside Manager to download PC titles you own, with incremental updates and file verification for Steam. Credentials stay strictly in your OS secret store. *(DMM GAMES/FANZA currently supports sign-in only.)*
- **Sandboxed Luau Patches** — Apply reviewed localization or compatibility recipes from the [Patch Library](https://project-shinkirou.github.io/en/shinkiemu/patches/) or load local `.luau`/ZIP scripts. By default, patches write to a new directory leaving your original game untouched; in-place mode keeps hash-verified backups for one-click restore.

## Preview

<table>
  <tr>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/shots/dark/library-en.webp">
        <img src="docs/assets/shots/light/library-en.webp" alt="ShinkiEMU Manager library view">
      </picture>
    </td>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/shots/dark/cores-en.webp">
        <img src="docs/assets/shots/light/cores-en.webp" alt="ShinkiEMU Manager core catalog view">
      </picture>
    </td>
  </tr>
  <tr>
    <td align="center"><sub>Game Library &amp; Launch</sub></td>
    <td align="center"><sub>Modular Core Catalog</sub></td>
  </tr>
</table>

See more screenshots (Patches, Settings, and light/dark themes) on the [ShinkiEMU Portal](https://project-shinkirou.github.io/en/shinkiemu/).

## Quick Start

1. **Download** Manager for your platform from the [Portal](https://project-shinkirou.github.io/en/shinkiemu/#download) or [GitHub Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases).
2. **Add your games** — Open Manager and click **Add folder**, or sign in under **Download** to fetch owned PC titles. Linux users should install the [runtime libraries](docs/en/troubleshooting.md#linux-runtime-libraries) first.
3. **Install a core and play** — Open **Cores** to install the matching engine core (on desktop and Android), then return to your library and press **Play**.

Read the [3-Minute Quick Start](docs/en/quick-start.md) or full [User Guide](docs/en/user-guide.md) for details on saves, store logins, and patches.

## Supported Platforms & Cores

ShinkiEMU supports **Windows x64**, **Linux x64**, **macOS (Apple Silicon & Intel)**, **Android 9+**, **iOS** (test builds), and **OpenHarmony** (experimental), spanning **13 engine families** and **16 native cores**. See [`build/cores.toml`](build/cores.toml) for the authoritative per-target build inventory and policies.

<details>
<summary><strong>Current core matrix (Manager 0.4.1 &amp; active source)</strong></summary>

| Engine Family | Core | Windows | Linux | macOS | Android | iOS |
|---|---|---|---|---|---|---|
| FVP | [`rfvp`](docs/en/cores/rfvp.md) | ✓ | ✓ | ✓ | Dynamic | Framework |
| SiglusEngine | [`siglus_rs`](docs/en/cores/siglus-rs.md) | ✓ | ✓ | ✓ | Dynamic | Framework |
| Artemis | [`art3m1s-core`](docs/en/cores/art3m1s-core.md) | ✓ | ✓ | ✓ | Dynamic | — |
| Musica | [`shinki.emu.musica`](docs/en/cores/shinki-emu-musica.md) | ✓ | ✓ | ✓ | Dynamic | Framework |
| Musica | [`ReMinori`](docs/en/cores/reminori.md) | ✓ | ✓ | ✓ | — | Framework |
| CMVS | [`shinki.emu.cmvs`](docs/en/cores/shinki-emu-cmvs.md) | ✓ | ✓ | ✓ | Dynamic | Framework |
| CMVS / CVNS | [`cmvs-rs`](docs/en/cores/cmvs-rs.md) | ✓ | ✓ | ✓ | — | — |
| KiriKiri | [`kirikiroid2-web`](docs/en/cores/kirikiroid2-web.md) | ✓ | ✓ | ✓ | Dynamic | — |
| KiriKiri | [`krkr2`](docs/en/cores/krkr2.md) | — | — | — | Dynamic | Framework |
| MAGES. | [`impacto`](docs/en/cores/impacto.md) | ✓ | ✓ | ✓ | Dynamic | — |
| Ren'Py | [`renpy`](docs/en/cores/renpy.md) | ✓ | ✓ | ✓ | Dynamic | — |
| SoftPAL | [`sena-rs`](docs/en/cores/sena-rs.md) | ✓ | ✓ | ✓ | — | Framework |
| BGI / Ethornell | [`ethornell-rs`](docs/en/cores/ethornell-rs.md) | ✓ | ✓ | ✓ | Dynamic | Framework |
| ADV32 | [`shinki.emu.adv32`](docs/en/cores/shinki-emu-adv32.md) | ✓ | ✓ | ✓ | Dynamic (ARM64) | — |
| Lucifen | `shinki.emu.lucifen` | ✓ | ✓ | ✓ | Dynamic | — |
| Multiple engines | [`CrySirror`](docs/en/core-abi.md) | ✓ | ✓ | ✓ | Dynamic | — |
| Leaf | `whitealbum2-Android` | ✓ | ✓ | ✓ | ✓ | — |

- **✓** = standalone desktop/Android build target; **Dynamic** = verified dynamic core ZIP admitted by Android Manager (`android_dynamic`); **Framework** = independently signed iOS Framework bundled with Manager. OpenHarmony ships experimental builds with Musica.

</details>

<details>
<summary><strong>Technical format &amp; save details by core</strong></summary>

| Core | Engine Family | Primary Formats &amp; Scope |
|---|---|---|
| [`rfvp`](docs/en/cores/rfvp.md) | FVP | HCB bytecode |
| [`siglus_rs`](docs/en/cores/siglus-rs.md) | SiglusEngine | `Scene.pck` scene packages |
| [`sena-rs`](docs/en/cores/sena-rs.md) | SoftPAL | `SCRIPT.SRC` bytecode and `.DAT` tables (native and Steam releases of Koikake) |
| [`ethornell-rs`](docs/en/cores/ethornell-rs.md) | BGI / Ethornell | BCS scenarios, BP system programs, and DSC-compressed archive entries |
| [`ReMinori`](docs/en/cores/reminori.md) | Musica | PAZ archives (built around eden*) |
| [`shinki.emu.musica`](docs/en/cores/shinki-emu-musica.md) | Musica | PAZ archives and SC scripts; native and game-local generic saves |
| [`art3m1s-core`](docs/en/cores/art3m1s-core.md) | Artemis | `system.ini`, PFS (PF6/PF8) archives, and `.pfs.NNN` patch volumes |
| [`renpy`](docs/en/cores/renpy.md) | Ren'Py | Official Ren'Py 8.5.3 runtime |
| [`shinki.emu.cmvs`](docs/en/cores/shinki-emu-cmvs.md) | CMVS | CPZ5 archives and PS2A scripts |
| [`cmvs-rs`](docs/en/cores/cmvs-rs.md) | CMVS / CVNS | [Upstream-registered releases](https://github.com/Shizuku-in/cmvs-rs/blob/b9fed68ba05f80444338331bb3999f14c8f4f976/crates/cmvs-core/profiles/games.txt); coexists with Shinki CMVS |
| [`kirikiroid2-web`](docs/en/cores/kirikiroid2-web.md) | KiriKiri | XP3 archives and KAG/TJS scripts |
| [`krkr2`](docs/en/cores/krkr2.md) | KiriKiri | Independent native C++ core; XP3 archives and KAG/TJS scripts |
| [`impacto`](docs/en/cores/impacto.md) | MAGES. | MAGES. SC3 scripts with per-game configuration |
| [`shinki.emu.adv32`](docs/en/cores/shinki-emu-adv32.md) | ADV32 | Native ADV32 engine implementation |

External cores follow upstream save locations and formats. Files written by ShinkiEMU itself always stay inside `<game>/.shinki/`. Close any running game before backing up or exchanging saves.

</details>

## Architecture & Ecosystem

ShinkiEMU separates the **Manager & tooling** from **engine cores** so each core can evolve, build, and ship independently over a stable C ABI v3 contract:

```mermaid
flowchart LR
  Manager["ShinkiEMU<br/>Manager · Headless · Patch Tooling"]
  Metadata["shinki-metadata<br/>Compatibility · Core Catalog · Patches"]
  CoreKit["ShinkiEMU-CoreKit<br/>C ABI v3 · Rust SDK · Core CI"]
  Cores["Standalone Core Repos<br/>shinki-emu-* &amp; Adapter Forks"]
  Roukaku["RoukakuEngine<br/>Shared Runtime &amp; Media Crates"]

  Manager <-->|"Dynamic Load (C ABI v3)"| Cores
  Metadata -.->|"Snapshot Sync"| Manager
  Manager --> CoreKit
  Cores --> CoreKit
  Manager --> Roukaku
  Cores --> Roukaku
```

- **Want to improve UI, store downloads, patch runner, or packaging?** Contribute directly to **this repository** (`ShinkiEMU`).
- **Want to report game compatibility or submit Luau patches?** Contribute in [`shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata).
- **Want to build a new core or fix an engine bug?** Start from [`ShinkiEMU-CoreKit`](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) or the corresponding core repository under [`Project-Shinkirou`](https://github.com/Project-Shinkirou).

## Community & How to Contribute

ShinkiEMU grows with its community — and you do **not** need to write Rust or C++ to make a real impact:

- **Report game compatibility** — Tested a title? Submit a [Compatibility Report](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml) in `shinki-metadata` so other players know what works on each platform.
- **Join the conversation** — Ask questions, share tips, or propose ideas in [GitHub Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions).
- **Translate & improve docs** — Help polish the English, Simplified Chinese, and Japanese UI (`.po`) or documentation.
- **Create Luau patches** — Submit reviewed localization/fix recipes via the [Patch Submission](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=patch.yml) form in `shinki-metadata`.
- **Develop Manager or native cores** — Check [CONTRIBUTING.md](CONTRIBUTING.md), the [Core ABI & SDK guide](docs/en/core-abi.md), and the built-in agent workflows in [`.agents/skills/`](.agents/skills/).

> [!NOTE]
> **Supporting the project:** Project-Shinkirou does **not** accept financial donations. Starring the repository, submitting accurate compatibility reports, helping newcomers in Discussions, and contributing patches, translations, or PRs are the best ways to support us.

### Reporting Issues

- Check the [FAQ](https://project-shinkirou.github.io/en/shinkiemu/faq/) and [Troubleshooting](docs/en/troubleshooting.md) first.
- [Bug Report](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=bug.yml) · [Compatibility Report (`shinki-metadata`)](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml) · [Luau Patch Submission (`shinki-metadata`)](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=patch.yml) · [Feature / Engine Request](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=feature_request.yml)
- **Security vulnerabilities:** Report privately via [GitHub Security Advisories](https://github.com/Project-Shinkirou/ShinkiEMU/security/advisories/new) (see [SECURITY.md](SECURITY.md)).

## Documentation

| Topic | English | 简体中文 | 日本語 |
|---|---|---|---|
| Overview | [index](docs/en/index.md) | [概览](docs/zh-cn/index.md) | [概要](docs/ja/index.md) |
| Quick start | [quick-start](docs/en/quick-start.md) | [快速上手](docs/zh-cn/quick-start.md) | [クイックスタート](docs/ja/quick-start.md) |
| User guide | [user-guide](docs/en/user-guide.md) | [用户指南](docs/zh-cn/user-guide.md) | [ユーザーガイド](docs/ja/user-guide.md) |
| Troubleshooting | [troubleshooting](docs/en/troubleshooting.md) | [故障排查](docs/zh-cn/troubleshooting.md) | [トラブルシューティング](docs/ja/troubleshooting.md) |
| Contributing | [contributing](docs/en/contributing.md) | [贡献指南](docs/zh-cn/contributing.md) | [コントリビュート](docs/ja/contributing.md) |
| Metadata & patches | [metadata](docs/en/metadata.md) | [元数据与补丁](docs/zh-cn/metadata.md) | [メタデータとパッチ](docs/ja/metadata.md) |
| Build from source | [build-and-release](docs/en/build-and-release.md) | [从源码构建](docs/zh-cn/build-and-release.md) | [ソースからのビルド](docs/ja/build-and-release.md) |
| Core ABI & SDK | [core-abi](docs/en/core-abi.md) | [核心 ABI 与 SDK](docs/zh-cn/core-abi.md) | [コア ABI と SDK](docs/ja/core-abi.md) |
| Headless runner | [headless](docs/en/headless.md) | [无窗口运行](docs/zh-cn/headless.md) | [ヘッドレス実行](docs/ja/headless.md) |
| Release runbook | [release-runbook](docs/en/release-runbook.md) | [发布维护手册](docs/zh-cn/release-runbook.md) | [リリース手順書](docs/ja/release-runbook.md) |

## Acknowledgements

External cores adapt existing open-source engine implementations. Thank you to their authors and contributors. `shinki.emu.musica`, `shinki.emu.cmvs`, `shinki.emu.adv32`, and `shinki.emu.lucifen` are first-party ShinkiEMU implementations.

| Core | Engine family | Upstream project | Author or organization | License |
|---|---|---|---|---|
| `rfvp` | FVP | [xmoezzz/rfvp](https://github.com/xmoezzz/rfvp) | xmoe ([@xmoezzz](https://github.com/xmoezzz)) | [MPL-2.0](https://github.com/xmoezzz/rfvp/blob/99435f22e94eaec27c0c1b9f22cc2a6b1910d7d1/LICENSE) |
| `siglus_rs` | SiglusEngine | [xmoezzz/siglus_rs](https://github.com/xmoezzz/siglus_rs) | xmoe ([@xmoezzz](https://github.com/xmoezzz)) | [MPL-2.0](https://github.com/xmoezzz/siglus_rs/blob/5f358ef1360b0439e92aed2b749e8f25d8721954/LICENSE-MPL-2.0) |
| `sena-rs` | SoftPAL | [xmoezzz/sena-rs](https://github.com/xmoezzz/sena-rs) | xmoe ([@xmoezzz](https://github.com/xmoezzz)) | [MPL-2.0](https://github.com/xmoezzz/sena-rs/blob/7f633dbb89408297827d6c1857eb8e97dc363dff/LICENSE-MPL-2.0) |
| `ethornell-rs` | BGI / Ethornell | [xmoezzz/ethornell-rs](https://github.com/xmoezzz/ethornell-rs) | xmoe ([@xmoezzz](https://github.com/xmoezzz)) | MPL-2.0 ([manifest](https://github.com/xmoezzz/ethornell-rs/blob/b5de417e4cff681bd2afb929e22e903d64602456/Cargo.toml)) |
| `ReMinori` | Musica | [luoyily/ReMinori](https://github.com/luoyily/ReMinori) | [@luoyily](https://github.com/luoyily) | [AGPL-3.0](https://github.com/luoyily/ReMinori/blob/79b00990324404bfbd496e7fa76c690cf040f744/LICENSE) |
| `art3m1s-core` | Artemis | [Alphaly2K/art3m1s-core](https://github.com/Alphaly2K/art3m1s-core) | Alphaly ([@Alphaly2K](https://github.com/Alphaly2K)) | [MPL-2.0](https://github.com/Alphaly2K/art3m1s-core/blob/ad90a62cb192b119b7cf8589aa7f87a94bd747c8/LICENSE); `crates/pf8` is [MIT](https://github.com/Alphaly2K/art3m1s-core/blob/ad90a62cb192b119b7cf8589aa7f87a94bd747c8/crates/pf8/LICENSE) |
| `renpy` | Ren'Py | [renpy/renpy](https://github.com/renpy/renpy) | The Ren'Py Visual Novel Engine Project ([@renpy](https://github.com/renpy)); source copyright Tom Rothamel | [MIT, with LGPL portions](https://github.com/renpy/renpy/blob/39895c1e017f0b36ffea2447d97eccd69d76ee1c/sphinx/source/license.rst) |
| `cmvs-rs` | CMVS / CVNS | [Shizuku-in/cmvs-rs](https://github.com/Shizuku-in/cmvs-rs) | [@Shizuku-in](https://github.com/Shizuku-in) and contributors | [MIT](https://github.com/Shizuku-in/cmvs-rs/blob/main/LICENSE-MIT) OR [Apache-2.0](https://github.com/Shizuku-in/cmvs-rs/blob/main/LICENSE-APACHE), plus upstream third-party notices |
| `kirikiroid2-web` | KiriKiri | [fenghengzhi/kirikiroid2-web](https://github.com/fenghengzhi/kirikiroid2-web), a fork of [2468785842/krkr2](https://github.com/2468785842/krkr2) | [@fenghengzhi](https://github.com/fenghengzhi); KiriKiri2 copyright W.Dee and contributors | [KiriKiri2 license and bundled component licenses](https://github.com/fenghengzhi/kirikiroid2-web/blob/2028cbccaa91498bd36f270d349ae711d0e8fed3/LICENSE) |
| `krkr2` | KiriKiri | [2468785842/krkr2](https://github.com/2468785842/krkr2) | KiriKiri copyright W.Dee and contributors; KrKr2 contributors | [KiriKiri and bundled component licenses](https://github.com/2468785842/krkr2/blob/dca7264572a63e753c1b07ca7053513d1751ce70/LICENSE) |
| `impacto` | MAGES. | [CommitteeOfZero/impacto](https://github.com/CommitteeOfZero/impacto) | Committee of Zero and contributors ([@CommitteeOfZero](https://github.com/CommitteeOfZero)) | [ISC](https://github.com/CommitteeOfZero/impacto/blob/3706ddd89d4ad4aed0e32e127355c4251f22e574/LICENSE) |

The local Impacto integration for the `sg0-pc`, `sg-pc` and `mo6tw-pc`
profiles uses the [Tyranor-Next-MAGES patch series](https://github.com/SIRENA-Core/Tyranor-Next-MAGES/tree/309bc46cd3827483a86db47da7d2375f6e2a95cc/engine/impacto/patches).
The [source project's license notice](https://github.com/SIRENA-Core/Tyranor-Next-MAGES/blob/309bc46cd3827483a86db47da7d2375f6e2a95cc/NOTICE.md)
lists the patch contributions' license as undecided. The integration remains
local while redistribution permission is pending.

[`build/cores.toml`](build/cores.toml) records upstream attribution and [`build/core-producers.toml`](build/core-producers.toml) records reviewed core producer commits. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for full third-party notices.

## License & Brand

Project-owned code is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. External cores, dependencies, and assets keep their respective licenses ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) · [ORIGINS.md](ORIGINS.md)). Distributors must meet applicable corresponding-source and relinking obligations. Brand assets and usage guidelines live in [Assets/Branding/BRANDING.md](Assets/Branding/BRANDING.md).

Shared runtime libraries come from our sister project, [RoukakuEngine](https://github.com/Project-Shinkirou/RoukakuEngine).
