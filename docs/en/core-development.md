---
title: Core Development & Engine Porting Guide
description: End-to-end engineering guide for building an independent C ABI v3 core with ShinkiEMU CoreKit or adapting an existing open-source visual novel engine for the ShinkiEMU ecosystem.
---

# Core Development & Engine Porting Guide

Every ShinkiEMU engine core is developed, tested, and packaged in its own standalone repository and connects to Manager through **C ABI v3** (`shinki.emu.native.c.v3`), provided by the public [ShinkiEMU CoreKit](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit). Cores run on desktop and Android via local ZIP import or online catalogs without modifying Manager source code.

Before starting, identify which path fits your project:

- **Path A (New first-party or community core)**: Implement a standalone core from scratch for an engine with no existing cross-platform open-source runtime (Rust + `shinki-emu-sdk` recommended); see the companion skill [shinkiemu-new-core](../../.agents/skills/shinkiemu-new-core/SKILL.md).
- **Path B (Porting / adapting an existing open-source engine)**: Wrap an existing community Rust, C, C++, or Python visual novel engine behind C ABI v3; see [shinkiemu-integrate-existing-core](../../.agents/skills/shinkiemu-integrate-existing-core/SKILL.md) and [shinkiemu-upstream](../../.agents/skills/shinkiemu-upstream/SKILL.md).

Pair this guide with [Core ABI and SDK](core-abi.md) for the full ABI contract and memory-ownership semantics.

## Share mechanisms, keep policy in the core

