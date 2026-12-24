---
title: Mobile Play & Assembly Guide
description: Complete guide to transferring PC visual novels, configuring storage permissions, assembling cores, and playing with touch controls on Android, iOS, and OpenHarmony.
---

# Mobile Play & Assembly Guide

ShinkiEMU natively runs PC visual novels on **Android 9+**, **iOS 16+**, and **OpenHarmony**. Because mobile operating systems enforce different sandboxing, code-signing, and storage rules than desktop OSes, this guide walks phone and tablet players step by step through preparing games, installing or assembling cores, and getting straight to playing.

---

## Preparing PC Games for Mobile

Whether you use Android, iOS, or OpenHarmony, run through these four checks before copying visual novels from your computer to a mobile device:

1. **Install or extract on a PC first**
   - ShinkiEMU does not run Windows `setup.exe` installers, nor does it auto-extract `.rar` or self-extracting archives.
   - If your game comes on a disc or as a digital installer, install it on a PC first until you have the complete playable game directory (containing data files such as `*.xp3`, `Scene.pck`, `*.hcb`, `*.pfs`, `*.paz`, `*.cpz`, `*.arc`, or `game/*.rpa`), then transfer the **entire game folder** to your device.
   - Do not copy only a desktop shortcut (`.lnk`) or a lone `.exe` file.
2. **Watch out for Japanese Shift-JIS filenames in archives (critical!)**
   - Many older visual novel archives store Japanese filenames in Shift-JIS (code page `932`). Extracting them with a default archive tool on a non-Japanese PC or phone often scrambles filenames into mojibake, causing the engine to miss scripts or sprites.
   - **Recommended workflow**: Extract on a PC with **Bandizip** or **7-Zip** explicitly set to `Shift-JIS (932)` so every filename comes out clean, then copy the extracted folder to your phone (or repack it as a **UTF-8 ZIP** before transferring).
3. **Android players can also download directly from stores**
   - Android Manager includes built-in **Steam** and **DLsite** downloads, so you can download owned PC titles directly to local phone storage without using a computer as a middleman.
4. **Keep games out of temporary folders**
   - Create one clean, dedicated root folder on your device (for example, `VisualNovels/`) with one subfolder per title, separate from camera rolls or messenger caches that the OS might clean up.

---

## Android Guide (Android 9+ / API 28+)

### 1. Install Manager

