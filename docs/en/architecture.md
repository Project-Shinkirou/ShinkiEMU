---
title: Architecture & Source Tour
description: ShinkiEMU's multi-repository ecosystem architecture, 21-crate Cargo workspace map, and source tour of Manager's core subsystems.
---

# Architecture & Source Tour

ShinkiEMU strictly decouples its cross-platform game library **Manager** from every **native engine core**: Manager handles game discovery, core distribution, metadata sync, picture filters, store downloads, live translation, and patch transactions, while each engine core builds and ships from its own repository and connects to the host over the stable **C ABI v4** (`shinki.emu.native.c.v4`), preserving the original engine's script VM, media scheduling, and native save semantics.

This guide gives engineers working on Manager or ecosystem tooling a complete map of repository boundaries, the Cargo workspace layout, and Manager's five core subsystems.

---

## 1. Multi-Repository Ecosystem Architecture

```mermaid
flowchart TB
  subgraph Base["Shared Foundation"]
    Roukaku["RoukakuEngine<br/>byte-source · media-core · platform · headless-protocol"]
    CoreKit["ShinkiEMU-CoreKit<br/>shinki-emu-abi (C ABI v4) · shinki-emu-sdk · shinki-emu-build · core-ci"]
    Roukaku --> CoreKit
  end

  subgraph ManagerRepo["Project-Shinkirou/ShinkiEMU (this repository)"]
    Manager["shinki-emu-manager<br/>Slint UI · Render/Filter · Probe · Core Host · Distribution · Store · Translation"]
    Tools["Tools & Verification Runners<br/>shinki-emu-headless · shinki-emu-patch · shinki-pack · xtask"]
    Manager <--> Tools
  end

  subgraph CoreRepos["Independent Engine Core Repositories"]
    FirstParty["First-Party Cores<br/>shinki-emu-musica · shinki-emu-cmvs · shinki-emu-adv32 · shinki-emu-lucifen"]
    ThirdParty["Third-Party Adaptation Forks<br/>rfvp · siglus_rs · art3m1s-core · sena-rs · kirikiroid2-web<br/>krkr2 · ethornell-rs · ReMinori · impacto · renpy · cmvs-rs · CrySirror, etc."]
  end

  Meta["Project-Shinkirou/shinki-metadata<br/>v1 Compatibility/Patch/Preset Snapshots · v2 Core Distribution Catalog"]

  Roukaku --> Manager
  CoreKit --> Manager
  CoreKit --> FirstParty
  CoreKit --> ThirdParty

  Manager <-->|"C ABI v4 (shinki_emu_query)"| FirstParty
  Manager <-->|"C ABI v4 (shinki_emu_query)"| ThirdParty
  Meta -. "HTTPS ETag + SHA-256 snapshot sync" .-> Manager
  FirstParty -. "Publish v2 core ZIP + core catalog PR" .-> Meta
  ThirdParty -. "Publish v2 core ZIP + core catalog PR" .-> Meta
```

Key architectural boundaries:

