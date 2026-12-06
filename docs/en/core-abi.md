---
title: Core ABI and SDK
description: C ABI v3 lifecycle, owner threads, CPU leases and core packages.
---

# Core ABI and SDK

## Architecture & Lifecycle Overview

```mermaid
sequenceDiagram
  participant Host as Manager / Headless (Host Owner Thread)
  participant Core as Native Core (Core Owner Thread)
  Host->>Core: query() → CoreApi v3 table
  Host->>Core: initialize() / describe()
  Host->>Core: open(config, host_services) → session handle
  loop Active Session
    Host->>Core: input() / control() (owned events queued)
    Core-->>Host: state() / frame() (published state & immutable CPU frame lease)
    Host->>Core: release_frame(lease) (returned once after upload)
  end
  Host->>Core: cancel() (concurrent wakeup of blocking native calls)
  Host->>Core: close() (joins workers & consumes handle)
```

| Capability (`Descriptor.capabilities`) | Bit | Meaning |
|---|---|---|
| `CAP_NATIVE_SCRIPT_IDENTITY` | `64` | Validates converted script hash and isolates saves/read state |
| `CAP_CONFIGURED_FONT_PRIORITY` | `128` | Prefers configured font over script/restored font hints |
| `CAP_NATIVE_EMBEDDED_TEXT` | `256` | Native SC operands support offline embedded Unicode text (Musica) |
| `CAP_NATIVE_NAME_RESOURCES` | `512` | Reads name constants from native SC with read-only EXE fallback |
| `CAP_AUTHORED_GALLERY_CLIP` | `1024` | Draws authored gallery layers with logical clip rectangles |

## Protocol and entry point

The native protocol is `shinki.emu.native.c.v3`, with numeric ABI version **3**. Dynamic cores export `shinki_emu_query`; static integration uses the same Query function shape. The public [CoreKit](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) repository owns the Rust contract in `Source/FamilyApi/shinki-emu-abi` and its generated [C header](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/blob/main/Source/FamilyApi/shinki-emu-abi/include/shinki_emu.h). Use this header from the CoreKit revision selected by your consumer. After changing the Rust types, install cbindgen 0.29.2 and regenerate the header from the CoreKit repository root:

```sh
cargo install --locked cbindgen@0.29.2
mkdir -p .work
abi=Source/FamilyApi/shinki-emu-abi
cargo metadata --locked --format-version 1 > .work/metadata.json
cbindgen --config "$abi/cbindgen.toml" --crate shinki-emu-abi --metadata .work/metadata.json --output "$abi/include/shinki_emu.h" "$abi"
```

Commit the regenerated header in CoreKit. [CoreKit CI](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/blob/main/.github/workflows/abi.yml) checks it against regeneration and validates C syntax. The `--metadata` input keeps cbindgen's own `cargo metadata` call from rewriting `Cargo.lock`.

Only C-layout values cross the boundary: versioned headers, bounded borrowed spans, opaque handles, status codes and function pointers. No Rust-owned containers or unwinding cross the ABI. Libraries and immutable descriptor storage remain resident. Query accepts a version and an output table pointer; unsupported versions leave the output null. Query does no I/O, starts no workers and installs no logger.

Manager negotiates `shinki.emu.input_pointer_cancel` v1 before sending `INPUT_POINTER_CANCEL`. This withdraws a held button without a click and uses its last accepted position when no frame is current. Release from a real click is still `INPUT_POINTER_BUTTON`; older cores continue to receive legacy release events.

## Directory recognition

`shinki_emu_manager_core::detection::detect_game_directory(&Path, &NativeCancellation)` returns `Result<Vec<EngineDetection>, DetectionError>`. A detection contains only `family_id` and `format`; it is independent of installed plugins and native `FamilyProbeCandidate` reports. One result per family is returned in family-ID order. Multiple families require caller selection; an empty vector means unrecognized. Recognition does not establish implementation compatibility or successful execution.

