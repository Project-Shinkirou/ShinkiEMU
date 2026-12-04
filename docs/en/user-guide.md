---
title: User Guide
description: Complete guide to ShinkiEMU Manager — library management, cores, store downloads, Luau patches, and saves.
---

# User Guide

Start with the [Quick Start](quick-start.md) if you are installing for the first time.

## Install and start

Download a Manager asset matching your platform and architecture from [ShinkiEMU Releases](https://github.com/Project-Shinkirou/ShinkiEMU/releases). Extract the complete desktop bundle into a writable location and start `shinki-emu-manager` (`.exe` on Windows). Keep its bundled dependencies, licenses and resources together. `shinki-emu-manager --help` opens desktop CLI help; starting without a subcommand opens the GUI.

Only select assets actually attached to a release. Build availability is listed in the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/). Android Manager test and public APKs both use the production certificate. iOS device and simulator outputs are distinct; a library is not an installable IPA.

On first launch, you can add a game folder and choose your network and appearance settings, or skip setup. Networking is off by default. ShinkiEMU is free and open source; download it from the official site or GitHub Releases. See **Settings → About** for licensing information.

**Settings → About → Acknowledgments** groups upstream cores, third-party components, and contributors. Each upstream core has separate project and license links. On Android, **About → Third-party licenses** opens the bundled notices and licenses in the app. Desktop still opens the notices file in the system.

On Android, **About → Share diagnostic logs** opens the system share sheet with a summary of recent diagnostic events. It does not share the original log or upload anything. Desktop still offers **Open data folder** and **Open log folder**.

## Language

Manager is available in Simplified Chinese, English and Japanese. Choose **Settings → Appearance → Language**. **Follow system** uses the operating-system language: Chinese locales select Simplified Chinese, Japanese locales select Japanese, and every other locale selects English. The choice applies immediately and is saved with the other settings. Chinese and Japanese fonts are bundled, so text displays correctly on systems without CJK fonts. Han characters use Japanese glyph forms when the UI is Japanese and Simplified Chinese forms otherwise.

Light and dark themes and accent colors are available under **Settings → Appearance**.

Game titles, descriptions and patch notes come from metadata. Manager shows the entry for the current language, falls back to English when a Japanese entry is missing, and falls back to Simplified Chinese when English is missing too.

Metadata request failures belong to the selected installation. Starting a retry clears its previous failure state while the request is pending; changing the interface language does not change whether a request failed.

## Manager updates

Manager checks for updates once in the background at startup, without blocking or opening an error dialog. **Settings → Updates → Check now** reports failures for manual checks. Manager compares version tags on the Project-Shinkirou/ShinkiEMU Releases page. Core and store-game updates have separate controls.

The prerelease channel is selectable and defaults to enabled when running a prerelease Manager. An available update shows its version, release notes and a download link for the current platform, opened in the system browser. Manager never downloads or installs itself. Ignored versions are saved locally and are not prompted again; **Later** hides the prompt for this session.

## Add games and install cores

### Scanning local games

Choose the **Add folder** icon in the library header and select the original game folder. Manager scans it in place, even offline and before you install a core. The import dialog shows progress and lets you cancel the scan. Background refreshes show progress above the list. On Android, grant access when the system folder picker asks. If a folder cannot be read, check its permissions or choose another.

Adding a library folder scans that folder. Removing one scans the remaining folders. Manager shows the saved library at startup. Refresh the library to find games added to folders you already track.

Scanning skips folders and entries it cannot read and continues with the rest. A confirmed missing local game folder disappears from the library after a scan. Manager keeps its settings and play history and shows it again when the folder is restored and rescanned. An inaccessible folder or a missing core does not remove a game.

On desktop (Windows, macOS and Linux) the header also has an **Open game disc** icon for game data discs the system has already mounted. With one disc, Manager scans it right away. With several, it lists each volume name and path and scans only the one you pick. With none, it shows a short notice. Games are scanned and started from the disc itself: nothing is copied, and Manager never ejects the tray, mounts images or runs installers. Before a launch it checks that the same disc is still inserted; after swapping discs, choose **Open game disc** again. Discs are read-only, so patches cannot be applied. Games that write into their own folder may not run from a disc, and installer-only discs need installing first as the game describes.