- **Zero core runtimes in Manager's Cargo dependency graph**: [`Cargo.toml`](../../Cargo.toml) pins only the ABI/SDK to a single [`ShinkiEMU-CoreKit`](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) commit and shares the same [`RoukakuEngine`](https://github.com/Project-Shinkirou/RoukakuEngine) commit for low-level platform and protocol crates.
- **Independent core release cadences**: [`build/core-producers.toml`](../../build/core-producers.toml) pins reviewed external producer commits, and [`build/cores.toml`](../../build/cores.toml) records the official build matrix and mobile integration policy. Desktop and Android can import any valid v2 core package without rebuilding Manager.
- **Single metadata source of truth**: [`shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata) serves both the official portal and Manager with v1 compatibility/patch snapshots and the v2 core catalog.

---

## 2. Cargo Workspace (21 Crates) & Repository Layout

This repository targets Rust `edition = "2024"`, `resolver = "3"`, and `rust-version = "1.99"`. The default workspace license is `GPL-3.0-only` (selected shared utility and example crates are dual-licensed `MIT OR Apache-2.0`). [`Cargo.toml`](../../Cargo.toml) defines all **21 workspace members**:

### Manager Core & Infrastructure (9)

| Crate | Path | Responsibility |
|---|---|---|
| `shinki-emu-manager` | `Source/Manager/shinki-emu-manager` | Desktop executable and Android/iOS/OHOS native library entry point; orchestrates controllers (`manager_app/`), host windows (`host*.rs`), platform integration (`platform/`), CLI subcommands, and the text extension service. |
| `shinki-emu-manager-core` | `Source/Manager/shinki-emu-manager-core` | Persistent data models and SQLite game library (`library.rs`), appearance/filter/input-mapping/title configuration, playtime tracking, and local Luau text extension storage. |
| `shinki-emu-manager-ui-slint` | `Source/Manager/shinki-emu-manager-ui-slint` | Cross-platform Slint Material 1.1.0 UI (`ui/`), ViewModel adapter (`adapter.rs`), and compile-time `zh-CN` → `en`/`ja` `.po` localization tables. |
| `shinki-emu-render` | `Source/Manager/shinki-emu-render` | `ManagerStageRenderer`, `FrameMailbox` frame handoff, host-shared WGPU scene services (`GpuSceneServiceV1/V2/V3`), GPU asset cache, and OpenHarmony software presentation. |
| `shinki-emu-filter` | `Source/Manager/shinki-emu-filter` | Pure WGSL upscaling/scaling/debanding filter pipeline, Real-ESRGAN SRVGG inference, Magpie Format 4 HLSL compilation bridge, and GPU timestamp profiling. |
| `shinki-emu-core-host` | `Source/Manager/shinki-emu-core-host` | C ABI v4 dynamic/static core loader, multi-core routing (`shinki.emu.multi_core`), `NativeSession` wrapper, module owner lifecycle, and shared diagnostic forwarding bridge. |
| `shinki-emu-core-distribution` | `Source/Manager/shinki-emu-core-distribution` | v2 core package (`core.json`) verification, online download task management, and the `cores/.pending/.promotion` atomic install/uninstall journal. |
| `shinki-emu-self-update` | `Source/Manager/shinki-emu-self-update` | Manager GitHub Releases update checks, verified downloads, and trusted release URL allowlisting. |
| `shinki-emu-probe` | `Source/Manager/shinki-emu-probe` | Read-only directory detection pipeline for 100 engine families, the `DetectionTree` abstraction, and `ProbeCache` v2. |

### External Services & Data Providers (7)

| Crate | Path | Responsibility |
|---|---|---|
| `shinki-emu-metadata` | `Source/Providers/shinki-emu-metadata` | VNDB / Bangumi / NextMoe metadata lookup, automatic matching algorithms, `shinki-metadata` v1/v2 snapshot protocol, and JSON Schema export/validation. |
| `shinki-emu-store` | `Source/Providers/shinki-emu-store` | Unified compile-in store plugin contract (`StoreProvider`, `SecretStore`, embedded `WebLogin`, leak-resistant credentials, and progress/cancellation primitives). |
| `shinki-emu-steam` | `Source/Providers/shinki-emu-steam` | Steam store provider (QR/account login, branch & depot selection, chunked verified downloads; gated by feature `store-steam`). |
| `shinki-emu-dlsite` | `Source/Providers/shinki-emu-dlsite` | DLsite store provider (retrieves library and download plans via embedded WebView session cookies; gated by feature `store-dlsite`). |
| `shinki-emu-dmm` | `Source/Providers/shinki-emu-dmm` | DMM store provider (embedded WebView session and protocol downloads; gated by feature `store-dmm`). |
| `shinki-emu-http` | `Source/Providers/shinki-emu-http` | Shared `reqwest` + `rustls` client builder, proxy policy, and Android platform certificate verification bridge. |
| `shinki-emu-translation` | `Source/Providers/shinki-emu-translation` | OpenAI / Anthropic / Google Gemini live LLM translation clients, context prompt construction, async scheduling, and per-session FIFO in-memory cache. |

### Standalone Programs, Tools, Examples & Build Orchestration (5)

| Crate | Path | Responsibility |
|---|---|---|
| `shinki-emu-headless` | `Source/Programs/shinki-emu-headless` | Standalone windowless core acceptance runner (`run`), canonical pixel baseline comparator (`compare`), and Manager trilingual UI offscreen renderer (`ui`). |
| `shinki-emu-patch` | `Source/Tools/shinki-emu-patch` | Sandboxed Luau offline file patch engine, receipt I/O, controlled hash-verified HTTPS downloads, native core transform bridge, and in-place backup/restore. |
| `shinki-emu-pack` | `Source/Tools/shinki-emu-pack` | Binary `shinki-pack`; assembles standalone core packages (Mach-O dylib / ELF `.so`) into a base iOS IPA or OpenHarmony HAP, with re-signing and integrity verification. |
| `shinki-emu-tilefix` | `Source/Examples/shinki-emu-tilefix` | Minimal runnable C ABI v4 educational core (`TILE v1` checkerboard format) demonstrating CoreKit patterns; never registered in the production core inventory. |
| `xtask` | `xtask` | `cargo xtask` workflow orchestrator: target matrix, desktop/mobile packaging, release planning & verification, `shinki-metadata` maintenance tools, CI reports, and Apple cross-compilation images. |

### Key Non-Crate Top-Level Directories

- `Platforms/Android/`: Android Gradle host project (AGP 9.4.1 / Kotlin / `NativeActivity` / SAF `DocumentsContract` bridge / `WebView` login / AIDL).
- `Platforms/OHOS/`: OpenHarmony ArkTS + NAPI / `XComponent` host project (`EntryAbility` starts the Manager thread via `shinki_ohos_start`).
- **iOS packaging note**: iOS app bundles and embedded Framework layouts are assembled directly by `xtask/src/apple.rs` and `shinki-pack` using Xcode tooling together with [`Source/Manager/shinki-emu-manager/src/platform/ios.rs`](../../Source/Manager/shinki-emu-manager/src/platform/ios.rs), so no standalone Xcode project directory is maintained under `Platforms/`.
- `Assets/`: Contains `Branding/` (canonical vector icons and brand guidelines), `Effects/` (built-in WGSL, Anime4K v4.0.1 WGSL/HLSL, Real-ESRGAN SRVGG shaders, and `dxc.lock.json`), and `Fonts/` (Git LFS-tracked Noto Sans SC/JP fallback fonts and OFL licenses).
- `build/`: Source of truth for repository metadata and build rules, including [`cores.toml`](../../build/cores.toml), [`core-producers.toml`](../../build/core-producers.toml), [`engine-families.toml`](../../build/engine-families.toml), [`targets.toml`](../../build/targets.toml), [`dependencies.toml`](../../build/dependencies.toml), and shared build helpers (`signed_bundle.rs`, `core_adapters.rs`, `android_dynamic.rs`, `linux-appimage.py`).

---

## 3. Core Subsystem Tour

### 1. Slint UI & Internationalization (`shinki-emu-manager-ui-slint`)

The UI is built on Slint 1.18.1 and a locally vendored `material-1.1.0` component library. The main window is defined in [`ui/main.slint`](../../Source/Manager/shinki-emu-manager-ui-slint/ui/main.slint), while `SlintManagerAdapter` (`src/adapter.rs`) pushes `ManagerViewModel` state one-way from Rust and forwards UI callbacks back to the controller.

#### Responsive Layout & Navigation Structure

After subtracting system `safe-area-insets`, the main window switches between three layout tiers based on usable dimensions:

| Tier | Condition (`ui/main.slint`) | Navigation Chrome | Typical Device |
|---|---|---|---|
| **Compact** | `usable-width < 600px` | Bottom `NavigationBar` (80px tall; auto-hidden during active gameplay, onboarding, or fullscreen store details) | Phone portrait |
| **Medium** | `usable-width < 840px \|\| usable-height < 480px` | Left `CompactRail` (80px wide) | Phone landscape, small tablet |
| **Expanded** | `usable-width >= 840px && usable-height >= 480px` | Left expanded `NavigationRail` | Desktop, large tablet |

- **5 top-level navigation pages** (`nav-pages`): `library` (Library), `patch` (Patches), `cores` (Cores), `filters` (Filters), and `settings` (Settings). Child pages (such as title details, game settings, `library-search`, and `store`) keep **Library** highlighted in the navigation chrome.
- **8 settings categories** (`ui/pages/settings.slint`): `appearance` (Appearance), `system` (System), `library-roots` (Library folders), `network` (Network), `translation` (Live translation), `input` (Input), `updates` (Updates), and `about` (About, with subpages such as `about-credits`).

#### Simplified Chinese Source Language & Compile-Time `.po` Validation

Manager uses **Simplified Chinese (`zh-CN`) as its sole source language**. Both `@tr("…")` in Slint and `tr!("…")` in Rust take the original Simplified Chinese string as the `msgid`. English and Japanese translations reside in:

- `Source/Manager/shinki-emu-manager-ui-slint/translations/en/LC_MESSAGES/shinki-emu-manager-ui-slint.po`
- `Source/Manager/shinki-emu-manager-ui-slint/translations/ja/LC_MESSAGES/shinki-emu-manager-ui-slint.po`

At build time, `build.rs` parses both `.po` files into sorted static tables (`MSGIDS` / `TRANSLATIONS`). On the Rust side, `tr!` performs a compile-time binary search over `MSGIDS` via `const fn index_of`—**if a newly added `msgid` is missing from either `.po` file, compilation fails immediately with `SHINKI_EMU_I18N_MISSING`**. Never branch business logic on translated display strings.

#### Headless UI Regression Testing

After changing layouts, themes, or translations, render the real `ManagerWindow` offscreen via Slint's `MinimalSoftwareWindow` using `headless-ui`—no display server or real game library is required to verify light/dark themes and all three languages (see [Headless execution](headless.md) and [CLI Reference](cli-reference.md#headless-ui)):

```sh
cargo run --locked -p shinki-emu-manager -- headless-ui \
  --page settings --settings-category translation --language zh-CN --theme dark --output .work/ui-shot
```

---

### 2. Engine Directory Recognition Pipeline (`shinki-emu-probe`)

`shinki-emu-probe` identifies a game directory's engine family without loading any native core or executing game code. The entire `detection` module enforces `#![forbid(unsafe_code)]`, guaranteeing pure read-only, memory-safe inspection.

#### Bounded Read-Only `DetectionTree` & Budgets

Every detection rule runs against the `DetectionTree` trait instead of calling `std::fs` directly:

- **Local filesystem (`LocalTree`)**: Uses `symlink_metadata` to reject symlinks and special files, enumerating only regular files and directories.
- **Android SAF (`SafTree` / `SafSource` in [`platform/android_tree.rs`](../../Source/Manager/shinki-emu-manager/src/platform/android_tree.rs))**: Opens read-only seekable file descriptors via JNI calls to `MainActivity`'s `DocumentsContract` methods (`libraryTreeDocument` / `libraryTreeChildren`), allowing `content://` trees to share the exact same format parsers and read budgets.
- **Fixed hard budgets** ([`detection/mod.rs`](../../Source/Manager/shinki-emu-probe/src/detection/mod.rs)):
  - At most **`4096`** enumerated entries per directory scan (`MAX_ENTRIES`);
  - At most **`1024`** opened/read files (`MAX_FILES`);
  - Cumulative physical read cap of **`32 MiB`** (`MAX_READ_BYTES`) and per-file read cap of **`16 MiB`** (`MAX_FILE_READ_BYTES`);
  - Every read and parser checkpoint polls `NativeCancellation`; real I/O errors, cancellations, or budget overruns return `DetectionError` and never emit partial candidates or cacheable no-match entries.

#### 100 Engine Families, Caching & Candidate Ranking

- **Authoritative family table**: [`build/engine-families.toml`](../../build/engine-families.toml) (schema `shinki.emu.engine_families.v1`) defines the IDs and VNDB-aligned display names of all **100 known engine families**. Core implementations whose `family_id` is not listed in this table are not surfaced in Manager.
- **`ProbeCache` v2** ([`cache.rs`](../../Source/Manager/shinki-emu-probe/src/cache.rs)): On-disk format `VERSION = 2`, tied to rule constant `detection::CACHE_VERSION = 18`. Fingerprints file sizes and modification/creation timestamps up to two levels beneath the game root (skipping `.shinki` and `.shinki-musica`), invalidating automatically whenever rules bump or directory contents change.
- **Candidate core ranking** (`choices()` in [`manager_app/recognition.rs`](../../Source/Manager/shinki-emu-manager/src/manager_app/recognition.rs)): Once recognition returns a `Vec<EngineDetection>` sorted by `family_id`, Manager matches installed core manifests and ranks candidates using a three-tier tie-breaker:
  1. **Full structural evidence over candidate-only evidence** (e.g., an entry validating startup references beyond `XP3` outranks a candidate-only mark);
  2. **Dedicated single-family cores over multi-family bundle cores** (e.g., dedicated `rfvp` is preferred over multi-engine `CrySirror` when both are installed);
  3. **Stable lexicographical fallback on `plugin_id`**.

#### Adding a New Engine Family Detector

1. **Register the family ID**: Add `<family-id> = "<VNDB display name>"` in alphabetical order in [`build/engine-families.toml`](../../build/engine-families.toml).
2. **Write a read-only structural detector**: Create a module under `Source/Manager/shinki-emu-probe/src/detection/` or extend `formats.rs` / `public_formats.rs`. Validate magic bytes, header structures, and index bounds through `Scan::bytes` / `Scan::read_at` within budget—never match solely on file extensions, title strings, or executable names.
3. **Wire it into the scan pipeline**: Hook the new detector into `recognize()` or `inspect_file()` in [`detection/builtin.rs`](../../Source/Manager/shinki-emu-probe/src/detection/builtin.rs) and report matches with `scan.matched("<family-id>", "<format>")`.
4. **Bump the cache version**: Increment `pub const CACHE_VERSION: u32` in [`detection/mod.rs`](../../Source/Manager/shinki-emu-probe/src/detection/mod.rs) so existing `ProbeCache` entries rescan immediately.
5. **Add unit tests**: Write tests in `shinki-emu-probe` using minimal code-generated valid, truncated, and malformed byte fixtures (never commit commercial game files), verifying positive matches, bad-data rejection, and budget limits.
6. **Update documentation**: Document detection criteria and coverage limits across `docs/{zh-cn,en,ja}/core-abi.md`.

---

### 3. Rendering, Filters & GPU Backends (`shinki-emu-render` & `shinki-emu-filter`)

```mermaid
flowchart LR
  Core["Native Core"] -->|"CPU Frame Lease / GpuSceneService V1/V2/V3"| Mailbox["FrameMailbox"]
  Mailbox --> Stage["ManagerStageRenderer"]
  Stage -->|"Optional V3 Asset Pre-Filtering<br/>(alpha-safe + LRU cache)"| Scene["WgpuSharedSceneRenderer<br/>(5-slot texture ring)"]
  Scene --> Filter["FilterEngine<br/>Pure WGSL / Anime4K / SRVGG / Format4 HLSL"]
  Stage -->|"CPU frame upload"| Filter
  Filter -->|"Optional Lanczos3 window scale"| Present["Slint Stage Texture / OHOS Software Frame"]
  Filter -. "TIMESTAMP_QUERY" .-> Perf["FilterPerfCapture<br/>(120-frame sliding stats)"]
```

#### Stage Rendering & GPU Scene Services (`GpuSceneServiceV1/V2/V3`)

- **`ManagerStageRenderer`** ([`stage_renderer.rs`](../../Source/Manager/shinki-emu-render/src/stage_renderer.rs)) implements `ShinkiUnderlayRenderer`, owns the WGPU `Device` and `Queue` on the main render thread, consumes CPU frames or GPU scene commands from `FrameMailbox`, and commits a new filter chain only after compilation and first-frame dispatch succeed (automatically retaining the previously active chain on failure).
- **`GpuSceneServiceV1`** ([`stage_gpu.rs`](../../Source/Manager/shinki-emu-render/src/stage_gpu.rs)): Cores submit ordered `SceneCommand` streams (textures, sprites, glyphs, etc.) against an opaque target ID; the host renders into `WgpuSharedSceneRenderer`'s 5-slot texture pool without CPU pixel readback during normal presentation, invoking `capture` only on demand for save thumbnails or special effects.
- **`GpuSceneServiceV2`**: Appends `present_raster` to the v1 table so special CPU-composed effects upload directly under the same target ID and host frame generation instead of falling back to base CPU leases.
- **`GpuSceneServiceV3` & Asset-Level Pre-Filter Cache** ([`stage_gpu_assets.rs`](../../Source/Manager/shinki-emu-render/src/stage_gpu_assets.rs)): Appends `register_filtered_asset` to v2, allowing a core to pass individually decoded backgrounds or sprites through the filter chain before compositing and store the results in an LRU cache:
  - VRAM budget: **`192 MiB` on mobile (Android/iOS/OHOS)** and **`512 MiB` on desktop**; evicted entries seamlessly fall back to the original unfiltered texture.
  - For Anime4K or Real-ESRGAN chains the host extends edge colors up to four pixels into fully transparent regions and filters opaque RGB. It restores original alpha by bilinear sampling at the final size. Other chains process RGBA directly only if every stage is alpha-safe. Otherwise the host uses Lanczos3 as needed.

#### Filter Pipeline, Real-ESRGAN & Magpie Format 4

- **31 built-in UI presets** (`BUILTIN_IDS` in [`manager_app/filters.rs`](../../Source/Manager/shinki-emu-manager/src/manager_app/filters.rs)): Pure WGSL compute shaders covering **Anime4K v4.0.1** (12 Restore / Upscale / UpscaleDenoise × `S`/`M`/`L`/`VL` shaders, Mode A/B/C combinations, and original small models), **Real-ESRGAN AnimeVideo v3** (2×/3×/4×), **xBRZ** (2×/3×/4×), **AMD FSR 1.0** (two-pass EASU + RCAS), **Deband**, **SharpBilinear**, **Lanczos3**, **Scale2x**, plus built-in HLSL smooth upscaling, sharpening, and legacy Magpie Anime4K chains.
- **Real-ESRGAN `SRVGGNetCompact`** ([`realesr_compact.rs`](../../Source/Manager/shinki-emu-filter/src/effects/realesr_compact.rs)): Loads `<data-dir>/effects/models/realesr-animevideov3-x<scale>.shinki-srvgg` weights (magic `SHINKISRVGG\0`, 64 feature channels × 16 residual blocks, FP16/FP32, built-in payload SHA-256 verification) and runs tiled pure-WGSL inference in 256×256 tiles with an 18-pixel halo. When 2× or 3× is requested and only the official 4× weights exist, it automatically runs 4× inference followed by a `Lanczos3` downscale pass.
- **Magpie Format 4 HLSL compilation path** ([`format4.rs`](../../Source/Manager/shinki-emu-filter/src/effects/format4.rs), [`compiler.rs`](../../Source/Manager/shinki-emu-filter/src/effects/compiler.rs)): Parses Magpie Format 4 headers and parameters, compiles HLSL to SPIR-V through `hassle-rs` and external DXC (`cs_6_6`, `-spirv -fspv-target-env=vulkan1.1 -fvk-use-dx-layout -HV 2021`), and translates SPIR-V to WGSL via `wgpu::naga`. Requires `wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES` and an available DXC library (configurable via `SHINKI_EMU_DXC_PATH`).

#### GPU Backend Selection, Crash Watchdog & Performance Overlay

- **Backend selection & startup watchdog** ([`graphics_backend.rs`](../../Source/Manager/shinki-emu-manager/src/graphics_backend.rs)):
  - Platform choices: Windows `auto` (DX12 default with fallback) / `dx12` / `vulkan`; Linux `auto` (Vulkan default with fallback) / `vulkan` / `gl`; Android `auto` / `vulkan`; OpenHarmony `auto` / `software`; macOS / iOS `auto` (Metal) only. Setting `WGPU_BACKEND` bypasses the persisted backend preference.
  - **Crash watchdog**: Whenever a non-`auto` backend is active, startup records `graphics.pending_backend` in SQLite `app_state` and clears it only after the first frame presents successfully. If graphics initialization crashes the process, the next launch detects the leftover `graphics.pending_backend`, resets `graphics.backend` to `auto`, and shows a recovery notice.
- **Filter performance overlay** ([`filter_perf.rs`](../../Source/Manager/shinki-emu-filter/src/filter_perf.rs)): Tracks a 120-frame sliding window per session, output epoch, and resolution for per-stage CPU encoding time and frame intervals. When `wgpu::Features::TIMESTAMP_QUERY` is supported with a valid timestamp period, a 4-slot async readback pool captures true per-stage GPU execution milliseconds.

---

### 4. Store, Metadata & Live Translation Providers (`Source/Providers/*`)

#### Compile-Time Store Plugins (`shinki-emu-store`)

- All store providers implement the async traits and `SecretStore` contract from `shinki-emu-store`. Passwords and cookies are wrapped in `Zeroizing` and deliberately omit `Debug` so secrets cannot leak into diagnostics.
- Manager's [`Cargo.toml`](../../Source/Manager/shinki-emu-manager/Cargo.toml) enables `store-steam`, `store-dlsite`, and `store-dmm` by default; trim them with flags such as `--no-default-features --features store-steam`.
- Adding a store: create a provider crate under `Source/Providers/` implementing the `shinki-emu-store` traits → add the optional dependency and Cargo feature in `shinki-emu-manager/Cargo.toml` → register the provider in `Source/Manager/shinki-emu-manager/src/manager_app/store.rs`. Web-based logins integrate through `LoginKind::Web(&WebLogin)` using the host's embedded system WebView (WebView2 on Windows, WKWebView on macOS/iOS, WebKitGTK on Linux, Android WebView).

#### Metadata & Snapshot Sync (`shinki-emu-metadata`)

- `MetadataSyncClient` ([`sync.rs`](../../Source/Providers/shinki-emu-metadata/src/sync.rs)) incrementally fetches `index.json` and its declared index files from `https://project-shinkirou.github.io/data/shinkiemu/v1/` using `If-None-Match` / `ETag`, verifying every file's byte limit (≤ 8 MiB per file) and SHA-256.
- The official [core catalog](https://project-shinkirou.github.io/data/shinkiemu/v3/cores.json) uses v3. Native ZIPs still use the `shinki.emu.core_package.v2` manifest. Loading requires a matching target and CoreKit ABI v4.
- After directory recognition, VNDB / Bangumi / NextMoe clients query titles, releases, and cover art and cache them locally.

#### Live LLM Translation & Luau Text Extensions (`shinki-emu-translation` & `text_service.rs`)

- `shinki-emu-translation` implements HTTP clients for **OpenAI** (Chat Completions and compatible endpoints), **Anthropic**, and **Google Gemini**. Endpoint validation enforces `https://`, permitting plaintext `http://` exclusively for loopback hosts (`localhost`, `127.0.0.1`, `[::1]`), with a 1 MiB response cap.
- `TranslationSessionCache` ([`cache.rs`](../../Source/Providers/shinki-emu-translation/src/cache.rs)) is an **in-memory, single-session FIFO cache** (default cap: 128 entries / 256,000 characters). It never writes to disk or persists across sessions, and clears automatically on session close or context invalidation (load/rollback).
- `TextReplacementBridge` in Manager's [`text_service.rs`](../../Source/Manager/shinki-emu-manager/src/text_service.rs) runs enabled local Luau text extensions and `AsyncTranslationService` sequentially on a dedicated `shinki-extensions-luau` thread (single-threaded Tokio runtime + 64 MiB-bounded Luau VM), exposing both the synchronous `HostServices.text` ABI v4 callback and the non-blocking `AsyncTextServiceV1` table to native cores.

---

### 5. Core Distribution & Host Loading (`shinki-emu-core-distribution` & `shinki-emu-core-host`)

#### v2 Core Package Verification & Source Isolation

`shinki-emu-core-distribution` validates and stages every standalone core ZIP ([`core_package_v2.rs`](../../Source/Manager/shinki-emu-core-distribution/src/core_package_v2.rs)):

- Verifies `core.json` (`shinki.emu.core_package.v2`): `plugin_id`, ABI fingerprint, exact match between `runtime.target` and compile-time `SHINKI_EMU_BUILD_TARGET`, at least one implementation matching [`build/engine-families.toml`](../../build/engine-families.toml), entry count (`< 8192`), total uncompressed size (`≤ 2 GiB`), and per-file SHA-256 digests (plus a 40-character lowercase hex `source-commit.txt` for first-party cores).
- After verification, writes a host-private `install-receipt.json` (`shinki.emu.core_install.v1`) recording the provenance (`Local` / `Official` / `ThirdParty(url)`). A locally imported ZIP cannot claim official provenance, and changing source or overwriting a local import requires explicit user confirmation (`ReplacementConsent`).

#### `.pending/.promotion` Atomic Installation Journal

Loaded dynamic libraries cannot be safely overwritten in place while in use (and Windows locks open module handles). Manager therefore stages mutations in two phases:

1. Install, update, and uninstall requests unpack and verify inside a temporary `.partial-*` directory under `cores/.pending/`, then commit either a staged core directory or a `<stem>.remove` tombstone—**never touching currently loaded cores**.
2. On the next Manager startup, before any owner thread loads a native library, `promote` runs: it writes a journal under `cores/.pending/.promotion`, moves old cores into backup slots, atomically renames staged cores into `cores/<stem>/`, and removes the journal directory.
3. If power loss or a crash interrupts promotion, the next startup detects the residual `.promotion` journal and runs `recover_promotion` to roll forward or roll back; all new install/remove operations are rejected until recovery finishes.

#### Zero-Probe Scanning & Deferred Owner Activation

- **Zero native calls during scans**: Launching Manager, scanning game libraries, and browsing the core list read only verified `core.json` manifests and read-only `shinki-emu-probe` results—**no dynamic library is ever loaded and `shinki_emu_query` is never invoked**.
- **Deferred activation**: Manager dispatches activation to a dedicated native owner thread (`FAMILY_OWNER_STACK_BYTES = 8 MiB`) only when the user explicitly triggers one of four actions: `ConfigureGame`, `Defaults`, `Diagnose`, or `Launch`.
- **Host loading & multi-core selection** (`shinki-emu-core-host`): `LoadedFamilyPlugin` handles `dlopen` (or signed mobile bundle resolution), version and vtable validation, optional `shinki.emu.multi_core` v1 negotiation (selecting the target `CoreApi` by logical `plugin_id` or game path), thread-local re-entrancy-guarded diagnostic forwarding, and serialization of all ordinary ABI calls on the owner thread.

---

## Next Steps

- Building or porting an engine core? Continue with the [Core Development & Engine Porting Guide](core-development.md) and [Core ABI & SDK](core-abi.md).
- Writing a localization or resource patch? Read the [Luau Patch Authoring & Sandbox API Guide](patch-authoring.md).
- Looking up build flags, CLI switches, or environment variables? See the [CLI & Environment Reference](cli-reference.md) and [Build from Source](build-and-release.md).
