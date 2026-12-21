# ShinkiEMU Web (experimental)

See [the v4 workspace layout](../../docs/zh-cn/corekit-v4.md) before building. Use desktop Chrome or Edge. Install stable Rust, Git LFS, Java 17, Python 3.11+ and the Windows or Linux Rust build prerequisites. Run from the Manager checkout.

```sh
git lfs pull --include='Assets/Fonts/*.ttf'
rustup target add wasm32-unknown-unknown wasm32-unknown-emscripten
# First install and activate emsdk 6.0.6 and load its environment.
emcc --version
cargo install wasm-bindgen-cli --version 0.2.130 --locked
python ../NP2kai/shinki/build.py web
python ../Lucifen/web/build.py --debug
python Platforms/Web/web.py build --producer ../NP2kai/shinki/web.json --producer ../Lucifen/web/web.json
python Platforms/Web/web.py serve
```

Open [the preview](http://127.0.0.1:8092/), choose **Cores → Web • Experimental → Install**, then select a game or library folder from Library. The shared scanner defaults to five levels and stops descending at a recognized game. Settings → Library folders accepts depths 0–16. Scanning is read-only. IndexedDB remembers the selected root for refresh and an individual directory handle for each game. Launch requests write access to that game directory. Removing a root stops refresh without deleting the games or their files. A removed game stays excluded until restored or forgotten. Select the game and play. Use the in-game Exit control to let queued saves finish. Closing the tab can lose uncommitted writes.

The independent [BGI producer](https://github.com/Project-Shinkirou/ethornell-rs/tree/2baef140f5df13cf1f9fd9dbb2335e45e32efc52) and [CoreKit](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/58ad6ac36a4fbfc659af6ddcc3b83c28ed3ffcbf) use the experimental branch `codex/experimental-wasm`. Pass each producer's web.json to the packager. Omitting all producers builds an empty local feed. Add `--producer Source/Examples/shinki-emu-tilefix/web.json` for local tests only. Use a clean output directory before publishing. Set `WASM_BINDGEN` to override the CLI path. For static hosting pass `--base-url https://your.host/path/` at build time and serve the contents of `target/web` there, including the v2 folder. The default preview URL is part of the generated catalog. Use the same hostname and port. Hosting needs correct JS and WASM MIME types.

## Compatibility and trust

- Web packages use the shared core-distribution ZIP reader, a v2 manifest, target `wasm32-unknown-unknown`, platform `web-wasm32` and CoreKit ABI `shinki.emu.native.c.v4`. Native Manager packages are filtered out. The experimental feed stays separate from production. Third-party HTTPS feeds need CORS, direct same-origin assets and a CoreKit v4 producer with browser bindings. Only install cores from publishers you trust. A digest checks integrity, not authorship.
- The build reuses the pinned producer's generated bindings, input, dialogs, audio and worker loop. The browser adapter supplies local files and persists the user file callbacks. Upstream runtime code and native save bytes remain unchanged. The producer's MPL-2.0 license, modification notes and source commit are in the archive. Review source distribution and bundled licenses before publishing.
- Grant read/write access to the game folder only. The engine chooses relative write paths. Existing BGI.gdb and UserData files seed the engine user tree. Large archives remain File objects, read by slice. Browser storage holds folder handles, settings, cached core, pending writes and one previous copy per overwritten file. External changes can interrupt sync. Keep independent backups.
- Use **Read-only import** if the browser omits files from the directory listing. The browser must enumerate the full folder before returning a file list. Exit returns to the same Manager without reloading or losing the read-only grant. After a browser reload, reselect the folder. Browser-only changes and backup bytes can be exported as JSON pairs of relative name and byte array from game settings. Clearing site data removes browser-only state.
- The public experimental source currently offers BGI. For local installation, choose a Web ZIP whose SHA-256 matches a release cached from an enabled source. Browser Settings → Browser features explains the limits of static hosting. Store authentication and spawning a local translator require desktop integration. Cross-origin sources must opt into CORS. Only built-in WGSL effects are available. Format 4 HLSL requires the native DXC backend. Desktop store providers depend on privileged logins, native clients or webviews. The browser has no direct optical-disc provider or Android storage settings. Release checking uses Manager's version and release selection rules. The static application updates with the portal.

## Patch and restore

The patch page shares Manager selection, catalog filters, release matching, the Luau VM, codecs, download policy and receipt checks. The small shinki-emu-patch-model crate carries typed progress, verification and output profiles across the worker boundary. The VM is loaded as an Emscripten worker only when a job starts. Use a trusted local Luau script or a matching catalog recipe. The worker mounts browser files read-only. Catalog helpers and declared downloads require CORS, size and SHA-256 checks. Local scripts cannot fetch undeclared resources. The Web ZIP patch bundle format is not supported. The BGI package starting with `0.1.0-web.5` exposes the existing CoreKit v4 `shinki.emu.patch_transform` extension through a separate instance. Update an older installed core before running a recipe that calls it.

Choose a parent outside the input directories to create a new output folder. Unmodified copies keep their File backing until edited. Generated and modified output files must fit the worker’s memory. Opening a new output imports it into the library. Receipt settings use mappings declared by the producer and are applied at launch.

**In-place writes are interruptible.** Grant write access to the individual game directory. Before replacing originals the host writes and verifies backups and a manifest under `.shinki/backup/<run>/`. It records before and after digests and keeps a reference in IndexedDB. It then writes and verifies each file separately. Recovery refuses to overwrite files changed outside Manager. If interrupted, reopen this origin and browser profile, authorize the same game folder, select the game under Patches and choose Restore. Repeated recovery skips files already restored. Keep the backup directory and site data until recovery finishes. A lost site database removes the automatic recovery reference. Retain independent backups.

## Metadata and covers

Automatic matching is on. On import or first load of an unmatched library, the Manager sends game titles to the selected public catalog. Chinese defaults to NextMoe and other locales to VNDB. Manual searches also accept VNDB IDs. The shared resolver checks cross-provider identifiers before committing an association. Unlinking a work suppresses automatic relinking. Matching sends titles and public identifiers. It does not upload games or saves.

The shared library and selection models display cached titles, developers, descriptions, releases and history. Settings → Network controls the provider, sensitive art and catalog refresh. Compatibility requires an exact platform, architecture and variant match. Only compatible recommendations are offered. Cross-origin art from permitted hosts is displayed in browser image elements positioned by Slint. Browser caching and remote availability determine whether these images work offline. Local covers use the shared thumbnail decoder, cache, tint and grayscale rules. The browser imports cover.jpg, cover.png, cover.webp, cover.jpeg, folder.jpg and folder.png from game directories and allows a manual cover in Game settings.

## Shared runtime

The native and browser builds use the same Manager domain crate for search, filters, sorting, core ranking and version selection. Both consume the Manager probe, metadata, ZIP validation and Slint adapter. Manager Core now owns the portable session records, input mapping, render preferences and appearance. The shared domain selects compatible implementations, builds game settings and history, computes presentation sizes, applies gamepad thresholds and plans updates. SQLite and IndexedDB have separate transports. The document adapter keeps previous play totals and settings when it adds history. A session begins only after the worker reports success. The game lease protects recovery of abandoned sessions. Pending save writes compare the original, actual and intended digests before touching the granted folder.

Standard-mapping gamepads use the same bindings as desktop. Game settings can override those bindings, pick the emulator, change the presentation resolution and edit boolean options declared by the package. Changing the canvas extent does not alter the game’s logical resolution. The host owns picker gestures, File objects, permission and lock acquisition, IndexedDB transactions, Web Audio, the canvas and worker lifetime. Existing library entries from the prototype need their folder selected again to populate detection evidence.

The Worker resolves `shinki_emu_query` from the downloaded WASM instance and passes the export to the in-instance CoreKit adapter. Pointers and function tables stay in the producer linear memory. The session table owns open, input, state, cancellation and close. Diagnostics, probing, control and CPU frames are independent extensions. Use `CoreApi.extension` with `shinki.emu.cooperative_pump` version 1 for the browser-owned clock. The adapter validates the header and calls `advance(session, monotonic_ns, displayed_identity_out, error)` once per animation frame. Unsupported extensions stop launch. The cooperative pump is defined by CoreKit v4. Autonomous native cores keep their own scheduling. V3 packages stay on disk and cannot run in this experimental build.

The hot path presents directly to OffscreenCanvas. CPU snapshots request a real lease through `CoreApi.frame` and release it via `CpuFrame`. Browser audio, dialogs, renderer attachment and File objects still need the producer's browser bindings. The BGI-specific adapter delegates engine behavior to the unmodified ethornell-web library.

The desktop and Web hosts connect to the typed signal table in `shinki-emu-manager-domain/src/commands.rs`. Platform code handles windowing, filesystem grants, IndexedDB, fetch, WASM workers and the presentation surface. The document projection and persistence adapters still have browser-specific call paths. Files compiled in both builds can contain target-specific functions.

Open the shared session menu with F10 or the menu button. WebGPU uses the desktop WGSL sources for Scale2x, xBRZ 2×–4×, Lanczos3, sharp bilinear, FSR 1 and debanding. The renderer needs a WebGPU adapter. If a filter cannot run, the original presentation remains available. Hardware-specific performance varies.

## Regression checks

Run `python Platforms/Web/parity.py` to check that Web binds the shared actions through the same installers as native. The optional `--csv report.csv` lists the original 150 host callbacks. The two internal log redirects, pure callbacks and the three Web-only poster display signals are excluded. The current contract has 125 shared registrations. The 25 remaining callbacks cover stores (20), optical media (3), Android storage permission (1) and external HLSL (1). These counts describe host registration. Conditional actions can also require a producer capability or a reachable service. After a native debug build and a Web release build, add `--target target` for a physical source-input comparison. This includes inline tests and conditional code. It does not measure runtime behavior.

Run `python Platforms/Web/smoke.py chrome` or `python Platforms/Web/smoke.py msedge` against the local preview. Pass a second argument with the deployed player URL to use an isolated profile there. The fixture uses browser-private scratch storage. Native `cargo test -p shinki-emu-manager-domain --lib` also runs the same sequence of session events against SQLite and the document adapter.

## Startup screen

The splash uses the official marks and a snapshot of the portal's MirageScene. The stream reports decoded WASM bytes against the exact size of the built module. After the download, the shell waits for initialization, library restoration and the first paint. To refresh just the HTML, browser scripts and branding over an existing build, run `python Platforms/Web/web.py shell` with the original `CARGO_TARGET_DIR`.

## Verification

With the preview running and Python Playwright available, run `python Platforms/Web/smoke.py chrome` and `python Platforms/Web/smoke.py msedge`. Run `python Platforms/Web/services_smoke.py chrome` or `python Platforms/Web/services_smoke.py msedge` locally with the BGI producer for the transform, copy-on-write, interruption, recovery, vault and mock collection tests. The original smoke test calls the exported query with ABI versions 3 and 4, verifies the table and unsupported-version response, and uses a fresh context and browser-private scratch storage. For game testing use disposable copies, verify rendered frames, save and reopen, and compare against the native game separately.

## Security and storage

A core is executable code, including its JavaScript adapter. The installation dialog shows the selected source. Code running at the portal origin can access same-origin browser storage and network services. Never grant a parent directory containing unrelated data. Do not enter sensitive data on an untrusted installation. The Web app needs no local daemon, proxy or game upload. Settings accepts a Bangumi token and translation profiles. On first save, set a local password. The browser encrypts the credential document in IndexedDB using Web Crypto, PBKDF2-SHA256 with 600,000 iterations, a random 16-byte salt and AES-256-GCM with a fresh 12-byte nonce. Use the footer to unlock or lock. Decrypted credentials and the derived key stay in memory and are discarded on locking or reloading. There is no password recovery. Trust the page, installed cores and configured service endpoints before unlocking. Encryption at rest cannot isolate an unlocked session from other code on this origin.

Bangumi progress is sent only on explicit sync. Use the translation button for manual input. Automatic translation sends dialogue to the active endpoint only while enabled and unlocked and requires a producer dialogue callback. The current BGI browser binding does not emit dialogue. Cloud endpoints must allow browser requests. A local translator process cannot be started by this page.

## Producer migration

Build against the same CoreKit v4 revision as Manager. Declare the current layout in web.json as `"abi_layout":"53484b4900040002"`. Older experimental cores need rebuilding. Implement `shinki_emu_query(4, ...)`, reject other versions with a null output and negotiate optional functionality through the versioned extension table. Resolve exact named behavior, extension and host-service versions at discovery or open. Cache validated tables, never request storage. Use `SessionPauseV1` for explicit pause. Legacy patch receipts retain their on-disk flags while producers advertise named capabilities. The desktop loader translates these extension declarations at the boundary.

A browser producer supplies a standalone wasm-bindgen module or a prebuilt Emscripten module, an adapter.js module exporting `open(module, query, host)`, and a web.json descriptor alongside it. The host provides local file reads, save callbacks, a transferable canvas, clock, input and audio. Return a session with step, input, pause, resize, pollEvent, requestClose, snapshot and free. Optional dialog callbacks handle requests raised by the engine. CPU-only examples and canvas-backed engines use the same Worker. The browser-specific bridge owns all pointers inside the module memory. The prebuilt producers share the CoreKit shinki-emu-browser host. Each producer supplies its own media layout and audio source.

The experimental release does not update the official metadata repository. The portal builds the player at the exact Manager and producer commits pinned in its build inputs. To roll back, restore the previous portal pins or revert the player integration and redeploy the portal.


## Session extensions

Open **Luau** to import a local script or package, select an embedded package or install from an HTTPS catalog. The extension ID is required for catalog downloads and defaults to the filename stem for local files. Explicitly enable trusted entries. An extension can invoke the functions exposed by the active core. Enable and update take effect on the next game launch. Disable terminates its browser VM.

The game and Luau use separate Worker instances. The browser binds the producer's callback names in the isolated Luau VM and transfers JSON arguments and replies. This covers on_open and the versioned subtitle translation provider. The provider returns a map keyed by opaque string IDs. It uses a dedicated Emscripten build of Manager core. The offline patch VM is separate. See the [package and callback guide](../../docs/zh-cn/corekit-v4.md).

## Standalone Web release

The reviewed Manager tag runs the Web package job alongside native jobs.
The publisher checks the source, version, file hashes and archive receipt
before including ShinkiEMU-Manager-<tag>-web.zip and manager-web.json in
the same draft and remote digest check. Use the Web-only cut below for
independent portal promotion. Revert the reviewed portal inputs to roll back.
Preview pins use
preview-<commit> and cannot be deployed via the release downloader.

The ZIP excludes v2/. For a playable deployment, independently build the
feed with this commit's web.py and reviewed producers built against the
same CoreKit revision. Use the final base URL for package URLs. Require
a nonempty v2/cores.json, verify v2/index.json and package sizes and hashes,
and check each descriptor and actual query against layout 53484b4900040002.
Test discovery, open and rendering in the browser before promoting the
pair. Roll the feed and Manager back together. Do not reuse legacy BGI.

### Web-only cut

Once the workflow is reviewed and on main, dispatch Web Manager package on
main with source_commit equal to its full current SHA. A mismatch fails before
checkout. A successful run records the verified archive SHA in the preview job
name. The web-<commit> string is a receipt identifier only. No tag, GitHub
Release, desktop update or Pages deployment is created. Native publication
retains its full existing gates. Keep the manager-web artifact and the run ID
for a separate portal review with the complete production feed and evidence.
A branch preview cannot be promoted.