On Android 11 or later, the folder step in first-time setup also offers **Allow access to all files**. This opens Android's system settings and is optional.

On a touch screen, pull down from the top of the library list and release to scan again and sync metadata. To manage folders or refresh with the keyboard, use **Settings → Library folders**.

On Android 11 or later, if a compatible core needs direct file access, use **Settings → Library folders → Allow shared storage access**. Android asks whether to grant ShinkiEMU access to all files in shared storage. Folder scanning still uses the access you granted in the folder picker. A crossed-out folder icon on a game card means the core cannot read that folder directly; select the game to see the cause in its details.

Choose **Search** in the header, or press **Ctrl+F**. The list updates as you type. Select a result to open its details. Open **Filter options** to set compatibility, sort order, or layout, or to clear the search and filters together.

Install a compatible core if a game cannot start because its core is missing. Restart when prompted. If several engines or cores match, choose the one you want to use; Manager keeps your selection even if the core is temporarily missing.

The library and core list use the static catalog and validated package manifests. Native capabilities and settings remain unverified until you explicitly prepare advanced configuration, diagnose one core, or start the selected game. These actions run on the owner thread and touch only the selected implementation. Recognition is not a runtime guarantee; encrypted resources can still need a private profile. Keep keys local.

Manager can recognize ONScripter/NScripter game directories, but this release does not provide a compatible core to install or launch them.

If Manager cannot open a game library database from an incompatible version, use a version that supports it. Manager leaves the original database untouched.

Settings removed by a core update are removed from saved configuration automatically.

### Installing and updating cores

Filter by status or engine on the core management page. Open a core to view versions, capabilities, and default settings, or to install, update, or diagnose it. The catalog supplies the version, ABI, download URL, and hash. On Android, restart Manager after installing, updating, or removing a core. On desktop, restart when prompted if Manager has already read the core inventory. Changes staged before the first inventory read take effect during that read. A complete installation includes `core.json`, dependencies, optional `Resources/`, and licenses alongside the core library.

The core page lists the engine families supported on your platform, even offline. Choose an engine to filter the core list, or clear the filter to see every package, including packages whose engine is unknown. Recognition, installation, and gameplay compatibility are separate.

When Manager starts in a new process, it applies staged installations and removals before showing the core list. **Installed, not loaded** means the package is on disk but Manager has not loaded its native code. If a package is malformed or two directories declare the same core, use the directory name in the row to choose which copy to remove or inspect. Built-in cores cannot be uninstalled.

If Manager cannot read the core directory, the game library still opens and the notice shows the cause. Restore the directory or its permissions. Restart Manager if core preparation had already failed.

On Android, install Impacto for your device’s ABI (release sequence 4 or later) before launching a recognized MAGES. game. **Install from file** accepts a compatible core ZIP without a catalog entry. Manager checks the package manifest and file hashes; downloads also verify the official catalog’s archive hash, size and identity. A local core runs native code, so use ZIPs from sources you trust. `no-core-download` disables only online downloads. iOS and OpenHarmony use their bundled cores.

## Store downloads

Choose **Download** in the library header. When several providers are compiled in, select a store first. The login options come from that provider: Steam offers QR, account/password with Steam Guard, and desktop client import; DLsite and DMM/FANZA sign in on their own pages inside Manager. Cookies and refresh tokens are stored only in the platform secret store, never in installation records or logs. Logging out removes that provider’s stored login.

**Web sign-in (DLsite, DMM/FANZA):** choose **Open sign-in page**. Manager shows the store’s official sign-in page in the system web view — WebView2 on Windows, WKWebView on macOS and iOS, a WebKitGTK window on Linux, and Android’s WebView over the app. Sign in there, including any CAPTCHA or two-step verification. Once the store reaches its signed-in page with the account session, Manager reads that store’s cookies (HttpOnly ones included) directly from the web view, closes it and finishes the login; there is nothing to copy or paste. The web view starts with an empty private cookie store and keeps nothing after it closes; only the provider’s login is saved, in the platform secret store. **Cancel**, closing the window, Android’s back gesture or leaving the Store page abandons the sign-in. Windows needs the Microsoft Edge WebView2 Runtime (included with Windows 11) and Linux needs WebKitGTK 4.1 (`libwebkit2gtk-4.1`).

