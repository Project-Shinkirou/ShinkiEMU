---
title: Troubleshooting & FAQ
description: Solutions for game detection, core installation, missing glyphs or garbled text, GPU filters, live AI translation, mobile permissions, Linux libraries, store downloads, and safe log redaction.
---

# Troubleshooting & FAQ

Use this guide to diagnose game detection problems, crashes, missing glyphs, black screens, store download errors, or save issues. You can also browse the portal [FAQ](https://project-shinkirou.github.io/en/shinkiemu/faq/).

---

## Scanning & Game Detection Issues

### My Game Does Not Appear After Adding a Folder

Check these five common causes in order:

1. **The game is still compressed or an installer**: ShinkiEMU detects unpacked, playable game directories—not `.zip`/`.rar`/`.7z` archives or unexecuted `setup.exe` installers. Install or extract the game on a PC first.
2. **Nested deeper than the scan depth**: Default scan depth is **5 levels**. If your folders are nested deeper, raise **Maximum nesting depth** under **Settings → Library folders** (up to `16`) and refresh.
3. **You previously removed the title**: Removed games move to the ignore list. Check **Settings → Library folders → Removed titles** and click **Restore**.
4. **Partial-scan warnings occurred**: After refreshing, check the top banner or **Settings → Library folders** to see if any folders were skipped due to permissions, broken symlinks, or nesting limits.
5. **Unsupported engine or data inside a subfolder**: Some releases (such as Key's SiglusEngine titles) put `Start.exe` in the outer folder while the actual engine data lives under `StartData/GameData/`. If the engine itself is not yet covered, submit a request via the [Game / Engine / Feature Request form](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=feature_request.yml).

### The Engine Was Recognized, but Launching Says "Missing Core"

Recognizing an engine family and having an installed core are separate steps:

- Manager lists 100 engine families. Check the [cores page](https://project-shinkirou.github.io/en/shinkiemu/cores/) for a package for your platform, then check compatibility for your edition of the game.
- Click **Open Cores** on the game's details page, install the matching core, and restart Manager if prompted.
- For **NScripter / ONScripter** titles, you can try the `crysirror-onscripter` logical sub-core bundled in the `CrySirror` package.
- If no core exists for that engine yet, check progress in the [Compatibility Catalog](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) or request support in [GitHub Issues](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=feature_request.yml).

---

## In-Game Video, Text, Audio & Controls

### Text Appears as Boxes (`□□□`), Missing Glyphs, or Garbled Characters

1. **Garbled archive extraction**: If filenames themselves are garbled, go back to a PC and re-extract the archive using 7-Zip or Bandizip set explicitly to `Shift-JIS (932)` before re-importing.
2. **Core font or encoding settings**: Open **Game settings → Emulator & rendering** and check the core's font and encoding options:
   - `cmvs-rs` lets you explicitly set `encoding` (`shift-jis` / `gbk` / `utf-8`) and `font`;
   - `shinki.emu.adv32` accepts `font_file` pointing to a translation-patch font inside the game directory;
   - `CrySirror` QLIE Chinese releases can set `font_locale = zh-Hans`, and Silvana translated-launcher imports need `mixed_resource_names = true`;
   - Both `rfvp` and `siglus_rs` expose font configuration and CJK fallback fonts.
3. **Japanese release patched with an older fan translation**: Legacy Windows DLL-hook or binary-patched launcher `.exe` files cannot run directly inside native cores. Look for a reviewed [online Luau patch](https://project-shinkirou.github.io/en/shinkiemu/patches/), or play the unmodified original files with live AI translation.

### Pressing `Esc` on Desktop Does Not Open the ShinkiEMU Menu

This is by design: while playing on desktop, all standard keys (`Esc`, `F1–F12`, `Ctrl`, `Enter`, `Space`, etc.) go directly to the game engine so `Esc` opens the game's own system menu.

- **Open the ShinkiEMU in-game menu**: Move the mouse and click the **circular menu button in the top-right corner**; on a controller, press an unbound **`R3`**; on mobile, tap the translucent top-right button or press the system **Back** button.
- Clicking the desktop window's `×` close button also triggers a safe exit confirmation instead of closing immediately and risking unsaved progress.

### Black Screen at Launch, Missing OP Video, or No Audio

- **RFVP native video fails on Linux**: Make sure GStreamer 1.x and its decoder plugins are installed (see [Linux Desktop Runtime Libraries](#linux-desktop-runtime-libraries)).
- **Core-specific setup required**: For example, `impacto` requires selecting a matching `profile` in Game settings (such as `cc-steam`, `sg-pc`, or `sg0-pc`); `shinki.emu.musica` encrypted PAZ archives require your own local private `key.toml`; and `shinki.emu.adv32` or `CrySirror` QLIE titles bypassing physical disc checks require explicitly enabling `skip_disc_check`.
- Check the [Compatibility Catalog](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for known limitations on your exact release.

### Crash or Black Screen After Changing Graphics Backend or Filters

- **Automatic startup crash watchdog**: If manually changing **Graphics Backend** under **Settings → System** causes Manager to crash on startup, **simply open Manager again**—the watchdog detects that the previous launch crashed before rendering its first frame and automatically resets to `Automatic`.
- **Manual environment overrides**: You can also force a backend temporarily via environment variables—for example `WGPU_BACKEND=gl` on Linux, `WGPU_BACKEND=vulkan` on Windows, or `SHINKI_EMU_OHOS_SOFTWARE=1` on OpenHarmony.
- **Filter fallback**: Open **Filters** and click **Restore previous filters**, or switch to **Original** to isolate a problematic stage.
- **Real-ESRGAN filter does not activate**: `realesr-animevideov3` requires converting the official `.pth` weights yourself and placing the `.shinki-srvgg` file into `<data folder>/effects/models/` (see [User Guide → Picture Filters, Upscaling & Graphics Settings](user-guide.md#picture-filters-upscaling--graphics-settings)).
- **Custom HLSL (Magpie v4) filters unavailable**: Verify DXC (`dxcompiler`) is present or point `SHINKI_EMU_DXC_PATH` to it. OpenHarmony does not support HLSL DXC compilation—use the built-in pure WGSL filters instead.

---

## Live AI Translation Issues

1. **Enabled, but no translations appear in game**:
   - Check on the **Cores** page that the game's active core supports text replacement or non-blocking translation (not every core implements the text-hook ABI yet).
   - Confirm the top **Enable live translation** toggle in **Settings → Live translation** is on, at least one provider is marked **In use**, and **Test connection** succeeds.
2. **Connection test reports a protocol or URL error**:
   - Remote endpoints must start with **`https://`**; plaintext `http://` is permitted only for `localhost`, `127.0.0.1`, and `[::1]`.
   - When using **Ollama** or **LM Studio**, the form still requires a non-empty API Key—enter any placeholder such as `local` or `ollama`, and confirm the local server is listening (Ollama defaults to port `11434`, LM Studio to `1234`).
3. **Cannot edit translation settings while a game is running**: Settings are locked during active gameplay for thread safety. Close the running game first to make edits.

---

## Platform-Specific Troubleshooting

### Linux Desktop Runtime Libraries

Linux x86_64 releases ship as an **AppImage**. Make it executable before running:

```sh
chmod +x ShinkiEMU-Manager-*-linux-x86_64.AppImage
./ShinkiEMU-Manager-*-linux-x86_64.AppImage
```

- On systems without FUSE (such as containers or minimal distros), launch with `APPIMAGE_EXTRACT_AND_RUN=1 ./ShinkiEMU-Manager-*.AppImage`.
- Linux bundles rely on system graphics, audio, and WebView libraries. On Ubuntu 24.04 and Debian-based desktops, install:

```sh
# Manager UI and store web sign-in (WebKitGTK 4.1 + GTK 3)
sudo apt-get install -y libwebkit2gtk-4.1-0 libgtk-3-0t64 libfontconfig1 libasound2t64

# Common native core runtime libraries (OpenGL / X11 / Pango / OpenMP / DRM)
sudo apt-get install -y libgl1 libglx0 libopengl0 libx11-6 libgomp1 libdrm2 libpangocairo-1.0-0 libpangoft2-1.0-0

# GStreamer 1.x + plugins for native video playback in RFVP
sudo apt-get install -y libgstreamer1.0-0 libgstreamer-plugins-base1.0-0 libglib2.0-0t64 gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-libav
```

On other distributions, install the equivalent packages (older Debian/Ubuntu releases before the `t64` transition use `libglib2.0-0`, `libgtk-3-0`, and `libasound2`) and run under a GPU-accelerated X11 or Wayland session. Each core's `build.json` (`system_dependencies`) lists the exact system SONAMEs it requires.

### Android Issues

- **Crossed-out folder icon on a game card**: The selected core cannot read that folder directly through SAF alone. On Android 11+, grant All Files Access under **Settings → Library folders → Allow shared storage access**.
- **Offline core ZIP install fails**: Confirm the ZIP matches your device ABI (`aarch64-linux-android` / `arm64-v8a` for almost all physical phones; `x86_64-linux-android` for x86 emulators) and uses the v2 core package format.
- **Core installed, but game still reports missing core**: After installing, updating, or removing a core on Android, **fully close and reopen Manager**.
- **Android emulator freezes on the first frame**: Under software Vulkan/SwiftShader rendering, Slint 1.18.1 renders only the initial frame and stops refreshing on input. Start the emulator with host GPU acceleration (`-gpu host`) or test on a physical device.
- **Cannot upgrade over an existing APK**: If an early development build signed with an old test key is installed, back up your data, uninstall the old build, and install the production-signed APK.

### macOS, iOS & OpenHarmony Issues

- **macOS says the developer cannot be verified or the app is damaged**: The official Universal DMG is ad hoc signed and not Apple-notarized. Allow it under **System Settings → Privacy & Security**, or—after confirming the download came from official GitHub Releases—run `xattr -dr com.apple.quarantine /Applications/ShinkiEMU.app`.
- **No cores available to install on iOS**: Releases provide a **0-core base IPA**. Follow [Mobile Guide → iOS Assembly & Sideloading](mobile-guide.md#ios-assembly--sideloading-guide-ios-16) to assemble cores via GitHub Actions or `shinki-pack` before re-signing and sideloading.
- **OpenHarmony display glitches or hardware rendering fails**: Switch to **Software rendering** under **Settings → System**, or set `SHINKI_EMU_OHOS_SOFTWARE=1`.

---

## Store Download Issues

### DLsite or DMM Sign-In Page Fails to Open on Windows / Linux

- **Windows**: Requires the Microsoft Edge WebView2 Runtime (preinstalled on Windows 11; install the official Evergreen WebView2 Runtime on Windows 10).
- **Linux**: Verify `libwebkit2gtk-4.1-0` (along with GTK 3) is installed.

### "Downloaded archives need manual extraction or installer run"

The store distributed a `.rar` archive, split volumes, or an official self-extracting installer. ShinkiEMU never executes downloaded executables automatically: click **Open download folder**, extract or run the official installer yourself, and add the finished playable game folder to your library.

### "Update status unavailable"

Shown normally whenever a store API does not expose a reliable local build identifier (such as DLsite) or while offline. For Steam titles, refresh your library to query again.

### Diagnosing a DLsite Title That Cannot Resolve a Download Plan

If an owned DLsite PC work fails to resolve a download plan, reproduce the download in a signed-in browser and export a HAR file with response bodies covering the chain from `https://play.dlsite.com/api/v3/download?workno=<work-id>` through redirects and `/home/download`, `/home/serial`, or split-volume requests. **Before sharing, thoroughly strip all `Cookie`, `Set-Cookie`, serial numbers, and signed URL tokens—never publicly upload raw HAR files.**

---

## Patch & Save Issues

### Patch Prompts "Core Update Required" or Missing Capabilities

Some native conversion recipes require specific core capability bits (for example, newer Musica native patches require capability bits `256` / `512`, and RFVP native-script patches require `64 | 128`):

1. Open **Cores**, refresh the catalog, and update the required core.
2. Close any active game and restart Manager when prompted.
3. Return to the title's details page and click **Load configuration**, or re-run the patch.

### Save Compatibility & Legacy Beta Data

- **Original save exchange**: For `shinki.emu.musica`, copy compatible files between Windows `Documents\minori\<title>\` and `<game>/.shinki/musica/minori/<title>/` (in either direction). Always close the game first.
- **Early beta `.asav` files**: Early Musica beta `.asav` files (`AMUSSV06` and older) are incompatible with current original-format saves. ShinkiEMU leaves old files untouched; back them up and start fresh saves.
- **Historical `Manager 0.1.0-beta.7` Windows version label**: Known historical issue—the official `beta.7` Windows binary self-reported `0.1.0-beta.6`. Fixed from `0.1.0-beta.8` onward.

---

## Collecting Logs Safely & Getting Help

1. **Inspect and redact logs**:
   - Desktop: Open **Settings → About → View log** and copy only the relevant lines around the failure, or click **Open log folder** to view `diagnostics/shinkiemu.jsonl` (you can raise **Log level** to `debug` under **Settings → System**).
   - Android: Open **Settings → About → Share diagnostic logs** to export an automatically redacted summary.
   - **Before posting publicly, remove** personal username paths, decryption keys, game text, and account details—never upload full raw log files.
2. **Where to ask or report**:
   - Usage questions, filter setups, and general discussion → [GitHub Discussions](https://github.com/Project-Shinkirou/ShinkiEMU/discussions)
   - Reproducible software bugs → [Bug Report form](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=bug.yml)
   - Bugs inside an external engine's own VM or renderer → check the upstream repository link on each core's page under [Core Concepts & Per-Core Notes](index.md#core-concepts--per-core-notes) (see also the [Player Community Guide](community-guide.md)).