Before adding a helper, check the pinned [CoreKit SDK](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/Source/SDK/shinki-emu-sdk) and [RoukakuEngine](https://github.com/Project-Shinkirou/RoukakuEngine/tree/main/Engine/Source/Runtime) revisions. The links show upstream sources. Verify capabilities against the versions in your build.

- **Host and SDK.** Use negotiated host services for device and window access, input, PCM output and frame submission. Reuse SDK and RoukakuEngine facilities for time conversion, input normalization, font layout and rasterization, graphics, textures, resource access and media. Keep hot loops inside the core and batch PCM buffers, frames or command lists across the ABI. These needs require no new ABI.
- **Engine behavior.** A clock measures elapsed time. The core decides whether a press during voice playback completes a line, skips a delay or advances the script. Keep text reveal, choices, story progression, waits and scheduling in each engine. RoukakuVN stays independent. Share only facilities that make no such decisions.
- **Engine families.** Identify a VM from script structure and behavior. A container such as LNK or AFS alone cannot establish a generation. KID can keep SC3 and BIP as separate VMs behind one core. Share internal operations only after checking operand widths, overflow, writeback and observable timing. Each VM owns its program counter, call stack, registers, random sequence and save semantics. For example, a comparison can be shared even when branch targets and flag writes differ.

Propose an optional SDK helper only when independent engines need the same stable contract. Document the callers, failure and cancellation behavior, platform support and WebAssembly fallback. Gate it behind an opt-in Cargo feature with no new default dependencies. Provide a portable path for native and WebAssembly targets. Preserve the existing host contract for non-Rust cores.

---

## Path A: Building a Standalone Core from Scratch with ShinkiEMU CoreKit

This repository ships a minimal runnable educational core in [`Source/Examples/shinki-emu-tilefix`](../../Source/Examples/shinki-emu-tilefix/) that parses a synthetic 12-byte `TILE v1` checkerboard file, flips colors on Space, and implements the pause extension. The sections below walk through every file in a standard Rust core skeleton.

### 1. Configure `Cargo.toml`

Based on [`Source/Examples/shinki-emu-tilefix/Cargo.toml`](../../Source/Examples/shinki-emu-tilefix/Cargo.toml):

```toml
[package]
name = "shinki-emu-tilefix"
version = "0.1.0"
edition = "2024"
license = "MIT OR Apache-2.0"

[lib]
crate-type = ["rlib", "cdylib"]

[features]
dynamic-plugin-export = []

[dependencies]
shinki-emu-abi = { git = "https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit", rev = "<pin-rev>" }
shinki-emu-sdk = { git = "https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit", rev = "<pin-rev>", default-features = false, features = ["runtime"] }

[build-dependencies]
shinki-emu-build = { git = "https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit", rev = "<pin-rev>" }
```

Key requirements:

- Declare both `rlib` (for unit tests and static linking) and `cdylib` (for `.dll`/`.so`/`.dylib` dynamic core libraries).
- Pin `shinki-emu-abi`, `shinki-emu-sdk`, and `shinki-emu-build` to the **exact same CoreKit commit**, staying ABI v3-compatible with your target Manager release.
- Gate the global C export `shinki_emu_query` behind `dynamic-plugin-export` so multiple cores can be statically linked without symbol collisions.

### 2. Write `build.rs` to Emit the Build Manifest

Based on [`Source/Examples/shinki-emu-tilefix/build.rs`](../../Source/Examples/shinki-emu-tilefix/build.rs):

```rust
use shinki_emu_build::{BuildAsset, CoreBuildManifest, write_core_build_manifest};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for input in ["HOST", "TARGET", "PROFILE"] {
        println!("cargo:rerun-if-env-changed={input}");
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()?;
    let id = "shinki.example.tilefix";
    let mut manifest = CoreBuildManifest::new(id, "rust-cdylib")?;
    for file in ["LICENSE-MIT", "LICENSE-APACHE"] {
        println!("cargo:rerun-if-changed=../../../{file}");
        manifest.licenses.push(BuildAsset {
            source: root.join(file),
            dest: format!("licenses/{id}/{file}"),
        });
    }
    write_core_build_manifest(&manifest)?;
    Ok(())
}
```

`write_core_build_manifest` records the target triple, library kind, bundled assets, and license files at build time so CoreKit's `core-ci` packager can assemble a v2 core ZIP directly.

### 3. Implement the C ABI v3 Entry Point and FFI Boundary in `src/lib.rs`

Based on [`Source/Examples/shinki-emu-tilefix/src/lib.rs`](../../Source/Examples/shinki-emu-tilefix/src/lib.rs), every core entry point must satisfy six rules:

1. **Export `shinki_emu_query`**: Check that `output` is non-null, immediately write `null`, and validate `version == abi::ABI_VERSION` (currently **`3`**). Return `abi::UNSUPPORTED` on mismatch, or write a pointer to the static `abi::CoreApi` table on match. **Never perform file I/O, spawn threads, or install a global logger inside `query`.**

```rust
#[cfg(feature = "dynamic-plugin-export")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shinki_emu_query(
    version: u32,
    output: *mut *const abi::CoreApi,
) -> abi::Status {
    if output.is_null() {
        return abi::INVALID_ARGUMENT;
    }
    unsafe { output.write(std::ptr::null()) };
    if version != abi::ABI_VERSION {
        return abi::UNSUPPORTED;
    }
    unsafe { output.write(&API) };
    abi::OK
}
```

2. **Enforce a `catch_unwind` FFI boundary**: Wrap every callback in a shared `boundary(error, || ...)` helper using `catch_unwind(AssertUnwindSafe(run))`, converting panics into `abi::PANICKED` and a structured `abi::Error`. Rust unwinding must never cross the C ABI.
3. **Return immutable static metadata from `describe`**: Populate `family_id`, `plugin_id`, `version`, `formats`, `capabilities` (including at least `abi::CAP_CPU_SURFACE`), `display_name`, `family_name`, typed configuration fields, and `RenderExtentSupport`.
4. **Use module-owned borrowed storage in `probe`**: Return `abi::NO_MATCH` without recording an error when no supported game layout is found. Dynamically computed `game_id` strings can live in `thread_local! { static GAME_ID: RefCell<String> }`; the host copies any borrowed strings before making the next ordinary call.
5. **Prevent leaks in `open`**: Zero `(*output).session = null_mut()` before validating inputs; verify `request.header.accepts::<abi::OpenRequest>()`, `request.host.header.accepts::<abi::HostServices>()`, `session_epoch != 0`, and configuration entries before spawning workers. If cancellation is observed after startup, stop the worker immediately and return `abi::CANCELLED`.
6. **Handle `cancel` and `close` safely**: The host may invoke `cancel` concurrently, so it must set the cancellation flag lock-free (or under a short lock) and wake any blocked worker. `close` must consume and free the session handle on every outcome and join the worker thread before returning.

### 4. Implement the Worker Thread, CPU Frame Leases & Cooperative Cancellation in `src/session.rs`

Based on [`Source/Examples/shinki-emu-tilefix/src/session.rs`](../../Source/Examples/shinki-emu-tilefix/src/session.rs):

- **Independent engine thread model**: C ABI v3 has no host-driven `advance` callback. The core spawns its own worker thread during `open` to drive the VM, clocks, rendering, and audio. `input()` and `control()` enqueue owned commands onto a bounded channel (e.g. `sync_channel(32)`), while `state()` and `frame()` only read published snapshots without advancing the VM.
- **Immutable CPU frame leases**: Each completed frame is published as an immutable `Arc<Vec<u8>>` with an incrementing `generation`. When the host calls `frame(previous)`:
  - Always populate a complete `FrameIdentity { session_epoch, output_epoch, generation }`—even `FRAME_PENDING` must carry the real `session_epoch` and a nonzero `output_epoch`, otherwise `FrameSurface::validate_cpu` rejects it with `STALE_CONTEXT` or `INVALID_ARGUMENT`.
  - If `identity == previous`, return `FRAME_UNCHANGED` without creating a lease.
  - Otherwise call `shinki_emu_sdk::native::lease_cpu(&published.pixels, &self.leases, |p| p.as_slice())` to issue a zero-copy immutable lease. When the 3-lease in-flight cap is reached, `lease_cpu` returns `None`; answer `CAPACITY` or `FRAME_PENDING` rather than overwriting buffers still leased to the host.
- **Cooperative `CancellationService`**: Use `shinki_emu_sdk::native::ServiceContext` to check both the local `cancelled` flag and the host's `host_cancel.is_cancelled` callback. `Session::cancel()` sets the flag and sends `Command::Wake` to interrupt `recv_timeout` immediately.

### 5. Implement Optional ABI Extensions as Needed

| Extension / Capability | Negotiation | Purpose & Implementation Notes |
|---|---|---|
| **`SessionPauseV1`** | `extension("shinki.emu.session_pause", 1)` | Handles pause/resume when Manager's overlay menu opens or mobile apps background; demonstrated in `tilefix` (must validate `paused <= 1`). |
| **`GpuSceneServiceV1/V2/V3`** | Check `OpenRequest.header.size` covers `OpenRequestGpuV1` | Submits `SceneCommand` streams to the host WGPU device via `shinki_emu_sdk::gpu_scene::SceneOutput`; falls back automatically to CPU leases on older hosts or headless runs. |
| **`AsyncTextServiceV1`** | Declare `CAP_TEXT_HOOK \| CAP_ASYNC_TEXT` in `capabilities` + `OpenRequestTextV1` | Non-blocking live translation and Luau text extensions; animations and audio keep running while translation is in flight. |
| **`PatchTransformV1`** | `extension("shinki.emu.patch_transform", 1)` | Exposes engine-specific native transforms to `ctx.transform(op, buf, args)` in sandboxed Luau patches; receives only raw bytes and JSON, never filesystem paths. |
| **`ConfigPathsV1`** | `extension("shinki.emu.config_paths", 1)` | Declares file-extension filters for string path config fields and performs read-only validation on the owner thread when the user picks a file. |
| **`AndroidContextV1`** | `extension("shinki.emu.android_context", 1)` | Android dynamic cores only: receives `JavaVM*` and a process-lifetime Application JNI global reference before `initialize` (never an `Activity` or thread-local `JNIEnv*`). |
| **`OpenRequestDirectoriesV1`** | Check `OpenRequest.header.size` covers the extended header | OpenHarmony only: supplies the Ability's `cacheDir` (temporary decoded files) and `filesDir` (persistent data); the core must copy borrowed paths during `open`. |

### 6. Build, Headless Replay Acceptance & Local Package Import

#### Step 1: Compile the Dynamic Core

```sh
cargo build --locked --release -p shinki-emu-tilefix --features dynamic-plugin-export
```

Outputs land at `target/release/shinki_emu_tilefix.dll` (Windows), `libshinki_emu_tilefix.so` (Linux), or `libshinki_emu_tilefix.dylib` (macOS).

#### Step 2: Verify Frame Output and Input Replay with `shinki-emu-headless` and `replay.json`

Create a valid 12-byte `tilefix.dat` fixture (magic `TILE`, version `1`, little-endian width/height `64×64`, and RGB bytes), then run headless acceptance against [`Source/Examples/shinki-emu-tilefix/replay.json`](../../Source/Examples/shinki-emu-tilefix/replay.json):

```json
[
  {"schema":"roukaku.user_input_sequence.v1","session":"tilefix","sequence":1,"tick":1,"event":{"type":"checkpoint","id":"initial"}},
  {"schema":"roukaku.user_input_sequence.v1","session":"tilefix","sequence":2,"tick":10,"event":{"type":"keyboard","physical_key":"Space","logical_key":" ","state":"pressed","repeat":false}},
  {"schema":"roukaku.user_input_sequence.v1","session":"tilefix","sequence":3,"tick":11,"event":{"type":"keyboard","physical_key":"Space","logical_key":" ","state":"released","repeat":false}},
  {"schema":"roukaku.user_input_sequence.v1","session":"tilefix","sequence":4,"tick":30,"event":{"type":"checkpoint","id":"after-space"}}
]
```

```sh
cargo run --locked -p shinki-emu-headless -- run \
  --core target/release/shinki_emu_tilefix.dll \
  --game-dir .work/tilefix-fixture \
  --script Source/Examples/shinki-emu-tilefix/replay.json \
  --frames 60 \
  --output .work/tilefix-run
```

Inspect `.work/tilefix-run/initial.png`, `after-space.png` (showing flipped checkerboard colors after Space), and `run.json` (containing canonical pixel hashes).

#### Step 3: Package as a v2 Core ZIP and Import Locally in Manager

Desktop and Android standalone v2 core ZIPs use the following layout (see the [CoreKit self-describing core package spec](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/blob/main/tools/core-ci/README.md#self-describing-core-packages)):

```text
core.json                        # schema = "shinki.emu.core_package.v2"
source-commit.txt                # 40-char lowercase hex commit hash (required for official first-party cores only)
shinki_emu_<core>.dll            # or libshinki_emu_<core>.so / .dylib
Resources/                       # Optional: core-bundled runtime resources
licenses/<plugin_id>/...         # Full licenses and third-party notices
```

Minimal `core.json` (`shinki.emu.core_package.v2`) example:

```json
{
  "schema": "shinki.emu.core_package.v2",
  "plugin_id": "community.example.mycore",
  "library": "shinki_emu_mycore.dll",
  "version": "0.1.0",
  "abi": "shinki.emu.native.c.v3",
  "runtime": {
    "display_name": "My Example Core",
    "target": "x86_64-pc-windows-msvc",
    "android_context": "optional",
    "implementations": [
      { "plugin_id": "community.example.mycore", "family_id": "fvp" }
    ]
  },
  "files": [
    { "path": "shinki_emu_mycore.dll", "sha256": "<64-hex>" },
    { "path": "licenses/community.example.mycore/LICENSE", "sha256": "<64-hex>" }
  ]
}
```

> [!IMPORTANT]
> 1. Every `family_id` listed in `runtime.implementations` must exist in Manager's [`build/engine-families.toml`](../../build/engine-families.toml); otherwise Manager rejects installation with `SHINKI_EMU_CORE_PACKAGE_UNKNOWN_FAMILY`. If you are targeting a brand-new engine family, first submit its family registration and read-only detector to Manager (see [Architecture → Adding a New Engine Family Detector](architecture.md#adding-a-new-engine-family-detector)).
> 2. [`Source/Examples/shinki-emu-tilefix/core.toml`](../../Source/Examples/shinki-emu-tilefix/core.toml) is strictly for local experimentation. **Never** register `shinki.example.tilefix` in production `build/cores.toml` or Manager.

Open Manager, go to **Cores → Local import**, select the ZIP, restart Manager, and run configuration, diagnosis, and gameplay launch acceptance against a real game directory.

---

## Path B: Porting or Adapting an Existing Open-Source Engine

When a mature open-source runtime already exists (such as `rfvp`, `siglus_rs`, `art3m1s-core`, `impacto`, `renpy`, `cmvs-rs`, or `CrySirror`), keep host integration minimally invasive, cleanly layered, and respectful of upstream.

### 1. Dedicated Adapter Repository vs. Organization Fork

- **Prefer a dedicated adapter repository**: If upstream exposes a stable public library API (a Rust crate or C/C++ library), create a standalone adapter repo that pins an exact upstream commit and contains only CoreKit glue, thread bridging, and packaging workflows.
- **Branch discipline when a fork is unavoidable**: If upstream ships only an executable or requires hooks into rendering, audio, or I/O entry points:
  - Keep portable upstream-ready bug fixes on a clean `main` / `master` history—**never mix CoreKit glue or ShinkiEMU CI workflows into it**;
  - Isolate host adaptation and packaging onto a dedicated integration branch (typically `shinki` or a focused feature branch) and document every unavoidable divergence in `MODIFICATIONS.md`;
  - Track upstream commits regularly and upstream any general fixes whenever practical.

### 2. Cross-Repository Issue & Change Ownership

Following [`.agents/skills/shinkiemu-upstream/SKILL.md`](../../.agents/skills/shinkiemu-upstream/SKILL.md), route every change to its owning repository rather than combining unrelated layers in a single PR:

| Change Type | Owning Repository | Notes |
|---|---|---|
| Portable engine script VM, archive unpacking, rendering, or native save fixes | **Upstream project** | Reproduce in standalone upstream first and send general fixes upstream; never skip upstream discussion for breaking refactors. |
| CoreKit glue, host audio/frame/pause adaptation, cross-platform dependencies, v2 packaging | **Independent core producer repository** | Repository URLs are listed in [`build/core-producers.toml`](../../build/core-producers.toml). |
| C ABI v3 protocol, extension structs, `shinki_emu.h`, shared SDK/build helpers | [`ShinkiEMU-CoreKit`](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) | Regenerate `shinki_emu.h` with `cbindgen 0.29.2` after any ABI change. |
| Read-only 84-family detection, core ranking, Manager UI/filters/stores/patch host | **`ShinkiEMU` (this repository)** | Contains zero engine core runtime code. |
| Per-title presets, compatibility reports, Luau patch recipes, core release catalog | [`shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata) | Bound strictly by release fingerprints; never hardcode title special cases into generic scanners. |

### 3. Save Semantics, License Compliance & Attribution

- **Preserve native save semantics**: Stay compatible with upstream or original Windows save layouts whenever possible, and never overwrite or corrupt original game data. Per-title parameters must be discovered from original files or supplied via release-bound metadata and Luau patches—never hardcoded by game title or EXE filename.
- **License & source-provenance obligations**:
  - Bundle upstream licenses, `THIRD_PARTY_NOTICES.md`, `MODIFICATIONS.md`, and licenses for all embedded fonts and native libraries;
  - **GPL / AGPL / LGPL / MPL compliance**: First-party GPL-3.0 cores ship a 40-character `source-commit.txt` pointing to the exact public commit; external forks record upstream repository, ref, commit, and adapter commit inside `core.json`'s `identity`. AGPL-3.0 cores (such as `ReMinori`) and GPL-2.0 cores (such as `impacto`) remain strictly isolated as standalone packages so incompatible licenses never taint Manager or other cores.
- **Preserve contributor attribution**: Encourage contributors to open upstream PRs directly. When maintainers forward portable commits, prefer `git cherry-pick -x`, keep Git Author and Committer distinct, verify Co-author trailers and upstream AI policies, and never forge signatures or DCO sign-offs.

### 4. Multi-Engine Single-Library Support (`shinki.emu.multi_core` v1)

When one engine project covers multiple visual novel families (for instance, `CrySirror` exposes 33 logical engines from a single dynamic library), you do not need to split it into dozens of binaries:

1. Respond to extension name `"shinki.emu.multi_core"`, version `1`, in `CoreApi::extension`, returning this C table (layout defined in [`Source/Manager/shinki-emu-core-host/src/family_loader.rs`](../../Source/Manager/shinki-emu-core-host/src/family_loader.rs)):

```c
typedef struct MultiCoreV1 {
    uint32_t size;
    ShinkiStatus (*select_game)(ShinkiBytes game_path, const ShinkiCoreApi **out_api, ShinkiError *out_error);
    ShinkiStatus (*select_plugin)(ShinkiBytes plugin_id, const ShinkiCoreApi **out_api, ShinkiError *out_error);
} MultiCoreV1;
```

2. `select_plugin` maps a logical `plugin_id` (such as `crysirror-qlie`) to that sub-engine's resident `CoreApi` pointer; `select_game` serves direct path-based callers without an explicit logical ID.
3. List every selectable logical implementation (`plugin_id` and `family_id`), sorted by `plugin_id`, in `core.json` under `runtime.implementations`. The outer package `plugin_id` identifies the installation unit only; Manager exposes solely the IDs declared in `implementations`.

---

## 3. Official Inventory Registration & Release Acceptance Checklist

Community cores can be distributed directly via local ZIPs or third-party core feeds with **no changes to the Manager repository**. Maintainers update the two manifests below only when bringing a core into Project-Shinkirou's official build matrix or signed mobile assembly pipelines.

### 1. `build/cores.toml` (`shinki.emu.build_cores.v2`)

[`build/cores.toml`](../../build/cores.toml) is the single manifest for official target coverage and mobile bundling policy:

```toml
[[cores]]
id = "rfvp"                              # Outer package ID (case-sensitive)
family_id = "fvp"                        # Must match an entry in build/engine-families.toml
display_name = "RFVP"
family_name = "FVP"
license = "MPL-2.0"                      # SPDX expression
resources = []
licenses = []                            # License paths relative to the ShinkiEMU repo root
adapter_licenses = ["LICENSE", "crates/shinki-emu-rfvp/MODIFICATIONS.md"] # Paths relative to the core repo root
supported_targets = [                    # Rust targets shipped as standalone core ZIPs
  "x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu",
  "aarch64-apple-darwin", "x86_64-apple-darwin",
  "aarch64-linux-android", "x86_64-linux-android"
]
ios_framework = true                     # Eligible for signed iOS Framework assembly (optional ios_resource_subdir)
# ohos_hap = { library = "libshinki_emu_core_musica.so", abis = ["arm64-v8a"] } # Optional: OHOS HAP library declaration
android_dynamic = { minimum_release = 4, requires_context = true } # Minimum Android dynamic release and AndroidContextV1 requirement

# Multi-engine cores declare all logical sub-cores via logical_cores (e.g. CrySirror):
# logical_cores = [{ id = "crysirror-qlie", family_id = "qlie", family_name = "QLIE" }, ...]

[cores.attribution]                      # Required for third-party adaptation forks; omit for first-party cores
adapter_branch = "fix/sakura-font"       # Adapter branch shown for provenance
release_sequence = 4                     # Official release sequence number
upstream_identity = { repo = "https://github.com/xmoezzz/rfvp", ref_kind = "tag", ref_name = "0.7.0", commit = "99435f22e94eaec27c0c1b9f22cc2a6b1910d7d1" }

[[cores.blocked]]                        # Every matrix target omitted from supported_targets must state its actual blocker
target = "aarch64-unknown-linux-ohos"
reason = "..."
```

### 2. `build/core-producers.toml`

[`build/core-producers.toml`](../../build/core-producers.toml) records each official external core repository URL and reviewed release commit (plus `host_commit` for Android host bridges required by `kirikiroid2-web` and `krkr2`). It drives identity reporting and signed mobile input verification without adding any core to Manager's Cargo dependency graph.

### 3. Core Release Acceptance Checklist

Compiling cleanly or recognizing a directory does **not** meet release criteria. Before cutting a core release or opening an official core catalog PR, verify every item below on each declared target platform:

- [ ] **Zero-probe & deferred activation**: Start Manager, open the **Cores** page, and scan the game library; confirm the target core dynamic library is **not loaded** (verify via debugger module list or diagnostic logs).
- [ ] **Real game launch & sustained frames**: Import the actual deliverable v2 core ZIP through Manager (not just `cargo test`), launch at least one lawfully owned commercial title, confirm clean rendering and legible CJK/Latin text, and capture frame evidence via `shinki-emu-headless` or on-device screenshots.
- [ ] **Real audio & clock sync**: Verify BGM, voice, and SFX playback on a real audio device with no crackling, stalls, or clock drift (`nullaudiodevice` is for headless logic regressions only and does not validate audio output).
- [ ] **Pause, resume & lifecycle**: Confirm visuals and audio pause cleanly and resume seamlessly when opening Manager's overlay menu, unfocusing/minimizing the window, or backgrounding/foregrounding on mobile.
- [ ] **Native save/load persistence**: Save in-game, close the session, reopen, and load the save; verify progress, sprites, BGM, and global read-state restore accurately without modifying any original game asset files.
- [ ] **Same-process close & reopen**: Without exiting Manager, close the game and relaunch the same title (and switch to a different title), verifying zero reload conflicts, thread leaks, stale global state, or crashes.
- [ ] **Compliance & artifact checks**: Verify `core.json` installs cleanly in Manager, `licenses/` and `MODIFICATIONS.md` are complete, first-party cores contain an exact 40-char `source-commit.txt`, external fork commits are publicly reachable in their repositories, and every unsupported target carries an honest `[[cores.blocked]]` reason.