The detector reads files in the root, `Data`, `Data/pack`, `StartData`, `game` and `USRDIR`, matching directory names case-insensitively. It skips links and special files, limits enumeration to 4,096 entries/1,024 files, and limits physical reads to 16 MiB total and 4 MiB per opened file handle. Reopened parsing stages still share the total budget. Cancellation is checked between reads and parser stages; blocked filesystem calls cannot be interrupted. I/O, cancellation and read-limit failures return errors, never partial candidates or cacheable no-match results. Malformed/truncated format candidates are rejected while other files remain eligible. `detection::CACHE_VERSION` changes with recognition rules; caches must also track directory-content changes.
Select.ini's first valid tab-separated append entry is also resolved, without following links or escaping the selected root. Valid Musica keys enable bounded archive-alias discovery, including nested aliases; patch receipts supply confined profile/archive/loose-script paths. Consecutive PAZ `A`–`Z` volumes are read as one logical stream. These paths share the same fixed limits. Coverage is format-specific, not a claim that every input accepted by an engine can be uniquely identified without execution.

The registered families from `build/cores.toml` use these checks:

| Family ID | Resource checks | Coverage limits |
| --- | --- | --- |
| `fvp` | HCB/BCH system-descriptor pointer, entry point, title boundary and syscall records | Magic-less; filename suffix routes structural parsing, never establishes a match |
| `siglus` | Scene PCK/CHS headers/ranges, optional `pack_scn`, and the first valid Select.ini append (UTF-8/CP932) | Unsafe or missing active appends do not fall through to later entries; keys remain launch validation |
| `artemis` | PF2/6/8 complete bounded index with a `system.ini` entry and resource ranges | No project-less PF admission |
| `musica` | Bounded check of a keys.v2 profile marker, script and system archive layout, and contiguous volume names; a patch receipt can declare safe aliases | Candidate only. No key or archive is decoded; an installed core's native probe is authoritative |
| `softpal` | Sv20 header/entry point, directly or in a validated PAC index; initial archive.dat profile paths, including manifests inside data.pac/csv.pac | Profile zero only, matching native bootstrap; no later-profile substitution or executable/appid whitelist; outside-root paths and non-PAC wrappers remain unidentified |
| `krkr` | XP3 index structure, or a literal Scripts.execStorage bootstrap whose actual target contains KiriKiri builtin calls outside comments/strings | Dynamic/computed loose TJS, ambiguous scripts, embedded-EXE XP3 and custom archives remain unidentified |
| `ethornell` | In the candidate root: BURIKO ARC20 index, or PackFile index containing `ipl._bp`; resource ranges | Does not decompress bootstrap scripts or establish VM compatibility |
| `cmvs` | CPZ3/5/6/7 fixed headers and index ranges, or PS2A script segments | CPZ1/2 remain unknown; encrypted indexes/checksums/profile compatibility remain launch checks |
| `lucifen` | Root `SCRIPT.LPK` (case-insensitive), LPK1 signature and in-file index range | The selected core validates the encrypted index, `gameinit.sob`, and startup resources at launch |
| `adv32` | Root `AdvData/MES/start.mes` (case-insensitive), with a supported MES dialect marker and a valid entry-offset table | The selected core validates bytecode instructions and entrypoint boundaries at launch |
| `leaf` | Candidate-root KCAP or LAC archive with a valid directory and a nonempty same-stem BNR/TXT scenario pair | No executable or title matching; archive contents and startup are validated by the selected core |
| `mages` | MPK v2 complete bounded index and resource ranges | MPK alone identifies the family, not Impacto's selected runtime profile |
| `renpy` | RPA2/3 header/index, RPC2 slots, or bounded legacy zlib-RPYC with a complete pickle opcode stream declaring a serialized renpy.ast object | Pickle is inspected as bytes, never imported/constructed/executed. Generic zlib/pickle, RPA1 and source-only layouts remain unidentified |

