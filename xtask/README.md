# ShinkiEMU build tools

Run from the repository root. Use Cargo directly for build, check and test. `cargo xtask` handles selection, packaging, releases and metadata through the locked workspace. Install `cargo-about` before running commands that package binaries:

```sh
cargo install cargo-about --version 0.9.3 --locked --features cli --bin cargo-about
```

```text
cargo xtask --help
cargo xtask matrix
cargo xtask matrix --json --ci --since origin/main
cargo build --locked --release -p shinki-emu-manager
cargo xtask package --target x86_64-pc-windows-msvc --manager --out .work/manager-package
cargo xtask release --component manager --dry-run
cargo xtask metadata validate
cargo xtask metadata build --out .work/metadata-snapshot
cargo xtask ci --target aarch64-apple-ios --component manager --report .work/ios-report.json
```

[`build/cores.toml`](../build/cores.toml) supplies core IDs, attribution and target policy; [`build/core-producers.toml`](../build/core-producers.toml) pins source identities used for host composition. `matrix` displays support data for all components; `matrix --json` schedules Manager only. Cargo resolves the public [CoreKit](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit) ABI and SDK, not core runtimes.

Each core declares a canonical `family_id` (1–64 lowercase ASCII letters, digits or hyphens, beginning with a letter), matching Manager directory recognition. Several implementations may share a family. The Manager's data-only core catalog projects this inventory into plugin identity, declared target availability, first-party status, Android admission policy and recognition data. Reading the catalog does not install, load or query a core. Manager activates separately built binaries, including the signed iOS Frameworks and OHOS HAP libraries.

