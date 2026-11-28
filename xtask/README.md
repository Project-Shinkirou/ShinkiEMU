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

`package` builds and stages to a new output directory. On Windows run it in an x64 Visual Studio developer shell for redistributables. `package --manager` builds the universal Android APK; without release signing inputs it uses the local debug key. Public APKs use `SHINKI_EMU_ANDROID_KEYSTORE` (path) or `SHINKI_EMU_ANDROID_KEYSTORE_BASE64`, plus `SHINKI_EMU_ANDROID_KEYSTORE_PASSWORD`, `SHINKI_EMU_ANDROID_KEY_ALIAS` and `SHINKI_EMU_ANDROID_KEY_PASSWORD`. Partial configuration fails.

Android release packaging checks the production certificate, package ID, `versionName`, `versionCode` and `minSdk` 28. Set `SHINKI_EMU_ANDROID_VERSION_CODE` to the reviewed next value, strictly higher than the previous published APK.

`release --dry-run` prints the Manager plan. `release --target` prepares the selected asset under `.work/release/<tag>/<target>/`. `release --publish` publishes the reviewed Manager files from the same checkout. The hosted workflow prepares desktop rows only. Compose mobile hosts separately with reviewed producer inputs before publishing. Release Manager first; release cores in their owning repos, then add the verified public asset records to the core catalog without changing legacy entries.

`matrix --json --ci --since <ref>` filters Manager-only CI by build inputs. Binary uploads from public CI require explicit redistribution approval.

For a Windows/Android-only release, use `release_scope=windows-android` on `release.yml` or `--scope windows-android` on the local release commands. Plan, prepare and publish with the same scope. This scope does not change product support.

Combine hosted desktop outputs and privately prepared mobile outputs from the exact same Manager commit. The Manager runbook records the handoff and signature requirements.

### Redistribution review

Before publishing, put `redistribution.zip` and its local `redistribution.json` receipt in `.work/release/<tag>/`. The ZIP must contain `SOURCE.md` at its root. List each prepared binary's actual components, license notices and exact corresponding source. Include source and relink materials as required, with instructions for rebuilding or replacing the shipped version on each affected target. Where the license permits source by reference, verify anonymous access to the exact trees or archives, not just the repository homepage. Keep restricted SDKs, game files, signing credentials and private grants out of the published ZIP; retain private grants separately and check that they cover the actual distribution.

The receipt has four fields:

- `source_commit`: the 40-character product commit from the prepared `release.json` records.
- `packages`: an object mapping every binary archive filename to its reviewed SHA-256, taken from the matching `release.json` and confirmed against the actual file.
- `archive`: `name` (`redistribution.zip`), `sha256` (the reviewed ZIP's digest), and `size` (its byte count).
- `attachments`: an array of additional public ZIPs named `redistribution-*.zip`, each with `name`, `sha256`, and `size`. Use separate per-target source or relink archives to stay within the hosting asset limit; name them in `SOURCE.md`. Use `[]` when all material is in `redistribution.zip`.

Update the receipt only after reviewing the changed files. `--publish` rejects missing or mismatched materials before contacting GitHub, uploads every reviewed ZIP to the draft, then makes the release public. The hash check does not determine whether the license terms have been met.

Manager tooling tests: `cargo test --locked -p xtask`. CoreKit checks the ABI header and shared tools in its own repository.