### Steam

**Steam sign-in:** Sign in with an account and password, a Steam Guard email/mobile code or mobile confirmation, or scan the locally rendered QR code with Steam's mobile app. Desktop platforms can also import a cached Steam client login; mobile platforms use password or QR login. Passwords are never persisted. Refresh tokens live in the platform secret store: Windows Credential Manager, Linux secret service, Apple Keychain (macOS/iOS), or AndroidKeyStore-backed encrypted app storage. Sign out removes the saved login.

**QR login** requests a fresh Steam challenge without an account name or password. The code appears once Steam responds; approve it in the mobile app to finish signing in. Cancel stops the pending request without completing login.

Search your owned games, select a game, choose depots and a branch, then select a writable library folder. Windows depots are selected by default even on mobile; choose language depots separately. A downloaded game is scanned with the same native-free recognizer. Only a recognized directory enters the game library; downloading it does not establish runtime compatibility.

**Check updates** compares installed depot manifests with Steam. Download again to apply a delta update; **Verify and repair** checks and repairs installed files. Cancellation preserves the interrupted-install marker and waits for outstanding writes; retrying resumes verified local chunks. Keep each game's `.DepotDownloader` directory: it records installed manifests and the metadata needed for delta reuse.

Only PC downloads owned by the signed-in account are eligible. Play-only, streaming and browser titles show why they cannot be downloaded. DRM, launch tokens and licence checks remain the store’s responsibility. Branch/depot controls and verification appear only when supported by the selected provider. New installs live below `<library folder>/.shinki/store/<provider>/installs/`; staging and caches live below `<Manager data root>/.shinki/store/<provider>/`. Existing Steam installation records and secret-store references are migrated once without moving games.

When the store cannot determine the installed version, Manager shows **Update status unavailable** as a neutral status and hides update actions. Refreshing the library asks the provider again. Some downloads are archives or installers: after completion, **Downloaded archives need manual extraction or installer run** appears with **Open folder**. Extract or run the official installer yourself, then add the playable game directory to Manager; Manager does not bypass installers or DRM.


### DLsite downloads

DLsite sign-in uses the web sign-in above, starting at DLsite Play’s login page; it completes once DLsite returns to Play with the `__DLsite_SID` account session. The provider stores the session only in the platform secret store. It lists owned works from DLsite Play and retrieves original PC files only when DLsite exposes an authenticated PC download plan; Play-optimized reader/media files are not installed as games. ZIP files are extracted with path-safety checks. RAR and self-extracting installer parts are kept unchanged and require manual extraction or installation; Manager never runs downloaded executables. DLsite does not provide a reliable installed-build identifier through the researched endpoints, so update state is reported as unknown.

