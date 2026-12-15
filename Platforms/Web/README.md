# ShinkiEMU Web (experimental)

Use desktop Chrome or Edge. Install stable Rust, Git LFS, Java 17, Python 3.11+ and the Windows or Linux Rust build prerequisites. Run from the Manager checkout.

```sh
git lfs pull --include='Assets/Fonts/*.ttf'
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cargo xtask web build
cargo xtask web serve
```

Open [the preview](http://127.0.0.1:8092/), choose **Cores → Web • Experimental → Install**, then add a BGI game folder containing `system.arc` from Library. Select the game and play. Use the in-game Exit control to let queued saves finish. Closing the tab can lose uncommitted writes.

The native producer pin is e64c2b1. The Web adapter lives on the independent local ethornell-rs branch `codex/experimental-wasm` at e54c92f. Keep that checkout next to Manager or pass `--core-dir PATH` or set `BGI_REPO`. The experimental commits have not been published. A fresh clone needs the producer commits from the local branch. Set `WASM_BINDGEN` to override the CLI path. For static hosting pass `--base-url https://your.host/path/` at build time and serve the contents of `target/web` there, including the v2 folder. The default preview URL is part of the generated catalog. Use the same hostname and port. Hosting needs correct JS and WASM MIME types.

## Compatibility and trust

- Web packages use the shared core-distribution ZIP reader, a v2 manifest, target `wasm32-unknown-unknown`, platform `web-wasm32` and CoreKit ABI `shinki.emu.native.c.v3`. Native Manager packages are filtered out. The experimental feed stays separate from production. Third-party HTTPS feeds need CORS, direct same-origin assets and bindings matching the reviewed adapter. Only install cores from publishers you trust. A digest checks integrity, not authorship.
- The build reuses the pinned producer's generated bindings, input, dialogs, audio and worker loop. The browser adapter supplies local files and persists the user file callbacks. Upstream runtime code and native save bytes remain unchanged. The producer's MPL-2.0 license, modification notes and source commit are in the archive. Review source distribution and bundled licenses before publishing.
- Grant read/write access to the game folder only. The engine chooses relative write paths. Existing BGI.gdb and UserData files seed the engine user tree. Large archives remain File objects, read by slice. Browser storage holds folder handles, settings, cached core, pending writes and one previous copy per overwritten file. External changes can interrupt sync. Keep independent backups.
- Without directory handles, reselect the folder after reload. Browser-only changes and backup bytes can be exported as JSON pairs of relative name and byte array from game settings. Clearing site data removes browser-only state.
- This prototype supports BGI only. Desktop store, patching, translation, filters and native extensions are outside its Web profile. Some desktop commands in shared views are inactive.

## Shared runtime

The native and browser builds use the same Manager domain crate for search, filters, sorting, core ranking and version selection. Both consume the Manager probe, metadata, ZIP validation and Slint adapter. Browser storage, user gestures, network transport and the browser session lifecycle are still platform-specific. Existing library entries from the prototype need their folder selected again to populate detection evidence.

The Worker resolves `shinki_emu_query` from the downloaded WASM instance and passes the export to the in-instance CoreKit adapter. Pointers and function tables stay in the producer linear memory. The standard v3 API owns initialization, descriptors, probe, open, input, control, state, CPU frames, cancellation and close. Use `CoreApi.extension` with `shinki.emu.cooperative_pump` version 1 for the browser-owned clock. The adapter validates the header and calls `advance(session, monotonic_ns, displayed_identity_out, error)` once per animation frame. Unsupported extensions stop launch. The extension is experimental and local to the adapter. It changes no base layout, so the desktop ABI stays at v3.

The hot path presents directly to OffscreenCanvas. CPU snapshots request a real lease through `CoreApi.frame` and release it via `CpuFrame`. Browser audio, dialogs, renderer attachment and File objects still need the producer's browser bindings. The BGI-specific adapter delegates engine behavior to the unmodified ethornell-web library.

## Verification

With the preview running and Python Playwright available, run `python Platforms/Web/smoke.py chrome` and `python Platforms/Web/smoke.py msedge`. Each test calls the exported query with ABI versions 3 and 4, verifies the table and unsupported-version response, and uses a fresh context and browser-private scratch storage. For game testing use disposable copies, verify rendered frames, save and reopen, and compare against the native game separately.
