---
title: Release & Maintainer Runbook
description: Cargo-based packaging, signing, publication gates and historical release records.
---

# Release & Maintainer Runbook

Build and test locally using [Build from Source](build-and-release.md). This runbook covers Cargo-based packaging, signing, release gates and historical delivery records.

[Game-local on-disk layout](build-and-release.md#game-local-on-disk-layout) applies to both local builds and packaged products.

## Package and release

Manager's `package` command runs the locked host build and stages it in a new output directory. The owning core repositories build their own native libraries, producing standalone ABI v3 packages with `core.json` and per-file hashes or already linked inputs for signed mobile hosts. Install [`cargo-about`](build-and-release.md#inputs-and-prerequisites) before packaging. License, corresponding-source and relinking obligations apply to the binaries actually shipped.

```sh
# Run from the Manager repository; stage the reviewed Android host inputs below first.
cargo xtask package --target x86_64-pc-windows-msvc --manager --version 0.1.0-qa.1 --out .work/manager-package
cargo xtask package --target aarch64-linux-android --manager --version 0.1.0-qa.1 --out .work/android-test
cargo xtask package --target x86_64-unknown-linux-gnu --manager --version 0.1.0-qa.1 --out .work/linux-manager
```

Use a distinct SemVer such as `0.1.0-qa.1` for a test build. After the first Gradle sync, set `SHINKI_EMU_GRADLE_OFFLINE=1` to package offline.

The normal Android Manager package builds both ABIs into one universal APK. Set `GRADLE_USER_HOME` for the debug key. Without release signing inputs, the APK is debug-signed for testing. The APK stages the KiriKiri Java hosts; dynamic cores ship as separate ZIPs and do not need Gradle signing.

The two KiriKiri producers supply Java, AIDL, JAR and license files under `android-host/<core>/`, with a `host.json` receipt for each. Set `SHINKI_EMU_CORE_INPUTS` to the private staging root and `SHINKI_EMU_CORE_INPUT_LOCK` to the path of a separately reviewed JSON document with schema `shinki.emu.core-input-lock.v1`. In its `receipts` object, map each `android-host/<core>/host.json` path to its SHA-256. Before Gradle runs, Manager checks the receipt, adapter class, each file hash and the `host_commit` listed in [`build/core-producers.toml`](../../build/core-producers.toml).
The APK dispatches Activity lifecycle callbacks through the packaged adapters. Core-specific JNI stays in the adapters, and the native core still receives the existing process-scoped `AndroidContextV1` on activation.

For the repository cutover, publish Manager first. Once that release is public, publish verified standalone core packages from their owning repositories, then add the public asset records to the catalog. Do not overwrite historical tags, assets or release sequences.

For both debug and release builds, download cores from the official catalog or import a compatible local core ZIP. Local imports do not require a catalog entry. Restart Manager to apply the installation.

For a release APK, `cargo xtask package` checks the official signing certificate, package ID `org.shinkirou.shinkiemu`, expected `versionName` and `versionCode`, and `minSdk` 28. On the private signing builder, set `SHINKI_EMU_ANDROID_VERSION_CODE` strictly higher than the last published APK's code so installed copies can update. See [Android signing inputs](../../xtask/README.md) for the production keystore configuration.

The APK metadata check accepts `minSdkVersion` from current Android Build Tools
and `sdkVersion` from older badging output; both must indicate API 28.

macOS packaging produces a `.app`. iOS simulators use ad hoc-signed `.app` bundles. The device asset is an ad hoc-signed `*-device-sideload.ipa` without a publisher provisioning profile. Recipients re-sign the app and its embedded Frameworks with their own identity and profile before sideloading. See [iOS test distribution](build-and-release.md#ios-test-distribution).

For iOS and OHOS, stage the already linked producer library, `core.json`, its payload files and `origin.json` under `<target>/<plugin_id>/` in `SHINKI_EMU_CORE_INPUTS`. Map each relative `<target>/<plugin_id>/origin.json` path to its reviewed SHA-256 in `SHINKI_EMU_CORE_INPUT_LOCK`, using the same schema as for the Android host receipts. Verify the producer repository, commit, target and manifest digest before recording the receipt hash; a receipt alone does not grant trust. Manager verifies the declared roster and hashes before composing and signing the host. The resulting records distinguish the Manager commit from the bundled core commits.

`SHINKI_EMU_MANAGER_FEATURES` adds comma-separated Cargo features during packaging. The default OHOS ARM64 HAP contains a separate Musica library and uses the OpenHarmony SDK test PKI; the x86_64 HAP stays local QA only.

Manager and first-party cores use their own repositories' SemVer. Pass `--version` to select a specific Manager product version; use the same value for planning, preparation and publication.

An external core's identity combines `upstream_identity`, the owning adapter repository and exact producer commit, `adapter_branch` and a reviewed `release_sequence`. Use a real upstream tag or branch and full upstream commit. The external version is `<tag|branch>-<ref slug>-<digest>`: lowercase ASCII letters in the first 16 ref bytes, keep ASCII digits and replace other bytes with hyphens; hash the UTF-8 upstream repo/kind/ref/commit, adapter repo/branch/commit and decimal sequence with SHA-256, ending each field with LF. Release tags are `manager-v<semver>` for Manager, `core-<slug>-v<semver>` for first-party cores and `core-<slug>-<version>` for external cores. Lowercase the core ID and replace dots and underscores with hyphens for the tag slug. Reserve a new, unused sequence for a new external publication; the catalog selects the latest typed entry by sequence.

### Publish Manager

Prepare the external [corresponding-source manifest](../../xtask/README.md#redistribution-review) and audit the license, source and relink material for the tagged commit. Configure the repository variable `MANAGER_RELEASE_SOURCE_BASE` before publishing. GitHub adds its standard source links automatically; the workflow attaches only binaries.

Register dedicated, ephemeral self-hosted runners restricted to the [Manager release workflow](../../.github/workflows/release.yml) and trusted release tags. The labels are `shinki-manager-android` (Android JDK, SDK and NDK), `shinki-manager-ios` (macOS with Xcode), and `shinki-manager-ohos` (Windows with DevEco/OpenHarmony SDK). Each needs PowerShell 7, Git LFS, Rust and pinned `cargo-about`. Keep signing material out of the checkout; configure Android production secrets and the local `SHINKI_EMU_OHOS_SIGNING_DIR` for the OHOS SDK test PKI. Restrict creation/deletion of `manager-v*` tags to release maintainers.

On each mobile runner, set `MANAGER_RELEASE_INPUT_ROOT` in the service environment to an absolute path on that machine. Stage `inputs/` and `input-lock.json` under `<root>/<tag>/<commit>/<target>/`. Put the reviewed strictly increasing Android code in `android-version-code` beside the Android lock. The release workflow validates the producers' exact inputs instead of taking moving branch builds.

From the approved commit already on `main`:

```sh
cargo xtask release --component manager --version "$VERSION" --dry-run
git tag -a "manager-v$VERSION" -m "ShinkiEMU Manager $VERSION"
git push origin "refs/tags/manager-v$VERSION"
```

CI requires all seven build rows before making the Release public: Windows x64 ZIP, Linux x64 ZIP, two macOS slices combined into one Universal DMG, a dual-ABI production APK, a self-resign iOS device IPA and an experimental ARM64 test-signed HAP. The DMG contains an ad hoc-signed `.app` and an Applications link; it is not notarized. iOS Simulator packages remain available for testing with `cargo xtask package`, not as Release downloads. If a required job fails, correct the configuration and re-run the same CI run; do not move an already published tag.

Verify the Manager release is publicly accessible before publishing any core. From a clean checkout of the owning core repository, use the [CoreKit publication procedure](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/tools/core-ci#publishing-an-independent-core). Set `COREKIT_DIR` to the CoreKit checkout, `REVIEW` to the core's reviewed `redistribution.json`, and `ARTIFACT_DIR` to a verified producer output directory:

```sh
python -B "$COREKIT_DIR/tools/core-ci/publish_core.py" \
  --source . --review "$REVIEW" --artifact "$ARTIFACT_DIR"
```

For a fork, also pass `--attribution` with the same tracked attribution file used to stage the artifacts. Product cores declare their identity in `.shinki/core.toml`.

Repeat `--artifact` for each selected target and add `--publish` only after review. After publication, verify the public downloads and add the owning repository's asset URLs, byte sizes and SHA-256 digests to the core catalog without changing older entries.

See [Metadata](metadata.md) for snapshot and catalog commands and [Core ABI](core-abi.md) for the native package format.

## Release history

Release notes: [beta.4](releases/manager-0.1.0-beta.4.md), [beta.5](releases/manager-0.1.0-beta.5.md), [beta.6](releases/manager-0.1.0-beta.6.md), [beta.8](releases/manager-0.1.0-beta.8.md).

**Historical release: Manager 0.1.0-beta.8.** Tag [`manager-v0.1.0-beta.8`](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/manager-v0.1.0-beta.8) points to source commit [`051a05bceff139e60ef6f973781ffa1f093fb2fc`](https://github.com/Project-Shinkirou/ShinkiEMU/commit/051a05bceff139e60ef6f973781ffa1f093fb2fc). Published on 2026-11-03 at 07:04:31 UTC, it has 19 public assets: nine platform packages, nine corresponding-source archives and the OHOS handoff record. The [exact-head CI](https://github.com/Project-Shinkirou/ShinkiEMU/actions/runs/41543961859) passed the full matrix, and the [OHOS handoff gate](https://github.com/Project-Shinkirou/ShinkiEMU/actions/runs/41576487998) passed.

| Platform | Actual beta.8 delivery |
| --- | --- |
| Windows x86_64, Linux x86_64, macOS aarch64/x86_64 | Manager desktop packages; install standalone cores separately. |
| Android | One universal release APK for aarch64 and x86_64, embedding 8 cores: RFVP, Siglus, Artemis, Musica, KiriKiri2, CMVS (new), Impacto and Ren'Py. |
| iOS | Three test packages: aarch64 device-test, aarch64 simulator-test and x86_64 simulator-test. Each embeds 6 cores: RFVP, Siglus, Musica, Sena, Ethornell and ReMinori. |
| OHOS aarch64 | Experimental debug-test-signed HAP with 1 embedded core, Musica; signed with the OpenHarmony SDK test PKI. Device/emulator launch and retail-device installability remain unverified. |

The Android release-certificate SHA256 remains `c415bd462d26574758ed455055ff528a3bd6036e39d5ac6887308f8cf69e97fc`. The release asset list and the source commit's [`build/cores.toml`](https://github.com/Project-Shinkirou/ShinkiEMU/blob/051a05bceff139e60ef6f973781ffa1f093fb2fc/build/cores.toml) describe the delivered targets and embedded inventories; Android's two ABI rows share the single APK. New Musica patches require Musica core `0.1.0-beta.5` or later. **Manager beta.7 and all earlier public tags and assets remain immutable.**

**Historical release: Manager [0.1.0-beta.7](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/manager-v0.1.0-beta.7).** It was published from `fd9c78a4cabf1d80430744e4bb5d140c2a837bb9` with all nine targets. Android embedded seven cores; the three iOS device/simulator test packages embedded six cores. OHOS used SDK debug-test-PKI signing. Its official Windows binary self-reports `0.1.0-beta.6`. Later source features and core pin updates do not change these historical downloads.

The [KiriKiri2 sequence2 release](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-kirikiroid2-web-branch-web-1e3603089b4951c8e2831d978ea6fe5a8097bceeb0a56fdeb65aa3953e67eecf) publishes Windows, Linux and both macOS architectures from product `fe4e6f2d82c8b61f3f14e13d48af6d57722b9952`, adapter `d72046c28e6ada623acdb1d72f7075edd488797d`. The same adapter is statically embedded in beta.7 Android; this does not add KiriKiri to iOS or OHOS. Corresponding sources and original licenses, including the separate FMOD terms, accompany the desktop packages.
The [Impacto sequence3 release](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-impacto-tag-0-10-8-930-96de7434c8b1a57df7ff24dcee829282194873fe596677056fa168485cb1555e) publishes Windows, Linux and both macOS architectures from product `5b197c1c656186d3a535bb3486311623516166e5`, with upstream `0.10.8.930` and adapter `34b89c29123d025d96f73ac9a746fb388e572065`. All four corresponding-source/native-input/license/package audits and unauthenticated downloads of all eight binary/source assets passed. This standalone sequence3 does not replace Manager6's embedded adapter `910a820ba3ea8d4dd8d6e19c560df1d5a3bc5157`/sequence2 or rewrite the published sequence1 assets; catalogs select sequence3 independently of publication completion order.
The [Ren’Py sequence1 release](https://github.com/Project-Shinkirou/ShinkiEMU/releases/tag/core-renpy-tag-8-5-3-26051504-5f537560e1a1b852070dec65946d6c027e9f4f7482bddd8349ed47960c383133) publishes all four desktop platforms from product `05326439dcfafb81df79f3dabe0997fb696ad3f3`, upstream `8.5.3.26051504` and adapter `a52d9d9c006223c2b5a276c05e1b97ffeecbe66f`. Every actual corresponding-source archive passed the complete 389-entry pinned rebuild-recipe audit, including its 107-byte symbolic-link target. All eight public binary/source assets were downloaded without authentication and their hashes matched the accepted prepared records; original native license bytes were checked against the pinned fork and original inputs.