Each core builds, tests and produces packages in its own repository. See the [CoreKit producer contract](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/main/tools/core-ci) for package and receipt formats. Windows Manager builds stage DXC through Cargo. The [build guide](../Docs/en/build-and-release.md#inputs-and-prerequisites) lists Manager prerequisites.

Portable resource filenames preserve printable ASCII punctuation and internal spaces, except Windows-reserved characters. Leading/trailing spaces, control characters, traversal and Windows device aliases remain rejected; package copy/archive/extraction preserves resource bytes.
ZIP persistence keeps the validated parent directory's canonical absolute path, including Windows extended-path syntax required by tempfile's direct Win32 rename. Public archive names and complete identity hashes stay unchanged; no-replace and reparse/path checks remain enforced before canonicalization. External tools do not receive this internal path.
The owning core repo builds Android `arm64-v8a` and `x86_64` separately. Its ZIP holds `core.json`, the ABI v3 library, resources, redistributable dependencies and notices. Install the matching ABI; x86_64 acceptance cannot use an ARM64 ZIP under translation.

Android’s standalone build rows and install admission are separate. A package must match the process ABI, ABI v3, its manifest file hashes, and the core’s `android_dynamic` minimum release. First-party Android packages also require a verified `source-commit.txt`. **Install from file** accepts a valid local ZIP without a catalog entry. Online downloads additionally verify the official catalog’s SHA-256, size and identity. `no-core-download` disables only online installation and updates.

Impacto is packaged as an Android core ZIP for each ABI with its `Resources/` tree, native libraries and notices; no Impacto files or query are linked into the universal Manager APK. The APK still carries the Java/AIDL, JAR and JNI host inputs for KiriKiri under `android-host/<core>`. Manager loads admitted implementations only when explicitly activated and passes the process-local Android context only to cores whose policy requires it.

Manager packages the two KiriKiri Java host inputs without loading their Cargo crates. Set `SHINKI_EMU_CORE_INPUTS` to the private staging root and `SHINKI_EMU_CORE_INPUT_LOCK` to a separately reviewed JSON document (`schema: shinki.emu.core-input-lock.v1`). Its `receipts` object maps each `android-host/<core>/host.json` to its SHA-256. Manager verifies each receipt's source against `host_commit`, its adapter class, and every Java, AIDL, JAR and license file before Gradle runs.

When admitting a new package, test the exact archive on each ABI: install through Manager, restart, verify lazy activation, launch to a real frame with native audio, pause/resume, and verify existing saves. Do not use a translated ARM64 package or historical API-26 results for x86_64 acceptance. Ren’Py standalone packaging retains its CPython/SDL/FFmpeg runtime and resources; its source/relinking [publication block](../docs/licenses/renpy/README.md) still applies.

### Other native inputs

iOS Manager packaging requires native Xcode and all declared linked core inputs for the target. Manager signs the final bundle and verifies its embedded `ios.json`. Use `cargo xtask apple-image --target <triple>` to prepare a private Apple cross image for desktop macOS builds only.

DevEco builds and signs the OHOS Manager HAP locally. The `ohos_hap` inventory selects independently linked ABI v3 core inputs for the HAP architecture. Signed `bundled/ohos.json` records both the Manager commit and the distinct core commits and hashes. ARM64 is the distribution test HAP; x86_64 is local simulator QA only.

Add an external core to `ohos_hap` only if upstream already supports HarmonyOS. Keep its runtime behavior and limit downstream changes to the ShinkiEMU ABI adapter and packaging. Leave unsupported upstream cores out of the HAP roster.

To test signing without hvigor or a device, configure the OpenHarmony SDK and signing material, set `SHINKI_EMU_OHOS_FIXTURE_DIR` outside the repository, and run `cargo test --locked -p xtask ohos_signed_multicore_hap -- --ignored --nocapture`. The fixture builds and signs two-core HAPs for ARM64 and x86_64. It uses the ABI header from the pinned CoreKit checkout and does not test device install trust.

For desktop testing, take the selected core ZIP from its producer. Run `shinki-emu-manager headless --core <core.zip> --game-dir <dir> --frames 60 --output <dir>` or use `shinki-emu-headless run` with the same options.

Vcpkg uses `.work/vcpkg-downloads/` for downloads, `.work/vcpkg-binary-cache/` for binary packages, and `.work/vcpkg-installs/<triplet>-<key>/installed/` for each manifest install. `SHINKI_EMU_VCPKG_ROOT` can point to a shared pinned vcpkg checkout. Keep independent worktree build and install outputs separate; on Windows use `CARGO_TARGET_DIR` with a short path if needed.

`package` builds and stages to a new output directory. On Windows run it in an x64 Visual Studio developer shell for redistributables.

`release --dry-run` prints the Manager tag and build targets. `release --target` prepares the selected package and its receipt under `.work/release/<tag>/<target>/`. `release --verify` checks every receipt, package hash, iOS Framework manifest and the Android production-signing record. Use `--scope windows-android` only for local planning and preparation; the tag workflow always requires all public targets.

The tag CI combines both verified macOS app archives into a Universal ad hoc-signed DMG. iOS Simulator remains a test/package target but is excluded from Manager releases.

### Android signing

The universal Android APK requires production signing for both test and public builds. Set `SHINKI_EMU_ANDROID_KEYSTORE` (path) or `SHINKI_EMU_ANDROID_KEYSTORE_BASE64`, plus `SHINKI_EMU_ANDROID_KEYSTORE_PASSWORD`, `SHINKI_EMU_ANDROID_KEY_ALIAS` and `SHINKI_EMU_ANDROID_KEY_PASSWORD`. Without these credentials, build the native Manager library with cargo-ndk.

Android packaging checks the pinned [production certificate](../Platforms/Android/production-certificate.sha256), package ID, `versionName`, `versionCode` and `minSdk` 28. Set `SHINKI_EMU_ANDROID_VERSION_CODE` to a value strictly higher than the previous published APK's code.

### Private mobile build inputs

Before pushing a Manager tag, stage the three reviewed mobile bundles in `Project-Shinkirou/ShinkiEMU-Release-Inputs` under the same tag. Track the ZIPs with Git LFS. Each ZIP contains exactly the target's `inputs/` tree and its `input-lock.json`. Use `android-universal.zip`, `ios-arm64-device.zip` and `ohos-arm64.zip`.

The private tag contains `mobile-inputs.json` with `tag`, the tagged **Manager** `source_commit`, `android_version_code`, and `targets` keyed by the three mobile Rust release targets. Each target receipt has the ZIP's byte `size` and lowercase `sha256`. Use a version code strictly greater than the last APK's. Do not put production keys, developer profiles, SDK installers or game files in this repository.

The hosted jobs use the private input repository's read-only deploy key, stored as `MANAGER_RELEASE_INPUT_SSH_KEY` in `manager-mobile-release`. Each job fetches only its Git LFS ZIP. CI checks its size and SHA-256 before extraction; Manager checks every producer and file against the input lock. Never retarget either tag.

The Release has six `ShinkiEMU-Manager-*` binary attachments. Keep third-party notices in the binaries and review the actual shipped composition before tagging; the Release links the tagged Manager source.

Publish Manager first, then release the cores in their owning repositories and update the catalog.

Manager tooling tests: `cargo test --locked -p xtask`. CoreKit checks the ABI header and shared tools in its own repository.
