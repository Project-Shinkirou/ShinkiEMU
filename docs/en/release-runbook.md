---
title: Release & Maintainer Runbook
description: Cargo-based packaging, signing, two-stage mobile release workflow, publication gates, and historical release records.
---

# Release & Maintainer Runbook

Build and test locally using [Build from Source](build-and-release.md). This runbook covers Cargo packaging, signing, two-stage mobile assembly, publication gates, and historical delivery records.

[Game-local on-disk layout](build-and-release.md#game-local-on-disk-layout) applies to both local builds and packaged releases.

## Package and release

Manager's `package` command builds and packages only the host without building cores. Each core builds in its own repository CI, producing standalone v2 core packages per target (`core.json`, ABI v4 native library, and per-file SHA-256 digests). License, corresponding-source, and relinking obligations apply to the binaries actually shipped. Install [`cargo-about`](build-and-release.md#inputs-and-prerequisites) before packaging.

```sh
cargo xtask package --target x86_64-pc-windows-msvc --manager --version 0.1.0-qa.1 --out .work/manager-package
cargo xtask package --target aarch64-linux-android --manager --version 0.1.0-qa.1 --out .work/android-test
cargo xtask package --target x86_64-unknown-linux-gnu --manager --version 0.1.0-qa.1 --out .work/linux-manager
```

Use a distinct SemVer such as `0.1.0-qa.1` for test builds. Once the initial Gradle sync succeeds, set `SHINKI_EMU_GRADLE_OFFLINE=1` to package offline.

### Desktop and Android

The universal Android Manager APK bundles both `arm64-v8a` and `x86_64` ABIs. Both test and release builds use the production certificate; without signing credentials, compile the Manager native library with cargo-ndk. The APK includes the KiriKiri Java hosts, while dynamic cores ship as separate per-ABI ZIPs.

The two KiriKiri forks supply Java, AIDL, JAR, and license files under `android-host/<core>/` with a `host.json` receipt for each. Before packaging, Manager reads inputs from `SHINKI_EMU_CORE_INPUTS`, validates receipts and file hashes against `SHINKI_EMU_CORE_INPUT_LOCK`, and verifies each `host_commit` in [`build/core-producers.toml`](../../build/core-producers.toml). The APK forwards Activity lifecycle events through the packaged adapters; core-specific JNI stays in those adapters, while native cores receive the process-scoped `AndroidContextV1` upon activation.

During APK packaging, `cargo xtask package` verifies the [production certificate](../../Platforms/Android/production-certificate.sha256), package ID `org.shinkirou.shinkiemu`, expected `versionName` and `versionCode`, and `minSdk` 28 (accepting both current `minSdkVersion` and older `sdkVersion` badging output). Set `SHINKI_EMU_ANDROID_VERSION_CODE` strictly higher than the previous public APK. Provide keystore paths and passwords via the [Android signing environment variables](../../xtask/README.md#android-signing).

Desktop and Android users download cores from the official catalog or import compatible local core ZIPs, restarting Manager to apply the installation.

### Two-stage mobile release (iOS and OpenHarmony)

Starting with Manager `0.4.0`, iOS and OpenHarmony use a **two-stage release and assembly workflow**:

1. **Manager publishes 0-core base packages**: `cargo xtask package`, `cargo xtask release`, and release workflows use `--bundled-cores none` on iOS and OHOS to ship base `.ipa` and `.hap` bundles without embedded native cores. macOS produces a `.app` (combined into a Universal DMG on release), iOS Simulator produces an ad hoc-signed `.app`, iOS Device produces an ad hoc-signed `*-device-sideload.ipa` without a provisioning profile, and OHOS ARM64 produces a 0-core base HAP signed with the OpenHarmony SDK test PKI (x86_64 HAP stays local QA only).
2. **On-demand native core assembly**: Use the local `shinki-pack` tool (`cargo build --locked --release -p shinki-emu-pack`) or the manual [`.github/workflows/assemble-mobile.yml`](../../.github/workflows/assemble-mobile.yml) (`Assemble mobile bundle`) workflow to assemble matching-target v2 core ZIPs published by core repositories into the base `.ipa` or `.hap`, then sign and verify integrity with `shinki-pack verify`. Before sideloading on a physical iOS device, recipients still re-sign the app and all embedded Frameworks with their own signing identity and provisioning profile. See the [Mobile Play & Assembly Guide](mobile-guide.md) and [iOS base package and core assembly](build-and-release.md#ios-base-package-and-core-assembly).

[`build/cores.toml`](../../build/cores.toml) currently declares four `ohos_hap` cores: `shinki.emu.musica`, `shinki.emu.cmvs`, `shinki.emu.adv32`, and `shinki.emu.lucifen` (the last three restricted to `arm64-v8a`), all of which can be assembled into the base HAP using `shinki-pack` or `assemble-mobile.yml`.

For repository cutovers and routine releases, publish Manager first. Once the Manager release is publicly accessible, publish verified core packages from each owning core repository and add their public URL, file size, and SHA-256 digest to the catalog. Never overwrite historical tags, assets, or release sequences.

Use `SHINKI_EMU_MANAGER_FEATURES` to append comma-separated Cargo features during packaging.

Follow the [organization tag convention](https://github.com/Project-Shinkirou/.github/blob/main/CHARTER.md#release-tags): Manager and first-party cores use bare SemVer, while external cores use `<upstream-version>-shinki-<sequence>`. External core packages and catalog entries retain full provenance digests and reviewed sequences.

### Publish Manager nightlies from main

Each push to `main` starts `Manager nightly`. That workflow names the commit `{version}-nightly.{UTC commit time}`, creates the annotated tag if it is missing, and starts `Manager release` on that tag. Maintainers do not push nightly tags by hand. The published GitHub Release is a prerelease. Nightly Android builds reuse the newest reviewed private input tag and assign a higher `versionCode` from the commit time. Stable Manager releases still use an explicit version tag and a matching private input tag.

### Publish Manager by tag

Prepare the matching tag and locked inputs in the private input repository ([private mobile build inputs](../../xtask/README.md#private-mobile-build-inputs)—current 0-core iOS/OHOS releases require only the Android KiriKiri host input ZIPs and `mobile-inputs.json`). GitHub-hosted Linux, macOS, and Windows runners build Android, iOS device, and OHOS respectively; no local workstation or self-hosted runner is required.

Restrict `manager-mobile-release` to tags. Store the private input repository's read-only deploy key and production Android signing inputs as environment secrets. Following the [HarmonyOS CI example](https://github.com/harmonyos-dev/harmonyos-github-action-example), the OHOS job downloads the pinned HarmonyOS command-line SDK by hash on a GitHub-hosted Windows runner and generates the SDK test signature locally without DevEco Studio.

Releases attach binaries only, preserving embedded notices alongside GitHub's standard tagged source links. Keep SDKs, game data, and signing material out of public attachments.

From an approved commit already on `main`:

```sh
cargo xtask release --component manager --version "$VERSION" --dry-run
git tag -a "$VERSION" -m "ShinkiEMU Manager $VERSION"
git push origin "refs/tags/$VERSION"
```

After all seven build rows pass, CI publishes six `ShinkiEMU-Manager-*` assets: Windows ZIP, Linux x86_64 AppImage, macOS Universal DMG, dual-ABI production-signed Android APK, iOS device 0-core base IPA, and OHOS ARM64 0-core base test-signed HAP. The DMG contains an ad hoc-signed `.app` and an Applications link and is not Apple-notarized. iOS Simulator packages remain available locally via `cargo xtask package` and do not enter Releases. To attach core-assembled mobile bundles to the release after core packages ship, run `assemble-mobile.yml` manually (enabling `publish_to_release` as needed). If a job fails, fix the configuration and re-run it; never move an already published tag.

### Publish independent cores by tag

Publish Manager first. Push the reviewed version tag in the owning core repository following the [CoreKit publication procedure](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/tools/core-ci#publishing-an-independent-core). CI verifies that Manager is public and all standalone targets pass before uploading binary ZIPs only. Confirm public download URLs, sizes, and SHA-256 digests before updating the core catalog.

See [Metadata](metadata.md) for snapshot and catalog commands and [Core ABI](core-abi.md) for the native package format.

## Release history

All release notes: [0.4.3](releases/manager-0.4.3.md), [0.4.1](releases/manager-0.4.1.md), [0.4.0](releases/manager-0.4.0.md), [0.3.0](releases/manager-0.3.0.md), [0.1.2](releases/manager-0.1.2.md), [0.1.0-beta.8](releases/manager-0.1.0-beta.8.md), [0.1.0-beta.6](releases/manager-0.1.0-beta.6.md), [0.1.0-beta.5](releases/manager-0.1.0-beta.5.md), [0.1.0-beta.4](releases/manager-0.1.0-beta.4.md).

### Recent release summaries (0.1.2 – 0.4.3)

- **Manager [0.4.3](releases/manager-0.4.3.md)**: Switched Linux x86_64 distribution to AppImage; desktop in-app update downloads verify file size and SHA-256 against GitHub release metadata; core details list capabilities separately and explicitly label CPU-readable frame output; System settings add General, Display, and Diagnostics headings. ADV32 `0.1.7` and CMVS `0.1.0-beta.11` shipped independently from their core repositories.
- **Manager [0.4.1](releases/manager-0.4.1.md)**: Added independent global default configuration and reset for each logical sub-core inside multi-core packages (such as CrySirror's 33 sub-cores), wired `shinki.emu.config_paths` validation and `zh-CN`/`ja`/`en` labels for common core options; added Steam/PC MAGES. detection (`USRDIR/script.mpk` + `USRDIR/system.mpk` and `data/script.cpk` + `data/mes00.cpk`, matching `impacto 1.0.0-shinki-11`); includes all 0.4.0 graphics, filter, and two-stage assembly upgrades.
- **Manager [0.4.0](releases/manager-0.4.0.md)**: Added OpenHarmony hardware acceleration via `wgpu 30.0.1` + `FemtoVGWGPURenderer` with automatic software fallback; switched default GPU backend selection to platform-native first with a startup crash-recovery watchdog; enabled Android/OHOS same-thread zero-readback `GpuStage` and `GpuSceneServiceV3` load-time per-asset GPU filtering; expanded the pure-WGSL built-in filter suite (`realesr-animevideov3`, full `Anime4K v4.0.1`, `xBRZ`, AMD FSR 1.0, `Deband`, `SharpBilinear`); introduced `shinki-pack` and two-stage mobile releases (0-core base `.ipa`/`.hap`); fixed nested SQLite transaction crashes during local library scans with per-game isolation.
- **Manager [0.3.0](releases/manager-0.3.0.md)**: Upgraded multi-term search and filtering across the Library, Cores, and Patch pages; added detection rules for 45 classic visual novel engines; set game rendering to fit the window by default; fixed a Windows exit crash (`nvoglv64.dll` access violation after running a game) and restored desktop Release stdout logging.
- **Manager [0.1.2](releases/manager-0.1.2.md)**: Added the performance overlay to the in-game Video Filter menu; added open/close animations to mobile bottom sheets and desktop side panels honoring Reduce Motion; requested seamless rotation on Android; moved core details into a separate panel and prioritized system fonts. Shipped desktop, production-signed Android APK, and OHOS packages, skipping the iOS build.

### Historical Beta and early core delivery records

**Historical release: Manager 0.1.0-beta.8.** Tag [`manager-v0.1.0-beta.8`](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/manager-v0.1.0-beta.8) points to source commit [`051a05bceff139e60ef6f973781ffa1f093fb2fc`](https://github.com/Project-Shinkirou/ShinkiEMU/commit/051a05bceff139e60ef6f973781ffa1f093fb2fc). Published on 2026-11-03 at 07:04:31 UTC, it has 19 public assets: nine platform packages, nine corresponding-source archives and the OHOS handoff record. The [exact-head CI](https://github.com/Project-Shinkirou/ShinkiEMU/actions/runs/41543961859) passed the full matrix, and the [OHOS handoff gate](https://github.com/Project-Shinkirou/ShinkiEMU/actions/runs/41576487998) passed.

| Platform | Actual beta.8 delivery |
| --- | --- |
| Windows x86_64, Linux x86_64, macOS aarch64/x86_64 | Manager desktop packages; install standalone cores separately. |
| Android | One universal release APK for aarch64 and x86_64, embedding 8 cores: RFVP, Siglus, Artemis, Musica, KiriKiri2, CMVS (new), Impacto and Ren'Py. |
| iOS | Three test packages: aarch64 device-test, aarch64 simulator-test and x86_64 simulator-test. Each embeds 6 cores: RFVP, Siglus, Musica, Sena, Ethornell and ReMinori. |
| OHOS aarch64 | debug-test-signed HAP with 1 embedded core, Musica; signed with the OpenHarmony SDK test PKI. Device/emulator launch and retail-device installability remain unverified. |

This release used Android certificate SHA-256 `c415bd462d26574758ed455055ff528a3bd6036e39d5ac6887308f8cf69e97fc`. The release asset list and the source commit's [`build/cores.toml`](https://github.com/Project-Shinkirou/ShinkiEMU/blob/051a05bceff139e60ef6f973781ffa1f093fb2fc/build/cores.toml) describe the delivered targets and embedded inventories; Android's two ABI rows share the single APK. New Musica patches require Musica core `0.1.0-beta.5` or later. **Manager beta.7 and all earlier public tags and assets remain immutable.**

**Historical release: Manager [0.1.0-beta.7](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/manager-v0.1.0-beta.7).** It was published from `fd9c78a4cabf1d80430744e4bb5d140c2a837bb9` with all nine targets. Android embedded seven cores; the three iOS device/simulator test packages embedded six cores. OHOS used SDK debug-test-PKI signing. Its official Windows binary self-reports `0.1.0-beta.6`. Later source features and core pin updates do not change these historical downloads.

The [KiriKiri2 sequence2 release](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-kirikiroid2-web-branch-web-1e3603089b4951c8e2831d978ea6fe5a8097bceeb0a56fdeb65aa3953e67eecf) publishes Windows, Linux and both macOS architectures from product `fe4e6f2d82c8b61f3f14e13d48af6d57722b9952`, adapter `d72046c28e6ada623acdb1d72f7075edd488797d`. The same adapter is statically embedded in beta.7 Android; this does not add KiriKiri to iOS or OHOS. Corresponding sources and original licenses, including the separate FMOD terms, accompany the desktop packages.

The [Impacto sequence3 release](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-impacto-tag-0-10-8-930-96de7434c8b1a57df7ff24dcee829282194873fe596677056fa168485cb1555e) publishes Windows, Linux and both macOS architectures from product `5b197c1c656186d3a535bb3486311623516166e5`, with upstream `0.10.8.930` and adapter `34b89c29123d025d96f73ac9a746fb388e572065`. All four corresponding-source/native-input/license/package audits and unauthenticated downloads of all eight binary/source assets passed. This standalone sequence3 does not replace Manager6's embedded adapter `910a820ba3ea8d4dd8d6e19c560df1d5a3bc5157`/sequence2 or rewrite the published sequence1 assets; catalogs select sequence3 independently of publication completion order.

The [Ren’Py sequence1 release](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-renpy-tag-8-5-3-26051504-5f537560e1a1b852070dec65946d6c027e9f4f7482bddd8349ed47960c383133) publishes all four desktop platforms from product `05326439dcfafb81df79f3dabe0997fb696ad3f3`, upstream `8.5.3.26051504` and adapter `a52d9d9c006223c2b5a276c05e1b97ffeecbe66f`. Every actual corresponding-source archive passed the complete 389-entry pinned rebuild-recipe audit, including its 107-byte symbolic-link target. All eight public binary/source assets were downloaded without authentication and their hashes matched the accepted prepared records; original native license bytes were checked against the pinned fork and original inputs.
