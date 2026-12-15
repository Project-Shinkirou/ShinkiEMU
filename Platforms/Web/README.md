# ShinkiEMU Web (experimental)

Use desktop Chrome or Edge. Install stable Rust, Git LFS, Java 17, Python 3.11+ and the Windows or Linux Rust build prerequisites. Run from the Manager checkout.

```sh
git lfs pull --include='Assets/Fonts/*.ttf'
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cargo xtask web build --producer ../ethornell-rs/crates/shinki-emu-ethornell-rs/web/web.json
cargo xtask web serve
```

Open [the preview](http://127.0.0.1:8092/), choose **Cores → Web • Experimental → Install**, then add a BGI game folder containing `system.arc` from Library. Select the game and play. Use the in-game Exit control to let queued saves finish. Closing the tab can lose uncommitted writes.

The independent [BGI producer](https://github.com/Project-Shinkirou/ethornell-rs/tree/3650f49570689c36d76cc7baf164d44c4b62167f) and [CoreKit](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/58ad6ac36a4fbfc659af6ddcc3b83c28ed3ffcbf) use the experimental branch `codex/experimental-wasm`. Pass each producer's web.json to the packager. Omitting all producers builds an empty local feed. Add `--producer Source/Examples/shinki-emu-tilefix/web.json` for local tests only. Use a clean output directory before publishing. Set `WASM_BINDGEN` to override the CLI path. For static hosting pass `--base-url https://your.host/path/` at build time and serve the contents of `target/web` there, including the v2 folder. The default preview URL is part of the generated catalog. Use the same hostname and port. Hosting needs correct JS and WASM MIME types.

## Compatibility and trust

- Web packages use the shared core-distribution ZIP reader, a v2 manifest, target `wasm32-unknown-unknown`, platform `web-wasm32` and CoreKit ABI `shinki.emu.native.c.v4`. Native Manager packages are filtered out. The experimental feed stays separate from production. Third-party HTTPS feeds need CORS, direct same-origin assets and a CoreKit v4 producer with browser bindings. Only install cores from publishers you trust. A digest checks integrity, not authorship.
- The build reuses the pinned producer's generated bindings, input, dialogs, audio and worker loop. The browser adapter supplies local files and persists the user file callbacks. Upstream runtime code and native save bytes remain unchanged. The producer's MPL-2.0 license, modification notes and source commit are in the archive. Review source distribution and bundled licenses before publishing.
- Grant read/write access to the game folder only. The engine chooses relative write paths. Existing BGI.gdb and UserData files seed the engine user tree. Large archives remain File objects, read by slice. Browser storage holds folder handles, settings, cached core, pending writes and one previous copy per overwritten file. External changes can interrupt sync. Keep independent backups.
- Without directory handles, reselect the folder after reload. Browser-only changes and backup bytes can be exported as JSON pairs of relative name and byte array from game settings. Clearing site data removes browser-only state.
- The public experimental source currently offers BGI. Desktop store, patching, filters and native extensions are outside its Web profile. Some desktop commands in shared views are inactive.

## Shared runtime

The native and browser builds use the same Manager domain crate for search, filters, sorting, core ranking and version selection. Both consume the Manager probe, metadata, ZIP validation and Slint adapter. Browser storage, user gestures, network transport and the browser session lifecycle are still platform-specific. Existing library entries from the prototype need their folder selected again to populate detection evidence.

The Worker resolves `shinki_emu_query` from the downloaded WASM instance and passes the export to the in-instance CoreKit adapter. Pointers and function tables stay in the producer linear memory. The standard v4 API owns initialization, descriptors, probe, open, input, control, state, CPU frames, cancellation and close. Use `CoreApi.extension` with `shinki.emu.cooperative_pump` version 1 for the browser-owned clock. The adapter validates the header and calls `advance(session, monotonic_ns, displayed_identity_out, error)` once per animation frame. Unsupported extensions stop launch. The cooperative pump is defined by CoreKit v4. Autonomous native cores keep their own scheduling. V3 packages stay on disk and cannot run in this experimental build.

The hot path presents directly to OffscreenCanvas. CPU snapshots request a real lease through `CoreApi.frame` and release it via `CpuFrame`. Browser audio, dialogs, renderer attachment and File objects still need the producer's browser bindings. The BGI-specific adapter delegates engine behavior to the unmodified ethornell-web library.

## Verification

With the preview running and Python Playwright available, run `python Platforms/Web/smoke.py chrome` and `python Platforms/Web/smoke.py msedge`. Each test calls the exported query with ABI versions 3 and 4, verifies the table and unsupported-version response, and uses a fresh context and browser-private scratch storage. For game testing use disposable copies, verify rendered frames, save and reopen, and compare against the native game separately.

## Security and storage

A core is executable code, including its JavaScript adapter. The installation dialog shows the selected source. Code running at the portal origin can access same-origin browser storage and network services. Never grant a parent directory containing unrelated data. Do not enter sensitive data on an untrusted installation. The Web app needs no local daemon, proxy or game upload. The public player has no credential collection form.

## Producer migration

Build against the same CoreKit v4 revision as Manager. Implement `shinki_emu_query(4, ...)`, reject other versions with a null output and negotiate optional functionality through the versioned extension table. Replace the old nested request structures with the bounded named service list. Use `SessionPauseV1` for explicit pause. Legacy patch receipts retain their on-disk flags while producers advertise named capabilities. The desktop loader translates these extension declarations at the boundary.

A browser producer supplies a standalone cdylib built with wasm-bindgen, an adapter.js module exporting `open(module, query, host)`, and a web.json descriptor alongside it. The host provides local file reads, save callbacks, a transferable canvas, clock, input and audio. Return a session with step, input, pause, resize, pollEvent, requestClose, snapshot and free. Optional dialog callbacks handle requests raised by the engine. CPU-only examples and canvas-backed engines use the same Worker. The browser-specific bridge owns all pointers inside the module memory. Use Tilefix as a second example without distributing it in the player feed.

The experimental release does not update the official metadata repository. The portal builds the player at the exact Manager and producer commits pinned in its build inputs. To roll back, restore the previous portal pins or revert the player integration and redeploy the portal.

## C/C++ software cores

The local NP2kai experiment uses the web.json prebuilt property. Its path relative to the descriptor must contain core_bg.wasm and core.js. The adapter.js file is adjacent to web.json. Use the same package command with --producer ../NP2kai/shinki/web.json. Firmware, original game images and credentials must stay outside the package.

Caption-capable producers emit UTF-8 draft updates and final text through the worker. Drag the translucent caption panel by the grip or text. Double-click to center it at the bottom. Placement follows the current stage when resized or fullscreen. The player replaces the displayed draft on each redraw, cancels obsolete requests and translates only stable content. Configure a local JSON dictionary or an opt-in Chat Completions endpoint in game settings. The browser needs CORS support for cross-origin translation. The optional credential stays in memory for one launch.

The smoke test accepts an optional preview URL after the browser channel. Use a single-producer feed during an installation test.

## Subtitle preferences

Settings → Subtitles previews and saves mode, font, size, weight, italic, foreground color and background opacity. The shared Slint settings page uses the same preferences as the Windows caption view. The Web player loads the browser profile from local storage. Existing game-specific overrides are preserved. In game settings, enable Use global style to ignore those overrides. Original and translated text share the selected style. A custom game font is stored separately in IndexedDB. Fonts unavailable on this device fall back to a system face.
