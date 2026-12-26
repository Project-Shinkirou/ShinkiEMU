---
title: Quick Start
description: A 3-minute beginner's guide for visual novel players — download ShinkiEMU, import your games, install a native core, and start playing.
---

# Quick Start

New to ShinkiEMU? This guide walks visual novel (VN / galgame) players step by step through installing Manager, adding your library, installing a native engine core, and launching your first title.

Open [Web Manager](https://project-shinkirou.github.io/shinkiemu/manager/stable/) in desktop Chrome or Edge. In **Cores**, install a compatible Web core, then select the game folder in **Library**. The browser starts without cores and cannot load desktop libraries.

> [!IMPORTANT]
> **Free & Open Source**: ShinkiEMU is completely free, open-source software. Download it only from the [official portal](https://project-shinkirou.github.io/en/shinkiemu/#download) or [GitHub Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases). If you paid anyone for it, request a refund and report the reseller.

## 4 Things to Know Before You Start

1. **ShinkiEMU does not include games**: You need your own legally obtained PC game folder (from Steam, DLsite, a physical disc, or an official digital installer).
2. **No system locale change or Locale Emulator needed**: Japanese PC visual novels traditionally required changing Windows system locale or running Locale Emulator (LE). ShinkiEMU's native engine cores decode Shift-JIS (CP932) and other encodings directly—**no locale hacks required**.
3. **No need to guess the engine**: ShinkiEMU includes built-in auto-detection for **100 visual novel engine families**. Add your game folder and Manager automatically identifies the engine and tells you which core to install.
4. **"Engine recognized" is not a full-playthrough guarantee**: Actual playability varies by script extensions, encryption, and video formats. Check the [Compatibility Catalog](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) before you dive in.

## Step 1: Download & Install Manager for Your Platform

Grab the release package for your device from the [official download page](https://project-shinkirou.github.io/en/shinkiemu/#download) or [GitHub Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases):

| Platform | Download & Launch | How Engine Cores Are Installed |
|---|---|---|
| **Windows x64** | Download `*-windows-x86_64.zip`, extract the entire archive to a writable folder (do not copy the `.exe` out by itself), and run `shinki-emu-manager.exe` | Install on demand from the in-app **Cores** page |
| **Linux x64** | Download `*-linux-x86_64.AppImage`, make it executable (`chmod +x`), and run it; install the [system runtime libraries](troubleshooting.md#linux-desktop-runtime-libraries) first | Install on demand from the in-app **Cores** page |
| **macOS (Apple Silicon / Intel)** | Download `*-macos-universal.dmg`, open it, and drag `ShinkiEMU.app` into **Applications** (ad hoc signed, not notarized; you may need to allow it in System Settings on first launch) | Install on demand from the in-app **Cores** page |
| **Android (9+ / API 28+)** | Download and install the production-signed universal APK (`*-android-universal.apk`, supporting both `arm64-v8a` and `x86_64`) | Install online on the in-app **Cores** page, or import an ABI-matching core ZIP |
| **iOS (16+)** | Releases provide a **0-core base IPA** (`*-ios-aarch64-device-sideload.ipa`); assemble the cores you want via the `assemble-mobile` workflow or `shinki-pack`, then re-sign and sideload with your personal signing identity | Loaded from inside the assembled IPA (see [Mobile Guide](mobile-guide.md#ios-assembly--sideloading-guide-ios-16)) |
| **OpenHarmony** | Releases provide a **0-core test-signed HAP** (`*-ohos-aarch64-debug-test-signed.hap`); assemble supported OHOS cores via `assemble-mobile` or `shinki-pack` | Loaded from inside the assembled HAP (see [Mobile Guide](mobile-guide.md#openharmony--harmonyos-guide)) |

> [!TIP]
> Playing on a phone or tablet (Android / iOS / OpenHarmony)? Read the dedicated [Mobile Play & Assembly Guide](mobile-guide.md) to learn how to transfer PC games to mobile, avoid garbled Japanese archive filenames, and configure storage permissions.

## Step 2: Complete First-Time Setup

On first launch, Manager opens a short two-step setup (you can click **Skip** at any time and reopen it later under **Settings → About → Run first-time setup again**):

1. **Add library folders**: Choose the folder where you store your PC visual novels.
   - **Android 11+ users**: You will see an **Allow access to all files** button here. Several native cores need direct filesystem paths to read large archives, so granting this permission is recommended (you can also skip it now and enable it later in **Settings → Library folders**).
2. **Choose appearance**: Pick your theme (**Follow system** / **Light** / **Dark**) and cover size (**Large** / **Medium** / **Small**).

Good to know:
- **Interface language** follows your operating system automatically (Simplified Chinese, English, or Japanese) and can be changed anytime under **Settings → System → Language**.
- **Metadata lookup, core catalog, and update checks** work online by default: Simplified Chinese UI prioritizes **NextMoe**, while English and Japanese UIs prioritize **VNDB**. You can switch or disable networking anytime under **Settings → Network & metadata**.

## Step 3: Add Games to Your Library

Add legally obtained games using whichever method fits your collection:

1. **Add local game folders (most common)**
   - Click **Add folder** in the Library header and pick a folder containing one or more games (Manager scans up to 5 levels deep by default; adjustable from `0` to `16` under **Settings → Library folders**).
   - Manager reads games in place and **never copies or modifies your game files or original saves**.
   - If your game is an installer (`setup.exe`) or an archive (`.zip`/`.rar`/`.7z`), install or extract it on a PC first, then add the resulting playable game folder to Manager.
2. **Download directly from official stores**
   - Click **Download** in the Library header and sign in to **Steam** (QR login, account/password + Steam Guard, or desktop client sign-in import) or **DLsite** (built-in web sign-in) to download PC titles you already own.
3. **Read physical game discs directly (desktop)**
   - On Windows, macOS, and Linux, click **Open game disc** in the header to scan and play directly from a mounted game data disc (read-only, nothing copied).

## Step 4: Install the Native Engine Core

1. If a game in your library shows a missing core, click the title card and select **Open Cores**, or open the **Cores** tab in the sidebar / bottom navigation bar.
2. Find the matching core for that engine (for example, `rfvp` for FVP, `siglus_rs` for SiglusEngine, `kirikiroid2-web` or `krkr2` for KiriKiri, or the multi-engine `CrySirror` core) and click **Install**.
3. Manager downloads the core package from the official catalog and verifies its SHA-256 digest automatically. If desktop or Android prompts you to **restart Manager** for the new core to take effect, restart once.

> [!NOTE]
> One engine family can have multiple independent cores—for example, `shinki.emu.musica` and `ReMinori` for Musica, `shinki.emu.cmvs` and `cmvs-rs` for CMVS, or `kirikiroid2-web` and `krkr2` for KiriKiri. If one core does not behave well on a specific title, switch to another core on the title's details page.

## Step 5: Launch Your Game & Use the In-Game Menu

Head back to **Library**, select your title, confirm the engine and core, and click **Start game**.

Once the game opens, remember how to summon the **ShinkiEMU in-game menu** (for picture filters, performance overlay, fullscreen, or exiting safely):

- **Desktop**: While a game is running, `Esc`, `Ctrl`, `Enter`, `Space`, arrow keys, and `F1–F12` go **directly to the game** (so `Esc` opens the game's own system menu). To open ShinkiEMU's overlay menu, **move the mouse and click the circular menu button in the top-right corner** (it auto-hides after 3 seconds of inactivity), or press **`R3`** (right stick click) on a controller if unbound.
- **Phone / Tablet**: Tap the translucent menu button in the top-right corner, or use the system **Back** button / gesture.
- **Save protection against accidental exits**: Whether you pick **End game and return** from the in-game menu or click the desktop window's `×` button, Manager opens a confirmation prompt focused on **Resume** by default so unsaved progress is not lost by mistake.

## What to Read Next

- **Explore every feature** (Anime4K / Real-ESRGAN / FSR upscaling filters, live AI translation, controller mapping, Steam/DLsite downloads, sandboxed Luau patches, and original save compatibility) → read the [User Guide](user-guide.md).
- **Play on Android, iPhone/iPad, or OpenHarmony** → read the [Mobile Play & Assembly Guide](mobile-guide.md).
- **Game not detected, missing glyphs, black screen, or download errors?** → check [Troubleshooting & FAQ](troubleshooting.md).
- **Want to help make ShinkiEMU better (zero coding required!)?** → read the [Player Community Guide](community-guide.md) to submit a compatibility report for a game you tested or request a title you want to play.
