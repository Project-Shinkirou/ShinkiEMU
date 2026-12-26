---
title: User Guide
description: Complete guide to ShinkiEMU Manager — library organization, core installation, controls and controllers, store downloads, live AI translation, GPU filters, Luau patches, and save compatibility.
---

# User Guide

New to ShinkiEMU? Start with the [Quick Start](quick-start.md). Playing on a phone or tablet? Pair this guide with the [Mobile Play & Assembly Guide](mobile-guide.md).

---

## Installation, First Launch & Navigation

### Download & Launch

Download the Manager package for your platform and architecture from the [official portal](https://project-shinkirou.github.io/en/shinkiemu/#download) or [GitHub Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases):

- **Windows x64**: Extract the entire ZIP into a writable directory, keeping all bundled dependencies, resources, and license files together, then run `shinki-emu-manager.exe` (do not copy the `.exe` out on its own).
- **Linux x64**: Download the `.AppImage`, make it executable (`chmod +x`), and launch it. On systems without FUSE, run with `APPIMAGE_EXTRACT_AND_RUN=1`. Install the [system runtime libraries](troubleshooting.md#linux-desktop-runtime-libraries) first.
- **macOS (Universal)**: Open the `.dmg` and drag `ShinkiEMU.app` into **Applications**.
- **Android (9+ / API 28+)**: Install the production-signed universal APK (contains both `arm64-v8a` and `x86_64`).
- **iOS (16+) & OpenHarmony**: Releases provide 0-core base `.ipa` / `.hap` packages; follow the [Mobile Guide](mobile-guide.md) to assemble the cores you want before installing.

Running `shinki-emu-manager` on desktop without a subcommand opens the GUI; run `shinki-emu-manager --help` to see built-in CLI commands (detailed in the [CLI Reference](cli-reference.md)).

### First-Time Setup & Layout

On first launch, Manager runs a skippable two-step setup (1. add library folders, plus optional All Files Access on Android; 2. choose theme and cover size). You can reopen it anytime under **Settings → About → Run first-time setup again**.

Top-level navigation has **5 main pages** (adapting automatically between a bottom navigation bar, compact rail, and expanded sidebar depending on window width):

1. **Library**: Browse, search, filter, and launch titles; add folders, open game discs, or launch store downloads.
2. **Patches**: A 5-step wizard for applying reviewed online or local sandboxed Luau patches, or restoring in-place patches.
3. **Cores**: Inspect, install, update, uninstall, and diagnose native engine cores, and edit global defaults.
4. **Filters**: Build and tune the global GPU picture filter chain and switch presets.
5. **Settings**: Organized into **8 categories**—**Appearance**, **System**, **Library folders**, **Network & metadata**, **Live translation**, **Input & controllers**, **Manager updates**, and **About**.

### Appearance & Interface Language

- **Appearance (Settings → Appearance)**: Choose Dark / Light / Follow system themes (with a live preview), layout density (**Comfortable** / **Compact**), cover size (**Large** / **Medium** / **Small**), **Grid** / **List** view, **Reduce motion**, and **Compatibility badges on covers**.
- **Interface language (Settings → System → Language)**: Supports **Follow system**, Simplified Chinese, English, and Japanese, applying immediately. Manager bundles Chinese and Japanese fonts to supplement system fonts, using Japanese glyph forms when the UI is in Japanese.
- **Metadata language fallback**: Titles, descriptions, and patch notes prefer your active UI language, falling back from Japanese to English and from English to Simplified Chinese when an entry is missing.

### Manager Updates

Manager checks GitHub Releases once in the background at startup (non-blocking, with no error popup on failure), and you can check manually under **Settings → Manager updates**. Pre-release builds have **Include pre-releases** enabled by default.

When a newer version is found, Manager displays its version number, release notes, and action buttons (**Skip this version** or dismiss the banner). Clicking **Go to download**:

- **Windows / Linux / macOS (desktop)**: When the release record includes file size and a SHA-256 digest, Manager **downloads and verifies SHA-256 directly in-app** without silently overwriting the running binary:
  - **Windows**: Opens the temporary download folder after verification so you can extract and replace manually;
  - **Linux**: Sets the executable bit (`0700`) on the verified `.AppImage` and opens its folder;
  - **macOS**: Automatically mounts the verified `.dmg` for drag-and-drop updating.
  - If digest fields are missing, Manager falls back to opening the download URL in your browser.
- **Android / iOS / OpenHarmony (mobile)**: Opens the APK download link or GitHub Release assets page in your system browser.

---

## Managing Your Game Library

### Adding Local Games, Scan Depth & Refreshing

- Click **Add folder** in the Library header to add a game directory. Manager scans in place, **never copies or modifies your game files or original saves**, and recognizes **100 visual novel engine families** even offline and before any cores are installed.
- **Scan depth**: Recursively scans **5 levels** deep by default; adjust from `0` (root directory only) to `16` under **Settings → Library folders** (takes effect on the next scan).
- **Refresh & partial-scan warnings**: Press **`F5`** or click refresh on desktop, or pull down and release on touchscreens. If a scan encounters unreadable folders, directories deeper than the nesting limit, or import warnings, Manager skips the problematic entries, finishes scanning everything else, and surfaces explicit partial-scan warnings in the banner and under **Settings → Library folders** rather than hiding missed games silently.
- **Removing a library folder**: Removing a root under **Settings → Library folders** stops future scans of that directory while keeping already-imported titles in your library.
- **Removing a single title & Undo**: Right-click a game card (or long-press for 500 ms on touch, or press `Menu` / `Shift+F10`) and choose **Remove from library**. This only hides the entry and adds it to your ignore list—**it never deletes your game folder or saves**—and offers one-click **Undo** in the toast notification. Hidden titles live under **Settings → Library folders → Removed titles**, where you can click **Restore**, or **Delete ignore record** (clears the ignore record so a future scan can re-add the game, still without touching game files).
- **Android storage permissions**: On Android 11+, if a compatible core needs direct filesystem paths, grant **Settings → Library folders → Allow shared storage access**. A **crossed-out folder icon** on a game card means the selected core cannot read that directory directly; open the game's details page for the exact reason and fix. See the [Mobile Guide](mobile-guide.md#2-library-folders--storage-permissions-saf-vs-all-files-access).

### Reading Physical Game Discs (Desktop)

On Windows, macOS, and Linux, the Library header includes **Open game disc** for scanning and playing directly from mounted read-only data discs (CDFS / ISO9660 / UDF):

- With one disc mounted, Manager scans it immediately; with multiple discs mounted, it lists each volume name and path so you can pick one.
- Scanning and launching read directly from the disc without copying files, ejecting the tray, mounting disc images, or running installers.
- Manager verifies the same disc is still inserted before launching (if you swap discs, click **Open game disc** again). Because discs are read-only, patches cannot be applied; games that must write into their own directory, or installer-only discs containing only `setup.exe`, need to be installed to your drive first.

### Multi-Keyword Search & 5-Dimension Filtering

Click **Search** in the header or press **`Ctrl+F`** to filter your entire library:

- **Multi-keyword full-field search**: Separate terms with spaces to match across title, original title, aliases, localized titles, developer, tags, folder name, engine, core, VNDB / NextMoe / Bangumi IDs, and bound release titles simultaneously.
- **Sorting**: Sort by **Title** (default; titles missing a core appear after ready titles), **Recently played**, or **Play time**.
- **5 filter groups** (with active-count badges and one-click reset): **Engine**, **Playability** (**All** / **Ready** / **Missing core** / **Unknown engine**), **Compatibility**, **Metadata** (**Linked** / **Unlinked**), and **Play status** (**Played** / **Unplayed**).

### Title Details & Per-Game Settings

Select any title card to open its details panel (docked right on wide screens, overlay on medium screens, bottom drawer on narrow screens):

- **Header actions**: Displays cover art, title, release name, engine and compatibility badges, a core switcher, **Start game** (or **Open Cores**), and **Game settings**.
- **Three detail tabs**:
  1. **Overview**: Synopsis, total play time, last played time, folder name, developer, release date, platforms, aliases, and tags. If you own multiple copies of the same visual novel (such as an original Japanese copy and a translated copy), **Other editions of this title** at the bottom lets you jump between them.
  2. **Compatibility**: Shows the compatibility rating and notes matching your current platform, architecture, core, and release, along with **Manage releases…** and the one-click **Report compatibility** button.
  3. **History**: Lists local play sessions alongside a manual **Bangumi** sync card.
- **Game settings** contains 3 sections: **Emulator & rendering** (switch core, apply metadata recommended settings in one click, internal render resolution, core-specific advanced parameters), **Keys** (per-game controller button override), and **Metadata** (link or change the VNDB work and specific release).

---

## Managing Engine Cores

Open **Cores** in the navigation bar to browse all known cores grouped by engine family on the left, and view versions, capabilities (such as CPU frame output, text replacement, or session pause), upstream project links, diagnostics, and global defaults on the right.

- **Online install & updates**: Click **Install** or **Update** to download the platform/architecture-matched core ZIP from the official catalog with SHA-256, size, and identity verification. The **Cores** nav icon displays a badge when updates are available.
- **Multi-core packages & sub-engine defaults**: Multi-engine packages such as `CrySirror` bundle 33 logical sub-cores inside one dynamic library. Expand the package on the **Cores** page to configure or reset global defaults for each logical sub-core individually, complete with path-type filtering and live validation (`shinki.emu.config_paths`).
- **Install from a local ZIP**: Click **Install from file…** to import a third-party or self-built v2 core ZIP (no catalog listing required). Manager strictly validates `core.json` and every file's SHA-256 digest. Cores run native code without sandboxing, so only install packages from sources you trust.
- **Restart-to-apply semantics**: Changes made after desktop Manager has loaded its core inventory—and all core installs, updates, or removals on Android—are staged as pending and take effect automatically after restarting Manager. Uninstalling a core requires confirmation to prevent accidental removal.
- **Deferred activation & privacy**: Browsing **Library** and **Cores** reads only static metadata and `core.json` and **never loads native core code**. Manager activates a core only when you explicitly open its advanced configuration, run diagnostics, or launch a game.

---

## Controls, In-Game Menu & Controllers

### Keyboard & Touch Input

- **Desktop keyboard (important!)**: While a game is running and the ShinkiEMU menu is closed, all standard keys (`Esc`, `F1–F12`, `Ctrl`, `Shift`, `Alt`, `Enter`, `Space`, arrow keys, letters, and numpad) go **directly to the game engine**. Pressing `Esc` opens the game's own system menu, and `Ctrl` (skip) / `Enter` (advance) follow the game's original bindings.
- **Touchscreen**: Taps and drags map directly to native pointer input without cluttering the screen with extra virtual overlays.

### Opening the ShinkiEMU In-Game Menu

| Method | Devices | Notes |
|---|---|---|
| **Top-right circular menu button** | Desktop & Mobile | Appears on desktop when you move the mouse and hides after 3 seconds of inactivity; stays translucent on touchscreens and hides while your finger touches the game view. |
| **System Back button / edge-swipe** | Android / Mobile | Opens or closes the in-game menu directly. |
| **Controller `R3` (right stick click)** | Desktop | Opens the in-game menu whenever `R3` is not bound to a game key. |

### In-Game Menu Options, Pausing & Save-Safe Exit

Inside the in-game menu you will find:

- **Resume**: Closes the menu and returns to the game. Opening the menu suspends game input; if the core supports the `shinki.emu.session_pause` extension (listed as **Session pause** on its Cores detail page), it also pauses the game clock and audio. Manual pause stays independent from OS minimize/background events so switching back to the window will not unpause unexpectedly.
- **Core quick actions**: Cores implementing the `SessionMenu` extension can add native shortcuts (such as quick save, quick load, auto-play, skip, backlog, or system settings). Manager does not fabricate out-of-engine save states.
- **Screen filter**: Toggle the **Performance overlay** (game FPS, filtered output FPS, resolution, and per-stage CPU/GPU frame timings), adjust scaling, or tweak your filter chain live while playing.
- **Fullscreen / Exit fullscreen**: Toggle fullscreen mode.
- **End game and return (confirmation guard)**: Clicking this—or clicking the desktop window's close button `×`—opens a confirmation screen (**"End game and return to the library? Unsaved progress may be lost."**) with focus on **Resume** by default to prevent accidental save loss.

### Desktop Controller Support (Settings → Input & controllers)

Windows, Linux, and macOS include built-in controller support powered by `gilrs` (not yet available on mobile):

- **Global toggle & stick dead zone**: Enabled by default, with Low / Medium (default) / High dead-zone presets and a live button highlight indicator.
- **VN default preset**: South (A / ×) → `Enter`, East (B / ○) → `Esc`, North (Y / △) → `Space`, Start → `Enter`, Select → `Esc`, D-pad and left stick → Arrow keys. All 20 controller inputs can be freely rebound to 58 keyboard keys, with **per-game overrides** available under **Game settings → Keys**.
- **Full controller UI navigation**: Browse your library, details panel, and in-game menu using D-pad / left stick to move focus, `L1` / `R1` to switch focus groups, South to confirm, East to go back, and unbound `R3` to open the in-game menu—play comfortably from the couch with no mouse or keyboard.

---

## Direct Store Downloads

Click **Download** in the Library header to open Store downloads. Sign-in credentials (cookies and refresh tokens) are kept **only in your operating system's secure secret store** (Windows Credential Manager, macOS/iOS Keychain, Linux Secret Service, AndroidKeyStore-backed encrypted storage), never in installation records or logs. Signing out deletes that store's saved credentials immediately.

- **Steam**
  - **Sign-in options**: Scan a locally rendered QR code with the Steam mobile app, sign in with account/password + Steam Guard code or mobile confirmation, or import a cached local Steam desktop client session on PC.
  - **Download & maintenance**: Search owned titles, pick depots (Windows depots are selected by default, even on mobile; select extra language depots as needed) and a branch, and download into any writable library folder. Supports **Check updates** (reusing unchanged chunks), **Verify and repair**, and resuming interrupted downloads. Keep the `.DepotDownloader` folder inside the game directory to retain delta-update capability.
- **DLsite**
  - **Sign-in**: Click **Open sign-in page** to sign in using Manager's built-in system WebView (Edge WebView2 on Windows, `libwebkit2gtk-4.1` on Linux, WKWebView on macOS/iOS, system WebView on Android), completing any CAPTCHA or two-step verification normally. Once signed in, Manager reads the session automatically and closes the ephemeral private WebView—no manual cookie copying.
  - **Download behavior**: Lists owned works from DLsite Play that offer **original PC files** (never installs Play web-reader media as games). Single `.zip` downloads extract automatically with path-safety checks; `.rar`, split volumes, and self-extracting `.exe` installers are kept as-is with the notice **Downloaded archives need manual extraction or installer run**—click **Open download folder**, extract or run the official installer yourself, and add the finished folder to your library. Because DLsite's endpoints do not expose a reliable build ID, update status normally reads `Update status unavailable`. If a specific work fails to resolve a download plan, see [Troubleshooting → DLsite diagnostics](troubleshooting.md#diagnosing-a-dlsite-title-that-cannot-resolve-a-download-plan).
- **DMM GAMES / FANZA**
  - Supports signing in via the built-in web view or local import; **direct game downloads are not yet supported**.

> [!NOTE]
> Manager never strips or bypasses DRM, launch tokens, or store license checks, and never auto-executes downloaded installers. New store installs default to `<library folder>/.shinki/store/<provider>/installs/` and enter your library automatically through the same engine detector used for local folders.

---

## Metadata Sync & Bangumi Tracking

- **Metadata & core catalog endpoints**:
  - Compatibility, patches, and presets (v1): `https://project-shinkirou.github.io/data/shinkiemu/v1/`
  - Official core catalog (v3): `https://project-shinkirou.github.io/data/shinkiemu/v3/`
  - Manager automatically syncs verified snapshots at startup (a corrupted snapshot never replaces a valid local cache), and you can refresh manually under **Settings → Network & metadata → Sync now**.
- **Primary metadata source (NextMoe / VNDB)**: Under **Settings → Network & metadata**, pick **Auto** (default: **NextMoe** for Chinese UI, **VNDB** for English and Japanese UIs), **NextMoe**, or **VNDB**. You can also toggle **Download sensitive covers** here (off by default).
- **Manual work & release linking**: Open **Game settings → Metadata**, enter a VNDB `vID` (such as `v4`) or search by title to link the work, then choose your exact edition (`rID`) under **Release** so compatibility ratings and recommended core presets match accurately.
- **Manual Bangumi progress sync**: Save your personal **Bangumi access token** in **Settings → Network & metadata**, then use the title's **History** tab to manually submit status (**Wish** / **Playing** / **Played** / **On hold** / **Dropped**), a 1–10 rating, and short notes. Manager **never auto-uploads** your play history. *(Due to underlying TLS constraints, Bangumi sync is currently available on desktop and iOS only, not yet on Android or OpenHarmony.)*

---

## Live AI Translation

Playing an untranslated Japanese or English visual novel? Enable ShinkiEMU's built-in **Live translation** (**Settings → Live translation**) to translate dialogue, speaker names, and choices on the fly when running cores that support text replacement (such as `shinki.emu.musica` and other cores declaring `TextReplacement` / `AsyncTextReplacement`).

### Supported Protocols & 11 Ready-to-Use Presets

Live translation uses a pure Large Language Model (LLM) HTTP architecture with **3 protocols** and **11 built-in presets** (it does not use legacy DeepL or Google web-translate endpoints):

| Category | Built-in Presets | Protocol |
|---|---|---|
| **Official Cloud APIs** | OpenAI (defaults to Responses API; switchable to Chat Completions), Anthropic (Claude), Google Gemini | OpenAI / Anthropic / Gemini |
| **Cloud & Aggregators** | DeepSeek, Alibaba Cloud Model Studio (DashScope), Moonshot AI (Kimi), SiliconFlow, OpenRouter | OpenAI Chat Completions |
| **Local Offline LLMs** | **Ollama** (`http://localhost:11434/v1`), **LM Studio** (`http://localhost:1234/v1`) | OpenAI Chat Completions |
| **Custom** | Custom (any OpenAI, Anthropic, or Gemini compatible endpoint) | User-selected |

### Set Up Live Translation in 3 Steps

1. Open **Settings → Live translation**, click **Add provider**, and select a preset (editing is locked while a game is running—close the game first).
2. Enter your **API Key** (kept in the OS secret store, never written to plain-text config; local servers like Ollama or LM Studio still require a non-empty placeholder such as `ollama`), then click **Test connection** / **Fetch models** to select a model.
   - Security rule: remote URLs must use **HTTPS**; plaintext **HTTP** is allowed only for loopback addresses (`localhost`, `127.0.0.1`, `[::1]`).
3. Tune options as desired and turn on **Enable live translation** at the top of the page (off by default):
   - **Target language**: Defaults to `zh-CN` (supports `zh-TW`, `en`, `ja`, `ko`, or any custom BCP 47 tag).
   - **Timeout**: `5–120 s` (default `15 s`).
   - **Advanced settings**: **Extra prompt** (up to 2000 characters—great for character name glossaries, speech quirks, or tone), **Context lines** (`0–16`, default `8` for pronoun continuity), and **Context character limit** (`1000–12000`, default `6000`).

### In-Game Behavior & Tips

- **Non-blocking audio & animations**: Cores with async translation support keep sprite animations, BGM, and character voices playing smoothly while waiting for a translation.
- **Want to skip waiting and read the original line?** Pressing `Enter`, `Space`, left mouse click, or `Ctrl` while a translation is pending immediately displays the original line and consumes that input (it will not accidentally skip past the line). Fast-forward / skip mode also bypasses pending translations automatically.
- **In-memory session cache**: Caches the latest 128 translations in memory during your current session (cleared when the game closes or context resets; never saved to disk).

---

## Picture Filters, Upscaling & Graphics Settings

Classic visual novels often render at 800×600 or 1280×720, which can look soft on 2K/4K monitors and high-DPI phone displays. ShinkiEMU ships a suite of **pure WGSL cross-platform GPU filters** that work out of the box on desktop and mobile with no external compiler or runtime required.

### Editing the Filter Chain

Open **Filters** in the navigation bar, or **Screen filter** in the in-game menu:

- Click **Add filter** to append a stage to the chain; select any stage to tune parameters, reorder with up/down arrows, or remove it.
- Click **Replace chain** to apply a preset in one click, or pick **Original** to clear all filters.
- Not happy with a tweak? Click **Restore previous filters** to revert immediately.

### Built-in Filters

| Category | Included Filters | Best For |
|---|---|---|
| **Anime4K v4.0.1 (pure WGSL)** | `Mode A` (Restore VL → Upscale M), `Mode B` (Restore Soft VL → Upscale M), `Mode C` (Upscale Denoise VL); plus standalone `Restore`, `Upscale`, and `Upscale+Denoise` (`S` / `M` / `L` / `VL`) | Go-to real-time upscaling and line restoration for anime artwork. Use `S`/`M` on integrated GPUs or phones; try `Mode A/B/C` or `L`/`VL` on dedicated GPUs. |
| **AMD FSR 1.0 (pure WGSL)** | `FSR 1.0` (`EASU` edge-adaptive upscaling + `RCAS` sharpening) | Low overhead and crisp natural edges—great across both desktop and mobile hardware. |
| **Pixel & Retro Scaling (pure WGSL)** | `xBRZ` (2× / 3× / 4×), `Scale2x`, `Sharp Bilinear`, `Lanczos3` | Crisp retro visuals or clean edges without neural-network smoothing. |
| **Denoising (pure WGSL)** | `Deband` | Smooths 8-bit color banding in skies and gradient backgrounds on older titles. |
| **ArtCNN C4F16 / C4F32** | `artcnn16` / `artcnn32` | Built-in 2× luma upscaling for frames and static assets. |
| **Real-CUGAN SE** | `cugan2x` / `cugan2x_conservative` / `cugan4x` | Only affects static GPU assets registered by compatible cores. Put the [matching checkpoint](../../Assets/Effects/RealCUGAN/README.md) in `effects/models/realcugan-se/` under the data directory. |
| **Real-ESRGAN AnimeVideo v3 (pure WGSL)** | `realesr` (2× / 3× / 4×) | High-precision neural upscaling; **requires converting the official weights once** (see below). |
| **Custom HLSL (Magpie format 4)** | **Add filter → Load HLSL effect…** | Loads community Magpie v4 `.hlsl` shaders; requires DXC (`dxcompiler` / `SHINKI_EMU_DXC_PATH`, desktop only; unavailable stages explain why in the picker, including on OpenHarmony). |

> **Enabling Real-ESRGAN AnimeVideo v3 weights**:
> Download the official `.pth` weights from [Real-ESRGAN Releases](https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesr-animevideov3.pth), convert them into `realesr-animevideov3-x4.shinki-srvgg` using `Assets/Effects/RealESRGAN/convert_srvgg.py` (see [Assets/Effects/RealESRGAN/README.md](../../Assets/Effects/RealESRGAN/README.md)), and place the result in `<Manager data folder>/effects/models/`. Selecting 2× or 3× without dedicated scale weights runs the 4× model and downscales cleanly with Lanczos3.

**Upscaled asset cache**

For cores that register static GPU textures, Manager caches losslessly compressed RGBA results of built-in CNN chains in `cache/upscaled/` under the data directory. Re-entering a scene uses the memory cache first. After a restart, disk entries are matched by source pixels, target dimensions, alpha handling, settings, model and GPU identity. Chains containing external Format4 stages bypass this cache.

Desktop hosts retain up to 64 MiB per worker and 1 GiB on disk. Mobile limits are 16 MiB and 256 MiB respectively. Outputs larger than the memory limit bypass caching. The first load includes GPU readback, compression and writing. Missing or corrupt entries fall back to inference.

Cached files contain game imagery. Keep them out of diagnostic bundles. To clear the cache, close Manager and remove only the `cache/upscaled/` subdirectory. Saves are separate. Set `SHINKI_EMU_DISABLE_ASSET_CACHE=1` before launch to disable both cache tiers.

### Graphics Backend, Frame Rate Limit & Startup Crash Watchdog

Under **Settings → System**, you can also tune:

- **Game image scaling**: `Bilinear` (default), `Nearest neighbor`, or `Lanczos3`.
- **Frame rate limit**: `Unlimited` (default), `Follow display refresh rate`, `30`, `60`, or `120`.
- **Graphics Backend**: Defaults to `Automatic` (DX12 on Windows, Metal on macOS/iOS, Vulkan on Linux/Android, wgpu hardware acceleration on OpenHarmony). Manual options include `DX12`/`Vulkan` on Windows, `Vulkan`/`OpenGL` on Linux, `Vulkan` on Android, and `Software rendering` on OpenHarmony.
  - **Automatic startup crash watchdog**: If you switch graphics backends manually and Manager crashes before rendering its first frame on the next start, relaunching automatically reverts to `Automatic` and displays a recovery notice so you are never locked out.

---

## Sandboxed Luau Patches (Translations & Fixes)

Open **Patches** in the navigation bar to apply community patches through a 5-step wizard:

1. **Choose game** (with full-field search and VNDB link filtering).
2. **Choose patch**: Pick a reviewed, release-bound recipe under **Online patches**, or click **Load local patch…** to select a local `.luau` script or `.zip` bundle (uncataloged local scripts are marked **Local · not reviewed by the catalog**).
3. **Choose output mode**:
   - **New directory (default, safest)**: Choose a parent folder on desktop and Manager creates a fresh `localized-output` folder (incrementing to `-1`, `-2`, etc. if taken), leaving **your original game and original saves completely untouched**. Output paths cannot overlap the game or patch input directory. iOS creates a new child folder under the selected parent; Android exports to an app-private directory.
   - **In-place overwrite**: Stages files in `<game>/.shinki/staging/`, backs up modified or removed originals by SHA-256 into `<game>/.shinki/backup/<id>/` (with `manifest.json`), and records `<game>/.shinki/patch-result.json`. Click **Restore latest patch** anytime to roll back (never overwrites patched files you manually edited later). In-place mode strictly forbids creating or modifying `.exe` files.
4. **Verify & run**: Online patches verify original file fingerprints before writing. Any extra assets a script downloads must be declared in advance, served over HTTPS, and verified by SHA-256 before caching in `<game>/.shinki/patch/`.
5. **Load patch receipt & check core capabilities**: If the patched directory includes a pending configuration receipt (such as font paths or required core capabilities), clicking **Load configuration** on the details page validates those requirements against the selected core's real capability bits (for example, newer Musica patches require `256`/`512`, and RFVP native-script patches require `64|128`) and saves the configuration—or prompts you to update an outdated core.

Interested in writing or submitting a Luau patch? See the [Luau Patch Authoring & Sandbox API Guide](patch-authoring.md) and [Metadata & Patches](metadata.md).

---

## Data Directories & Save Management

### Manager Application Data Directory

Manager stores its database, installed cores, caches, filter models, and logs in a platform-specific data directory (on desktop, jump straight to it via **Settings → About → Open data folder**):

| Platform | Default Application Data Directory |
|---|---|
| **Windows** | `%APPDATA%\Shinkirou\ShinkiEMU\data` |
| **macOS** | `~/Library/Application Support/org.Shinkirou.ShinkiEMU` |
| **Linux** | `$XDG_DATA_HOME/shinkiemu` (defaults to `~/.local/share/shinkiemu`) |
| **Android** | App-private internal storage (e.g. `/data/user/0/org.shinkirou.shinkiemu/files`) |
| **iOS** | `$HOME/Library/Application Support/org.shinkirou.shinkiemu` |
| **OpenHarmony** | `<Ability filesDir>/ShinkiEMU` |

On desktop, set the `SHINKI_EMU_DATA_DIR` environment variable to an **absolute path** for a portable data directory (on Android, this variable does not relocate the `cores/` native library directory).

### Game Directory Layout & Save Exchange

- Everything ShinkiEMU writes inside a game directory is kept strictly under **`<game>/.shinki/`** (such as `patch/`, `staging/`, `backup/`, `patch-result.json`, and first-party core saves), leaving original game files clean.
- **Always close the running game completely before backing up or transferring saves between devices.**
- For per-core save paths and original-executable compatibility, consult each core's page:
  - First-party Musica saves (original and generic formats): [Musica Saves](cores/shinki-emu-musica.md#saves)
  - Siglus save paths and `save_root`: [Siglus Saves and Keys](cores/siglus-rs.md#saves-and-keys)
  - RFVP save paths and native-script isolation: [RFVP Save Paths and Format](cores/rfvp.md#save-paths-and-format)
  - ADV32 original `SAVEDATA` exchange: [Shinki ADV32 Save Formats](cores/shinki-emu-adv32.md#save-formats)
  - External cores (`ReMinori`, `cmvs-rs`, `ethornell-rs`, `sena-rs`, `art3m1s-core`, `impacto`, `renpy`, `kirikiroid2-web`, `krkr2`, `CrySirror`, and more) follow their upstream save rules—see [Core Concepts & Per-Core Notes](index.md#core-concepts--per-core-notes).