For a DLsite title that cannot resolve a download plan, see the [redacted diagnostics instructions](troubleshooting.md#diagnosing-a-dlsite-title-that-cannot-resolve-a-download-plan).

DMM GAMES / FANZA supports sign-in; its Manager provider does not currently download games.

## Compatibility and metadata

The default metadata source is:

`https://project-shinkirou.github.io/data/shinkiemu/v1/`

Settings controls network permission and manual synchronization. A rejected or damaged snapshot does not replace a valid cached snapshot. Match your VNDB release rID, core, platform, architecture and variant (desktop/device/simulator) when reading a report. A result on another platform or architecture is not your result. Submit reproducible observations through the [`shinki-metadata` issue forms](https://github.com/Project-Shinkirou/shinki-metadata/issues/new/choose).

Open **Game settings → Metadata** to enter a VNDB vID such as `v4`, or search by title and link the work. Manager uses NextMoe to find matching NextMoe and Bangumi entries. In **Release**, select the version for this installed copy. **Manage releases…** in the game's **Compatibility** tab opens the same page. Each copy keeps its own release selection across refreshes and restarts.

## Picture filters

Open **Filters** in the Manager or **Screen filter** from the in-game menu. Use **Add filter** to append a stage, then select it to edit its parameters or use the arrow and bin buttons to move or remove it. Filters run in the displayed order. **Replace chain** applies a single preset in place of the entire chain; **Original** clears it.

**Add filter → Load HLSL effect…** imports a Magpie format-4 effect as a new stage. HLSL effects require DXC. On platforms without GPU filter support, or when DXC is missing for an HLSL-based stage, the catalog shows why the option is unavailable.

## Patches

Choose a reviewed Luau patch from **Online patches**, or use **Load local patch…** for a `.luau` script or ZIP. Local scripts without catalog binding are marked unreviewed. Catalog patches match a concrete release and verify file fingerprints before writing. Scripts run only when explicitly selected; permitted script downloads use HTTPS and verify declared size and SHA256 before caching under `<game>/.shinki/patch/`. Online entries allow only their declared downloads.

### Output modes and restore

The patch page defaults to **New directory**, which keeps the source game unchanged and does not copy saves. **In-place overwrite** writes to a staging directory, backs up changed/removed originals under `<game>/.shinki/backup/<id>/`, and records hashes in `manifest.json`. **Restore latest patch** refuses to overwrite patched files you have edited. The in-place receipt is `<game>/.shinki/patch-result.json`. Resource patches cannot create or modify EXE files. See [patch contributions](metadata.md).

On Windows, the output, staging and backup directories inherit their parent directories' permissions. Use a trusted output parent and a trusted game directory for in-place patching. Staging does not protect against other writers with access to those directories.

In **New directory** mode on Windows, macOS and Linux, **Choose output** opens a folder picker. Choose the parent location, or create a folder there using the system's folder controls. Manager displays the full proposed output path below that location: `localized-output`, or `localized-output-1`, `localized-output-2`, etc. if a name is already occupied. Check this path before starting. Selection never creates the conversion directory; only a successful conversion publishes it. Cancelling the picker leaves the previous selection unchanged. Existing files and directories are never overwritten, including anything created at the proposed path after selection. Output cannot overlap the game or patch input. **In-place overwrite** does not use the output selection. On iOS the selected parent receives a new `localized-output` child; Android uses a new app-private export directory.

Windows mapped input folders, including read-only Sandbox shares, use their native handle-derived file IDs for overlap checks. Filesystems without the extended `FileIdInfo` query use `GetFileInformationByHandle` identities; errors other than unsupported-query still stop conversion. The patch wizard displays ordinary Windows paths when the verbatim prefix is unnecessary; stored game identities and handle-based containment checks remain unchanged.

### Core capability checks

New Musica patches require Musica core beta.5 or later; Yorino requires capability bits 256 and 512. RFVP native-script patches require isolated script saves and configured-font priority. Import preserves receipt settings without loading cores. Explicit advanced configuration and launch validate those settings and capabilities against the selected native descriptor. A failure leaves the library entry and receipt intact and explains the required correction or core update; a version label alone is insufficient. Older Managers continue reading the retained v1 patch catalog and legacy scripts.

A converted game's advanced configuration remains unprepared while its receipt is pending, even if the core is already loaded for another entry. **Load configuration** validates and saves that game's receipt against the selected core. Success consumes the pending settings once; failure preserves both the previous settings and the receipt for retry.

## Data and saves

ShinkiEMU uses a new per-platform application data directory. Open its location from Settings; desktop deployments can set `SHINKI_EMU_DATA_DIR` to an absolute path. Android uses the application's private data directory. Pre-rename application databases, caches and product-owned saves are not imported. Existing game installations and original commercial saves remain untouched by that cutover.

See [Musica saves](cores/shinki-emu-musica.md#saves) for original-format layouts, generic game-local saves and old beta data. External cores keep their upstream save rules. ReMinori’s save directory is separate. Close the game before backing up or exchanging files.