Additional checks identify classic formats such as YU-RIS YPF, Yuka System YKC, Shiina Rio WARC, LiveMaker VF, EntisGLS CSX and LC-Script Engine archive/index pairs. They verify signatures, index geometry or companion files independently of core installation. Display names follow the [VNDB engine table](https://dl.vndb.org/dump/). The format references are [GARbro](https://github.com/morkt/GARbro/tree/b09ee4570ccb1daf6ac56710ee8934dc0b8baeb0/ArcFormats), [FuckGalEngine](https://github.com/Inori/FuckGalEngine/tree/c966c2bf82975d078beb3b9c0b53f7390d3618d9), [VNTranslationTools](https://github.com/arcusmaximus/VNTranslationTools/tree/36fbe909d02f2e9bb187443e03e2df595f56bfec/VNTextPatch.Shared/Scripts).

The CrySirror package shares one dynamic library across its 33 logical engines. Additional recognition uses the installed bootstrap layouts below. Each check shares the directory scan budget.

| Families | Resource checks |
| --- | --- |
| AVG32, RealLive | Gameexe.ini with PDT resources or Seen.txt |
| CatSystem2, System4, CVNS, ExHibit | Startup configuration with its declared KIF, AIN, PSS or RLD resource |
| Majiro, SugarPot, codeX RScript, N-System, N2System, WillPlus | Archive index bounds, startup banks and engine-specific markers |
| System-NNN, Malie | Installed boot paths or engine configuration and encrypted banks. The selected core checks the callback ABI or archive profile |
| CM3D2, COM3D2, AmanatsuLocation, Unity | Scoped player data, serialized settings, script banks and Mono or IL2CPP layout |
| Cocos2d-x, TyranoScript, Flash, Naughty Dog | Lua or JavaScript bootstrap, KAG scripts, standalone SWF, or the PS3 game archive and manifest |


The detector uses bounded file signatures, structural checks and declared paths, not engine format libraries or game titles. Scans and library/core lists use the detector, the data-only `core_catalog` and validated `core.json` identities without querying native providers. A tentative match does not automatically bind a core.

The deferred owner activates one selected plugin for explicit advanced configuration, diagnosis, or launch. Activation completion is asynchronous; diagnosis does not open a game. Launch obtains a fresh selected probe and retains the existing open-time recheck. Resident packages and pending updates still require restart; there is no automatic alternate-core fallback. Unknown plugins/bare libraries remain visible without discovery queries.

For file patches, `ctx.transform(operation, bytes, parameters)` invokes the selected installed core's optional `shinki.emu.patch_transform` v1 table on the native owner thread. The core receives resource bytes and JSON, not a game path or writable handle. The patch worker still owns file authorization, staging and rollback. Old engine-specific Lua bindings are not part of this interface.

Advanced-configuration failures belong to the current game/plugin or selected defaults plugin, independently of global notifications. Dismissing a notice or viewing another game keeps the original error associated with its selection; retry, success, or choosing another implementation clears or changes that selection's reason.

Existing schema-7 game IDs, locations, family IDs and nullable `GameSettings.emulator_id` remain intact. Per-game family/format recognition and deferred receipt strings use the existing `app_state` store; no fake plugin ID or duplicate library record is introduced. Cache format 2 stores detector results, keyed by `detection::CACHE_VERSION` and bounded before/after resource stamps, independently of installed cores. Old caches miss; cancellation, I/O and read-limit errors never become no-match results or negative entries.

When a scan fails but its owner remains available, the user can retry recognition in the same application session. Existing records are kept; retry does not initialize cores. A failed owner or inventory startup still requires restart.

## Lifecycle

1. **query** obtains the immutable `CoreApi` table; validate the version, size and required function pointers.
2. **initialize** attaches diagnostics before ordinary core activity.
3. **describe** returns family/plugin identity, version, formats, typed configuration and capabilities. CPU surfaces are required. A nonzero render extent is legal only when the descriptor declares and bounds it.
4. **probe** examines a game directory. `NO_MATCH` is normal; probe strings borrow module storage until the next ordinary call, so the host copies needed metadata first.
5. **open** validates configuration and creates a native session. A failed open cleans up and returns a null session. Successful output includes session/context/output identities and surface metadata.
6. **input** enqueues owned, ordered input; **control** requests pause, resume or a retained retry-safe operation. Pointer coordinates refer to the displayed frame's raster pixels and identity.
7. **state** and **frame** read published state and surfaces. Polling never advances the VM. Failed sessions expose typed errors; retry is offered only when the core declares it safe.
8. **cancel** may run concurrently and must wake blocked native services. It must not wait behind the operation it is cancelling.
9. **close** consumes the handle on every outcome, joins workers and ends callbacks before returning. The host blocks new cancellation calls and waits for in-flight cancellation before closing.
10. **extension** negotiates a named, versioned C table. Unknown extensions return `UNSUPPORTED` with null output. `shinki.module_owner` provides an optional owner for real cross-session resources, created/destroyed on the module owner thread after sessions end.

`shinki.emu.config_paths` version 1 optionally adds extension filters and read-only validators to existing path fields. The host copies the bounded metadata at activation and sends an absolute native path from the platform picker to the validator on the owner thread. A rejected selection leaves the saved value unchanged. Cores without the extension keep their existing unfiltered picker and open-time validation; the ABI v3 descriptor and configuration fields are unchanged.

An explicitly activated Android dynamic core may expose `shinki.emu.android_context` version `1` (`AndroidContextV1`, ABI v3 header). Before `initialize`, the host binds the loaded module to the Java VM and a process-lifetime JNI global reference to the application context. An Activity or thread-local `JNIEnv*` is not a valid input. Repeating the binding with the same pointers is safe. Core discovery and installation do not call this extension.

The OpenHarmony host supplies the Ability's `cacheDir` and `filesDir` in `OpenRequestDirectoriesV1`. The request keeps the `OpenRequestGpuV1` prefix. Cores check the request size before reading either directory; an empty byte string means it was not supplied. Absolute UTF-8 paths are borrowed until `open` returns, so cores copy any paths they keep. Use `cacheDir` for temporary media files and `filesDir` for persistent data, scoped by core and game.

Ordinary ABI calls are serialized on the host's owner thread. The core's native owner drives its own VM, render/audio scheduling and resource lifetimes. Manager supplies input, control and host services; there is no host advance callback. Cancellation and epoch checks reject late results from obsolete sessions or output generations.

The shared Rust diagnostic bridge forwards each original event once. If a host callback emits tracing events into the same statically linked subscriber, those nested events are not forwarded back through the ABI. A thread-local guard covers formatting and the callback, resets on return or unwind, and leaves other threads and subsequent events independent. This applies to every core using `shinki-emu-abi/diagnostic-bridge`, without changing log levels or worker stack budgets.

## Multiple logical cores in one library

The optional `shinki.emu.multi_core` version 1 extension returns an immutable,
library-lifetime C table. Its fields, in order, are `uint32_t size` and two
callbacks with the signature
`Status(Bytes selector, const CoreApi **out, Error *error)`. The first callback accepts an
installed game directory and the second accepts a logical plugin ID.
Both return an ordinary ABI v3 `CoreApi` for the selected logical core. An
unrecognized selector returns `NO_MATCH` with a null output. Selection may inspect
game resources read-only. It happens before initialization and creates no session.

The selected table owns its ordinary descriptor, capability negotiation,
initialization and session operations. Headless selects by game directory.
Manager activation selects by the catalog plugin ID and compares the returned
descriptor to that ID and its family. Libraries without the extension use the
normal ABI v3 entry point.

## Optional GPU scene service

`OpenRequestGpuV1` retains the complete `OpenRequestTextV1` prefix and appends a pointer to `GpuSceneServiceV1`. A new core first checks the request size, then the table version, size and callbacks. An absent service, or `UNSUPPORTED` from `create`, selects CPU leases before the session starts. The core must still support CPU output for older hosts and headless use. ABI version 3 and the core entry point are unchanged.

Manager owns the WGPU device and queue. The core gets an opaque session-scoped target ID and submits ordered C-layout draw commands. The SDK borrows commands for the call and provides retain/release callbacks for immutable texture and glyph assets. Manager draws into its own texture and samples it directly or feeds it to the selected filter. No device, Rust object or framebuffer pixels cross the ABI during ordinary presentation. The host stamps frame generations and rejects submissions from closed sessions; replacing a target does not reset the session's generation.

`shinki_emu_sdk::gpu_scene::SceneOutput` selects the transport at open, owns the target, and rebuilds it without renegotiating. A core whose entire command stream fits v1 opens with `SceneRequirements::Sprites`, calls `submit(&frame, logical)`, and publishes base CPU leases only for the pixels returned by the offscreen branch. Call `capture()` on the hosted branch only for events that actually need its pixels. Musica uses this path and captures for save thumbnails.

`GpuSceneServiceV2` adds a size-advertised `present_raster` callback after the unchanged v1 prefix; the prefix's version stays 1. This callback publishes an effect already composed by the core's CPU canvas. Both callbacks share the target's sequence and host output generation, and the base frame API stays pending. The host retains the immutable effect raster and uploads it only when it displays that raster. ADV32 requests `SpritesWithNativeRaster` when hardware compositing is enabled. Its ordinary scene frames stay on the host GPU, and screen break captures its frozen input once on entry if needed. Existing CPU save composition is unchanged.

Without the required table, such as on older hosts, headless, Android's current Skia/Vulkan stage or OpenHarmony's software stage, the SDK keeps the original offscreen/CPU lease flow for the whole session. CMVS deliberately uses the SDK offscreen path: besides camera, mesh/projective and crossfade commands absent from the wire, a masked family needs an intermediate pass, a byte-precise alpha LUT and a GPU-produced texture source at the original insertion point. Any hosted CMVS implementation must reproduce these on the same device before it can opt in. Lucifen already publishes immutable snapshots of its mutable CPU canvas through `native::lease_cpu`; it has no scene-command producer to feed the hosted path.

## Converted-game compatibility

The `Descriptor.capabilities` mask carries optional semantic bits; ABI
version 3, its C layout and fingerprint are unchanged:

- `CAP_NATIVE_SCRIPT_IDENTITY` (64): validate an explicit converted-script hash,
  isolate that script's saves/read state, and retain the existing namespace for
  markerless games.
- `CAP_CONFIGURED_FONT_PRIORITY` (128): a configured font takes priority over
  authored/restored primary face choices, including ruby and UI text.
- `CAP_NATIVE_EMBEDDED_TEXT` (256): native SC display operands decode literal
  Unicode scalar escapes, allowing offline-embedded translations without runtime tables.
- `CAP_NATIVE_NAME_RESOURCES` (512): native SC name constants, original live/history
  display rules and read-only EXE fallback. Yorino requires 256|512=768; its EXE is unchanged.
- `CAP_AUTHORED_GALLERY_CLIP` (1024): supports logical `clip` rectangles on
  authored gallery layers. The Perseus gallery conversion requires this bit.

A Luau recipe can return `required_capabilities = 192` beside `plugin_id` and
`configuration` in its output profile. The receipt retains this requirement.
Manager preserves a recognized game and its receipt strings during native-free import.
Typed configuration and required capabilities are checked against only the selected
native descriptor on explicit advanced configuration or launch, before opening.
Automatic import still rejects a receipt changed after conversion.
Missing capabilities fail closed with a core-update diagnostic; unknown requirements
reject the profile rather than being ignored. Version strings and filenames
are not feature evidence. Legacy profiles omit the
field and require zero bits; zero is also omitted from new serialized receipts.

Musica embedding profiles require 256 (Yorino: 768); RFVP native GBK/font profiles require 192.
Both use this same descriptor/receipt check, with no version-string fallback.

## Text replacement levels

The descriptor capability bits are the source of truth: no `CAP_TEXT_HOOK` means **none**; `CAP_TEXT_HOOK` alone means **synchronous**; `CAP_TEXT_HOOK | CAP_ASYNC_TEXT` means **async-v1**. `CAP_ASYNC_TEXT` without the hook bit is invalid. Check the loaded core's descriptor rather than inferring support from its producer or version. A core may adopt synchronous replacement without changing its scheduling model.

ABI version remains **3**. `OpenRequestTextV1` embeds the unchanged base `OpenRequest` and appends a pointer to `AsyncTextServiceV1` (version 1 and explicit size). The host sets the base header size to cover the wrapper. Cores read the tail only when that size covers the wrapper, then validate the service version, size and callbacks. A null pointer disables replacement. Base-only external binaries keep using the unchanged `HostServices.text` synchronous callbacks. An async-v1 core never falls back to the synchronous path.

`submit` copies bounded text items before returning; `poll` returns `PENDING` immediately until completion. Only text advance waits: rendering, animations, input and audio keep running. Results retain the replacement semantics, item IDs and `(session_epoch, context_epoch, request_id)` identity. Request IDs increase within a context. Repeating an unacknowledged submit is idempotent. `CAPACITY` reports the required caller-owned buffers without executing the provider or extensions twice; completed output remains available until `acknowledge`. `cancel` retires only the matching request, while `invalidate` advances the context and discards old requests, source context and provider cache. Callbacks may not wait for network or script completion.

Manager uses the provider's `AsyncTranslationService` behind both paths; the synchronous compatibility callback waits for the same result. Musica submits once and polls with retained buffers from its native pump, without suspending audio. Enter, Space, primary click or Ctrl skips pending translation and displays the original replacement input; the input is consumed so it does not also advance that line. Skip mode also skips pending translation. Skip, load, rollback and close discard late completions; retries retain the failed text event and identity without rerunning the VM.


## CPU surface leases

A Ready `FrameSurface` carries actual dimensions, stride, pixel/color/row metadata, identity and one immutable CPU lease. Validate the metadata and epoch before adopting it. Pending and Unchanged frames do not carry pixel ownership. Preserve the declared raster/logical geometry and color interpretation.

Every `frame` result carries the session's real identity, Pending and Unchanged included: `identity.session_epoch` is the `OpenRequest.session_epoch` given to `open`, `identity.output_epoch` is the nonzero output epoch that `open` returned and `state` reports, and `reserved` is 0. Pending may use generation 0 before the first published frame; its lease stays empty (null pixels and owner, length 0, no release callback). Unchanged repeats the caller's nonzero generation. Ready requires a nonzero generation and a lease of exactly `stride × raster height` bytes. The host adopts every result through `FrameSurface::validate_cpu(session_epoch)`, so an all-zero Pending identity fails with `STALE_CONTEXT` and a zero output epoch with `INVALID_ARGUMENT`. `shinki_emu_sdk::native::lease_cpu` creates only the lease and returns `None` while three leases are outstanding; the core fills in the identity itself and answers Pending in that case. Core tests should pass each returned surface through `validate_cpu`.

Return each lease exactly once, only after the real upload API no longer reads its pixels. The lease's owner and release callback remain valid after session close and on another thread; release must not touch the VM, device, window, session or host services. Retaining a frame does not keep gameplay alive, nor permit overwriting leased pixels. The ABI's `CpuFrame` wrapper releases an adopted lease even when validation fails.

## SDK ownership

CoreKit's [SDK](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/Source/SDK/shinki-emu-sdk) contains shared mechanisms, not a second game runtime. Its `runtime` values stay inside the process. `native` shares configuration validation, epochs, cancellation, window-result rejection and independent CPU leases; `native_input` copies bounded input without running the VM. `NativeAudioOutput`/`NativeAudioConverter` serve core-owned device threads; `NativeAudioOutput::progress()` reports accepted and audible frames on the 48 kHz source timeline, net of device and resampler latency, so cores can drive their media clocks. `progress_reader()` returns a cloneable `NativeAudioProgressReader` that reads the same timeline from other threads while the device thread is blocked or idle. `write` accepts any length and carries a partial device block; call `flush()` before the device thread idles so every accepted frame becomes audible (the silence padding counts as accepted). Mixing, media clocks, native save formats and game rules remain with each core.

## Core package

A producer's standalone ZIP puts `core.json` and the payload at the archive root. Manager installs those files in a directory named after the library stem:

```text
<library-stem>/
  core.json
  source-commit.txt          # first-party producer builds
  shinki_emu_<core>.dll       # or libshinki_emu_<core>.so/.dylib
  Resources/                 # when the native core requires it
  licenses/
  <native dependency files>
```

`core.json` uses `shinki.emu.core_package.v2` and records the package `plugin_id`, `library`, `version`, `abi`, and payload paths and SHA-256 hashes. Its `runtime` object supplies `display_name`, the exact Rust `target`, `android_context` (`required` or `optional`), and a list of selectable `implementations` (`plugin_id`, `family_id`) sorted by plugin ID. The runtime still uses ABI v3 and `shinki_emu_query`. A package ID identifies an install; it is not a selectable implementation unless explicitly listed.

Manager reads the manifest without executing code. Only implementations of known [engine families](../../build/engine-families.toml) are offered; a package with none is rejected. ZIP import does not require a catalog entry. For downloads, Manager also checks the archive size, SHA-256 and release metadata against the selected source. A local ZIP does not acquire official provenance by claiming an official ID. Packages in the old v1 format need a v2 release to run in the new Manager.

Official first-party builds include a manifest-hashed `source-commit.txt` with the producer's 40 lowercase hexadecimal Git commit bytes, without a newline. Official fork builds retain their typed `identity`, with `version` derived from it. Community producers can use SemVer alone. See the [CoreKit producer contract](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/blob/3b1d6e97dcfae94a6fa7b2991014cf89ea9059e9/tools/core-ci/README.md#self-describing-core-packages).