Download `ShinkiEMU-Manager-<version>-android-universal.apk` from the [official download page](https://project-shinkirou.github.io/en/shinkiemu/#download) or [GitHub Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases).

- This is a production-signed **universal APK** containing both `arm64-v8a` (almost all physical devices) and `x86_64` (some tablets and emulators).
- **Upgrade note**: If an older test-signed build from early development is still installed and Android refuses an in-place upgrade, back up your data, uninstall the old build, and install the production APK.

### 2. Library Folders & Storage Permissions (SAF vs. All Files Access)

Android uses two file-access mechanisms. Knowing the difference prevents most launch issues:

| Permission Model | When It Applies | What to Keep in Mind |
|---|---|---|
| **System Folder Picker (SAF)** | Prompted by Android when you pick a folder | Manager can scan and recognize games, but **some native cores need direct OS filesystem paths to read large archives** and cannot launch through SAF alone. |
| **All Files Access (Android 11+)** | Recommended for most players | Grant it during first-time setup or under **Settings → Library folders → Allow shared storage access** (opens Android system settings). Once granted, compatible cores can open game folders in shared storage directly. |

- **Seeing a crossed-out folder icon on a game card?**
  This means the selected core cannot read that folder directly under the current permission. Open the title's details page to see the exact reason—granting **Settings → Library folders → Allow shared storage access** or moving the game to a directly readable shared storage directory usually fixes it.
- Manager automatically places a `.nomedia` file in your library folders so thousands of CGs and character sprites do not flood your phone's photo gallery.

### 3. Install & Update Cores

Android Manager installs cores **dynamically on demand** so the base APK stays lean:

1. **Online install (recommended)**: Open the **Cores** tab in the bottom navigation bar, filter or search for the engine core you need, and tap **Install**. Manager downloads the official core package matching your device's ABI and verifies its SHA-256 hash.
2. **Local ZIP import**: If you downloaded an offline package from an official core repository, tap **Install from file…** on the **Cores** page and pick the core ZIP.
   - **Match your device ABI**: Most Android phones use `arm64-v8a` (`aarch64-linux-android`); `x86_64` emulators or devices require `x86_64-linux-android` packages. Mismatched packages are rejected during verification.
3. **Restart to apply**: After installing, updating, or uninstalling a core on Android, **fully close and reopen Manager** so the updated core loads.

### 4. Controls & Android Troubleshooting Tips

- **Open the in-game menu**: Tap the translucent circular menu button in the top-right corner (it hides automatically while your finger touches the screen so it stays out of the way), or use the Android **Back** button / edge-swipe gesture.
- **Share diagnostics safely**: If a game crashes or shows a black screen, open **Settings → About → Share diagnostic logs** to export a **redacted diagnostic summary** through Android's share sheet (it never includes raw full logs, credentials, or game data).
- **Graphics backend**: Android uses Vulkan (`auto`) by default; inspect your GPU details under **Settings → System**. When testing in a desktop Android emulator, enable host GPU acceleration (`-gpu host`) instead of software SwiftShader, or the UI may freeze on the first frame.
- **Current Android limitations**: Controller mapping (`gilrs` is desktop-only) and Bangumi progress sync (upstream TLS dependency constraint) are not yet available on Android.

---

## iOS Assembly & Sideloading Guide (iOS 16+)

### Why Does iOS Require Assembling Cores?

iOS does not allow apps to download and load new native dynamic libraries (Frameworks) after installation. Starting with Manager `0.4.0`, ShinkiEMU uses a **two-stage assembly** model:

- GitHub Releases publishes a lightweight **0-core base IPA** (`ShinkiEMU-Manager-<version>-ios-aarch64-device-sideload.ipa`).
- You choose exactly which cores to include (for example, just Musica + Siglus + KrKr2, or every iOS-capable core), assemble them into the IPA, and then re-sign and sideload with your own signing identity. This keeps the IPA compact and lets you update individual cores without waiting for a new Manager release.

See [`build/cores.toml`](../../build/cores.toml) for all cores marked `ios_framework = true` (including `rfvp`, `siglus_rs`, `shinki.emu.musica`, `shinki.emu.cmvs`, `sena-rs`, `ethornell-rs`, `ReMinori`, `krkr2`, and more).

### Option 1: One-Click Cloud Assembly via GitHub Actions (No Mac Required)

If you do not have a Mac, let GitHub Actions assemble your IPA in the cloud:

1. Fork [`Project-Shinkirou/ShinkiEMU`](https://github.com/Project-Shinkirou/ShinkiEMU) to your GitHub account.
2. Open the **Actions** tab in your fork, enable workflows, and select **Assemble Mobile Package** (`.github/workflows/assemble-mobile.yml`).
3. Click **Run workflow** and fill in the inputs:
   - `manager_version`: Target Manager version (for example `0.4.3`, without a leading `v`).
   - `platform`: Select `ios`.
   - `cores`: Enter `all` to bundle every available iOS core, or a comma-separated list (such as `rfvp,siglus_rs,krkr2`, or pinned versions like `rfvp@0.7.0-shinki-4`).
   - `publish_to_release`: Leave as `false` (players only need the downloadable build artifact).
4. Wait a few minutes for the run to finish, then download the assembled `.ipa` from the **Artifacts** section at the bottom of the workflow summary.

### Option 2: Assemble Locally on macOS with `shinki-pack`

If you have a Mac with Rust installed, you can assemble the IPA locally using the built-in `shinki-pack` tool:

```sh
# 1. Build shinki-pack
cargo build --locked --release -p shinki-emu-pack

# 2. Assemble one or more aarch64-apple-ios core ZIPs into the 0-core base IPA
./target/release/shinki-pack assemble \
  --base ShinkiEMU-Manager-0.4.3-ios-aarch64-device-sideload.ipa \
  --core rfvp-aarch64-apple-ios.zip \
  --core krkr2-aarch64-apple-ios.zip \
  --codesign-identity - \
  --out ShinkiEMU-iOS-assembled.ipa

# 3. Verify the assembled IPA's integrity
./target/release/shinki-pack verify ShinkiEMU-iOS-assembled.ipa
```

### Re-Sign and Sideload onto iPhone / iPad

Official release and cloud-assembled device IPAs are **ad hoc signed** and **contain no personal Provisioning Profile**. Before installing on a physical device:

1. Re-sign and install the `.ipa` with your Apple ID or developer certificate using **AltStore**, **SideStore**, **Sideloadly**, or **Xcode / ios-app-signer** (make sure your signing tool also re-signs all embedded core Frameworks under `Payload/ShinkiEMU.app/Frameworks/`).
2. Before the first launch, trust your signing certificate in iOS **Settings → General → VPN & Device Management** (and enable **Developer Mode** if required on iOS 16+).
3. **Import games onto iPhone / iPad**: Copy your prepared PC game folders into a directory accessible to ShinkiEMU via the iOS **Files** app or Finder / iTunes File Sharing, then add that folder in Manager.

---

## OpenHarmony / HarmonyOS Guide

> [!NOTE]
> OpenHarmony is an officially supported platform. Official builds use SDK test PKI signing and are intended for developer-mode test devices.

### 1. Supported Cores & Architecture

- Releases provide a **0-core base HAP** (`ShinkiEMU-Manager-<version>-ohos-aarch64-debug-test-signed.hap`).
- Supported cores declare `ohos_hap` in [`build/cores.toml`](../../build/cores.toml), currently including `shinki.emu.musica`, `shinki.emu.cmvs`, `shinki.emu.adv32`, and `shinki.emu.lucifen`.
- Starting with Manager `0.4.0`, OpenHarmony uses `wgpu 30.0.1` + `FemtoVGWGPURenderer` hardware acceleration with automatic fallback to software rendering if initialization fails. You can also toggle `auto` / `software` manually under **Settings → System**, or force software rendering with `SHINKI_EMU_OHOS_SOFTWARE=1`.

### 2. Assemble & Install the HAP

- **Cloud assembly**: Just like iOS, run **Assemble Mobile Package** (`.github/workflows/assemble-mobile.yml`) in your fork with `platform` set to `ohos` and `cores` set to `all` or a specific core list. The workflow provisions the HarmonyOS command-line tools automatically and outputs a temporary test-signed HAP.
- **Local assembly & installation**: Pass the 8 `--ohos-*` signing flags to `shinki-pack assemble` (see the [CLI & Environment Reference](cli-reference.md)), then install via `hdc` onto a developer-enabled ARM64 device that trusts your signature:

```sh
hdc -t <device_id> install ShinkiEMU-ohos-assembled.hap
```

> If a device rejects the test signature, stop and switch to your own valid debug signing configuration—do not force changes to system trust policies.

---

## Quick Mobile FAQ

- **Running low on phone storage?** By default, applying a Luau translation patch writes to a new directory (using 2× the space temporarily). Once you verify the patched copy works, you can delete the unpatched copy on your phone (keeping a backup on your PC), or run the patch wizard in desktop Manager first and transfer only the finished output.
- **Device getting warm or dropping frames?** Open **Settings → System** and cap **Frame rate limit** at `30` or `60`. Under **Filters**, switch to **Original** or a lightweight filter like `Sharp Bilinear` or `Anime4K S` instead of heavier `VL` or `Real-ESRGAN` stages. Toggle **Performance overlay** in the in-game menu to inspect frame timings in real time.
- **How do I transfer saves between phone and PC?** Close the game on both devices first, then copy the save folder following [User Guide → Data Directories & Save Management](user-guide.md#data-directories--save-management) and your core's dedicated documentation.

For additional fixes, see [Troubleshooting & FAQ](troubleshooting.md).
