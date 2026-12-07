---
name: shinkiemu-compat-batch
description: >-
  Batch-test local visual novel game libraries for ShinkiEMU compatibility using
  headless null-audio execution, fast-forward input replay, and multimodal
  visual inspection, automatically identifying each game's exact VNDB vID and
  release rID from folder names, timestamps, documentation, and file signatures,
  then submitting structured compatibility issues with screenshots directly to
  Project-Shinkirou/shinki-metadata. Use whenever the user asks to batch test
  game compatibility, 批量测试兼容性, identify VNDB release editions for local
  games, or submit compatibility reports/issues to shinki-metadata.
---

# ShinkiEMU Batch Compatibility Testing & Metadata Issue Submission

Use this skill to scan a local game library (for example `E:\Games`), identify
each visual novel's exact VNDB work (`vID`) and release edition (`rID`) by
reasoning over local evidence, execute automated headless compatibility checks
with null audio and fast-forward progression, visually inspect captured frames,
assign a conservative status grade, and submit formatted compatibility issues
with screenshots directly to `Project-Shinkirou/shinki-metadata`.

This workflow is **AI-reasoning-driven**: do not build rigid hardcoded matching
logic; instead, inspect the real files, timestamps, documentation, and VNDB API
records for each title and make evidence-backed decisions.

---

## Core Safety & Honesty Invariants

1. **Never modify original game directories or user saves.** Always keep
   `--output`, replay JSON files, downloaded core ZIPs, and temporary artifacts
   strictly outside the game library (for example under
   `ShinkiEMU/.work/compat-batch/`). `shinki-emu-manager headless` copies the
   source game into an isolated temp directory before launching the core.
2. **Never leak protected or commercial data in issues.** Never attach or paste
   decryption keys, game text dumps, save files, or commercial game archives.
   Only attach representative, **SFW / non-sensitive** captured screenshots
   (company splash, title menu, clean dialogue/UI frame, or error dialog).
3. **Grade conservatively across the entire pipeline.** Never inflate a status
   beyond what was actually observed in captured screenshots and exit logs.
   Always state explicitly what was *not* verified (for example audible audio
   under `nullaudiodevice`, save/load persistence, or completion to an ending).
4. **Never guess an uncertain VNDB `rID`.** If evidence is insufficient to
   distinguish between multiple plausible releases, inspect deeper or skip
   submission and flag the title for human confirmation.

---

## Step 1: Inventory the Game Library & Filter Non-VN Titles

1. List top-level directories in the target library (read-only). Also check for
   nested edition subfolders or launcher wrappers—for example Key / VisualArt's
   SiglusEngine releases often place `Start.exe` + `Start.ini` at the top level
   and the real engine root (`SiglusEngine.exe`, `Scene.pck`, `Gameexe.dat`)
   under `StartData/GameData/`. Pass that inner engine data folder to
   `--game-dir` when running headless, and note the subfolder in `Notes`.
2. Skip non-visual-novel games cleanly (for example 3D shooters, Unreal/Unity
   action demos, standalone tools) and note the skip reason in your batch log.
3. For each candidate visual novel directory, note its engine clues by checking
   top-level and shallow child files (`Get-ChildItem -Depth 2` / `find -maxdepth 2`):
   - **KiriKiri**: `*.xp3`, `krkr*.exe`, `data.xp3`, `patch*.xp3`
   - **SiglusEngine / RealLive / AVG32**: `SiglusEngine.exe`, `Scene.pck`,
     `Gameexe.dat`, `Seen.txt`, `*.g00`, `*.nwa`, `*.ovk`
   - **FVP (RFVP)**: `*.hcb`, `*.bin` (graph/voice/bgm packs)
   - **Artemis**: `*.pfs`, `root.pfs`
   - **Ethornell / BGI**: `BGI.exe`, `BGI.gdb`, `*.arc` (`sysgrp.arc`, `data*.arc`), `bhvc.arc`
   - **QLIE**: `GameData/*.pack`, `bup.pack`, `*.b`, `key.fkey`, `Silvana*`
   - **Musica (minori)**: `*.paz`, `*.sc`, `*.ef`, `*.acr`
   - **CMVS / CVNS**: `*.cpz`, `data/pack/*.cpz`, `cmvs*.exe`
   - **SoftPAL**: `*.pac`, `SCRIPT.SRC`, `TEXT.DAT`, `PAL.dll`
   - **Lucifen**: `*.lpk`, `*.elg`, `*.sob`
   - **CatSystem2**: `*.int`, `cs2*.exe`, `scene.int`
   - **Majiro / Malie / WillPlus / System4 / ExHibit / NScripter / ADV32**:
     `*.arc` + `Majiro`, `*.lib` (`Malie`), `Rio.arc`/`Chip.arc`, `*.ain`,
     `*.gyu`, `nscript.dat`/`arc.nsa`, `*.pck`/`AdvHD`/`CIRCUS` (`D.C.*`)
   - **Ren'Py**: `game/*.rpa`, `renpy/`, `*.rpy`/`*.rpyc`
   - **MAGES. (Impacto)**: `*.mpk`, `*.cpk`, `script.cls`
   - **Unity VN**: `*_Data/Managed/`, `UnityPlayer.dll` (only if the title is a VN)

---

## Step 2: Identify Exact Game Edition (VNDB `vID` & `rID`)

For every candidate VN directory, gather **all four signal families** before
deciding the work and release edition:

### A. Four Local Evidence Signals

1. **Folder & Executable Names**
   - Extract the base title (Japanese, Chinese, or English) plus any edition
     markers: `HD`, `15th`, `Remake`, `Full Voice`, `Plus Harmony`, `FD`,
     `2.1`, `体験版` / `Trial` / `Demo`, `Steam`, `DLsite`, `廉価版`, `复刻版`,
     `汉化版`, `官中`, `All Ages` / `全年龄`.
2. **Modification & Compile Timestamps**
   - Inspect `LastWriteTime` of the primary `.exe` and major data/script
     archives (`*.hcb`, `*.xp3`, `*.pck`, `*.arc`, `*.pack`, `*.cpz`, `*.pfs`,
     `*.paz`).
   - When file mtimes were flattened by extraction/copying, read the PE COFF
     `TimeDateStamp` header from the main `.exe` (bytes at `PE_offset + 8`,
     little-endian Unix epoch) — it reliably pinpoints the original build date
     of the executable even after zip extraction.
3. **Documentation, Readmes & Config Files**
   - Inspect `readme*.txt`, `manual*`, `changelog*`, `*.ini`, `*.cfg`,
     `汉化说明*`, `说明*`, `steam_appid.txt`, `*.url`, or version strings inside
     PE `VersionInfo` (`FileVersion`, `ProductVersion`, `ProductName`,
     `CompanyName`).
   - Read text files trying UTF-8, Shift-JIS (`cp932`), and GBK (`cp936`) so
     Japanese and Chinese notes stay legible.
4. **Structural & Binary Signatures**
   - Note whether voice packs, HD assets, DVD check modules, Steam DLLs
     (`steam_api*.dll`), DLsite IDs (`RJ*`/`VJ*`), or fan-translation overlays
     (extra Chinese `.dll` hooks, `patch*.xp3`, Silvana/FilePack overlays,
     modified `*.hcb`/`Scene.pck`) are present.

### B. VNDB API Cross-Verification

Query the public VNDB Kana API (`https://api.vndb.org/kana/`) directly:

1. **Find Work (`vID`)**:
   - `POST https://api.vndb.org/kana/vn`
   - Body:
     ```json
     {
       "filters": ["search", "=", "<title>"],
       "fields": "id,title,alttitle,titles.title,titles.lang,released",
       "results": 10
     }
     ```
2. **Fetch All Releases (`rID`) for that `vID`**:
   - `POST https://api.vndb.org/kana/release`
   - Body (note the 3-element inner predicate `["id", "=", "<vID>"]` and
     `vns.id,vns.rtype` instead of top-level `rtype`):
     ```json
     {
       "filters": ["vn", "=", ["id", "=", "<vID>"]],
       "fields": "id,title,alttitle,released,languages.lang,platforms,media.medium,minage,patch,official,vns.id,vns.rtype,engine,extlinks.url,extlinks.name",
       "results": 100
     }
     ```
   - Paginate (`"more": true`, `"page": 2`, …) if the work has >100 releases.

### C. Release Matching Principles

- **Filter to matching platform & release type first**: usually `"win"` in
  `platforms`, and `"trial"` vs `"complete"` (`rtype`) matching whether the
  local copy is a trial/demo or full release.
- **Converge across signals**: match release year/date against PE compile
  timestamp and archive mtimes; match edition keywords (`HD`, `15th`, `Full
  Voice`, `Steam`, `DLsite`, `DVD`, `All Ages`) against `title`/`alttitle`,
  `media`, `minage`, and `extlinks`.
- **Official localization vs fan-translated copy**:
  - If the copy is an **official** Chinese/English/Steam/DLsite release
    (matching official Steam AppID, official publisher files, or official
    release date), select that official `rID`.
  - If the copy is an original Japanese release with an **unofficial fan
    translation patch** applied, select the underlying base Japanese edition's
    `rID` (matching its base `.exe`/archive signatures & date) and explicitly
    mention the fan translation patch in `Notes / reproduction`. Do *not*
    confuse a fan-patched JP release with a different official localized SKU.
- **Bundles vs individual works**: match the exact single-work or bundle `rID`
  that corresponds to the files on disk, and clarify if ambiguous (e.g.
  `"This report is for the original game, not the Complete Story bundle."`).
- **Confidence threshold**:
  - **High confidence**: multiple independent signals point to one `rID` →
    proceed automatically and record the version rationale briefly.
  - **Low confidence / tie**: multiple `rID`s fit equally well with no
    distinguishing signal → do *not* guess; list the candidates and skip
    submitting until confirmed.

---

## Step 3: Resolve Manager, Cores, Exact Versions & Deduplication

### A. Manager Executable & Version

- Locate the local `shinki-emu-manager` executable (for example
  `target/release/shinki-emu-manager.exe` or an installed release binary) or
  console-subsystem `shinki-emu-headless`.
- Obtain the exact `Manager version` via `<manager> --version` and strip the
  binary name prefix (for example `shinki-emu-manager 0.1.2` → `0.1.2`; must be
  ≤ 64 characters).
  - **Windows GUI-subsystem note**: `shinki-emu-manager.exe` is compiled with
    `windows_subsystem = "windows"`, so bare `& shinki-emu-manager.exe --version`
    in PowerShell prints nothing unless stdout is piped (`| Out-String`) or
    redirected (`Start-Process ... -Wait -RedirectStandardOutput`). Prefer
    piping/redirecting stdout or using `shinki-emu-headless.exe`.

### B. Core Selection & Download Priority

1. **Check locally installed cores first**:
   - **Windows**: `%APPDATA%\RoukakuEngine\ShinkiEMU\data\cores\`
   - **macOS**: `~/Library/Application Support/dev.RoukakuEngine.ShinkiEMU/cores/`
   - **Linux**: `${XDG_DATA_HOME:-~/.local/share}/shinkiemu/cores/`
   - Inspect each installed folder's `core.json` for `plugin_id`, `version`,
     `library`, and (for multi-engine packages like `CrySirror`)
     `runtime.implementations[]`.
2. **If a required core is missing (or older than the official catalog)**:
   - Check the official catalog for the host platform (e.g. `windows-x86_64`):
     - Live `https://project-shinkirou.github.io/data/shinkiemu/v1/cores-v3.json`
       (fallback `cores-v2.json`), whose top-level array field is **`entries`**
       (each item has `plugin_id`, `platform`, `version`, `release_tag`, `url`,
       `sha256`, `identity.release_sequence`), or
     - Local `../shinki-metadata/engines/cores/<plugin_id>/<platform>/*.json`
       (note: a local `../shinki-metadata` clone can lag behind the live catalog
       or locally installed cores—prefer the fresher source).
   - Pick the latest release entry (highest `identity.release_sequence` or
     SemVer), download its `url` ZIP into `.work/compat-batch/cores/`, and
     verify its `sha256` before using it.
3. **Core ID & Exact Version Rules**:
   - **Single-engine cores** (`rfvp`, `siglus_rs`, `art3m1s-core`,
     `shinki.emu.musica`, `sena-rs`, `kirikiroid2-web`, `ethornell-rs`,
     `shinki.emu.adv32`, `shinki.emu.lucifen`, `shinki.emu.cmvs`, `cmvs-rs`,
     `ReMinori`, `impacto`, `renpy`, `krkr2`, `whitealbum2-Android`):
     - `### Core`: exact `plugin_id` (case-sensitive).
     - `### Core version`: exact `version` string from `core.json` / catalog
       JSON (for example `0.1.0-beta.6` or `tag-0-7-0-<64-hex>` or
       `branch-main-<64-hex>`, ≤ 88 characters).
   - **Multi-engine cores (`CrySirror`)**:
     - `### Core`: exact **logical core ID** from `core.json`
       `runtime.implementations` / `build/cores.toml` (for example
       `crysirror-qlie`, `crysirror-ethornell`, `crysirror-siglus`,
       `crysirror-krkr`, `crysirror-cmvs`, `crysirror-fvp`, `crysirror-musica`,
       `crysirror-adv32`, `crysirror-softpal`, `crysirror-catsystem2`,
       `crysirror-reallive`, `crysirror-renpy`, `crysirror-unity`, etc.).
     - `### Core version`: exact `version` string from `CrySirror`'s
       `core.json` / catalog JSON.
   - Check `build/cores.toml` if unsure which cores support a detected engine
     family. When both a dedicated core and `CrySirror` support a title, test
     the preferred/target core(s) and keep each core's report separate.

### C. Deduplication Before Testing / Submitting

- Check existing accepted entries in
  `../shinki-metadata/compatibility/entries/<vID>/<rID>/<core>/` and open or
  recent issues via:
  ```powershell
  gh issue list -R Project-Shinkirou/shinki-metadata --state all --search "<rID>" --json number,title,state
  ```
- Skip if an identical `(vID, rID, core, core_version, platform, architecture,
  variant)` report already exists (unless re-testing a newer core/Manager
  version or higher progression depth).

---

## Step 4: Headless Null-Audio Run, Fast-Forward Progression & Visual Audit

Use `shinki-emu-manager headless` (see [Headless guide](../../../docs/en/headless.md)):

```powershell
shinki-emu-manager headless `
  --core <core-dir-or-zip> `
  --game-dir <source-game-dir> `
  --audio-device nullaudiodevice `
  --duration-ms 30000 `
  --capture-ms 5000,15000,30000 `
  --output <artifact-out-dir>
```

> **Windows PowerShell quoting note**: Invoke directly via `& $manager headless --game-dir $dir ...` (not `Start-Process -ArgumentList @(...)`, which does not auto-quote elements containing spaces or CJK characters like `Summer Pockets Sunnyside Stories 体験版`). When a game uses a launcher wrapper (`StartData/GameData/`), pass that inner engine folder to `--game-dir`.

### A. Null-Audio & Core Configuration Handling

- Always pass `--audio-device nullaudiodevice` first.
- If the core exits `1` with `core does not support the requested headless
  audio device`, record that explicitly; you may retry once without
  `--audio-device` if a host audio device is present and note it in `Notes`.
- For **CrySirror** timed fast-forward, pass a `--configuration` JSON file:
  ```json
  [{"id":"headless_steps_per_frame","value":{"Integer":4}}]
  ```
  (Values up to `8` run consecutive 60 Hz simulation steps per rendered frame
  when paired with `--audio-device nullaudiodevice`.)
- Keep default core configuration whenever possible. If a game requires a
  specific declared option (for example QLIE `skip_disc_check`, `font_locale`,
  `mixed_resource_names`, or Musica `profile_path`), document that exact
  setting in `Notes / reproduction`.

### B. Two-Phase Progression (Boot → Fast-Forward Gameplay)

1. **Phase 1 — Boot & Title Probe**
   - Run with `--duration-ms 30000` (or `45000` for slow splash/video intros)
     and `--capture-ms 5000,15000,30000`, optionally with a lightweight click /
     `Enter` replay script to dismiss splash logos or startup mode dialogs.
   - Check exit status, `run.json` or `failure.json`, and visually inspect the
     captured `.png` frames using `read_file`.
2. **Phase 2 — Scripted Start & Fast-Forward Progression**
   - If Phase 1 reaches a title menu, inspect the title screenshot to locate
     the **Start / New Game / はじめから / 开始游戏** button in normalized
     `0..65535` coordinates:
     - `x = round(pixel_x / image_width * 65535)`
     - `y = round(pixel_y / image_height * 65535)`
   - Author a temporary `roukaku.user_input_sequence.v1` replay JSON (stored
     in `.work/compat-batch/`, never in the game folder) that:
     1. Waits past boot (`advance_ticks`), captures a `title` checkpoint.
     2. Moves and clicks Start (`pointer_move` + `pointer_button` pressed/released),
        waits for transition, captures `after-start`.
     3. Drives fast-forward progression using repeated `Enter` / primary clicks
        and/or holding `ControlLeft` (`pressed` → `advance_ticks` → `released`),
        capturing multiple spaced checkpoints (`dialogue-1`, `dialogue-2`,
        `ff-end`).
   - Example replay sequence:
     ```json
     [
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":1,"tick":0,"event":{"type":"advance_ticks","count":360}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":2,"tick":360,"event":{"type":"checkpoint","id":"title"}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":3,"tick":370,"event":{"type":"pointer_move","x":32768,"y":42000}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":4,"tick":370,"event":{"type":"pointer_button","button":"primary","state":"pressed"}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":5,"tick":375,"event":{"type":"pointer_button","button":"primary","state":"released"}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":6,"tick":540,"event":{"type":"checkpoint","id":"after-start"}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":7,"tick":550,"event":{"type":"keyboard","physical_key":"ControlLeft","logical_key":"Control","state":"pressed","repeat":false}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":8,"tick":730,"event":{"type":"checkpoint","id":"dialogue-1"}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":9,"tick":910,"event":{"type":"keyboard","physical_key":"ControlLeft","logical_key":"Control","state":"released","repeat":false}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":10,"tick":920,"event":{"type":"checkpoint","id":"ff-end"}}
     ]
     ```
   - Sequence numbers must strictly increase, ticks must never decrease, and
     `session` stays `"game"`.

### C. Multimodal Visual Screenshot Inspection

Inspect the captured `.png` files directly with `read_file` and compare
`pixel_hash` values in their `.json` sidecars:

- **Progression check**: confirm `after-start`, `dialogue-1`, and `ff-end`
  actually transition away from the title screen and advance through distinct
  visual frames (different `pixel_hash` and visible text/scene changes).
- **Rendering & text audit**: check for black/blank frames, frozen frames,
  missing/tofu CJK glyphs (`□□□`), mojibake encoding errors, corrupted sprites
  or backgrounds, clipped UI/textboxes, or in-game error/disc-check popups.

---

## Step 5: Conservative Compatibility Status Grading

Assign `Status` strictly from observed evidence—when in doubt between two
adjacent grades, **always pick the more conservative grade**:

| Status | When to assign under this automated headless workflow |
|---|---|
| `unplayable` | Core probe/open fails, crashes, exits non-zero, times out with no valid frame, or stays stuck on a permanent black/error screen. |
| `boot_only` | Reaches splash, startup dialog, or title menu, **or** clicking Start fails to enter gameplay / freezes before dialogue advances, **or** only boot/title was verified. |
| `flawed` | Enters gameplay and advances through dialogue/scenes, **but** shows clear visual, text/encoding, input, or stability bugs (tofu glyphs, mojibake, broken CG/UI, or crash during fast-forward). |
| `completable` | Enters gameplay cleanly and advances across multiple scenes/dialogue lines under fast-forward with clean rendering, legible text, and zero observed errors. *(Only assign when Phase 2 clearly succeeded with multi-scene visual evidence; still explicitly note unverified audio, saves, and full playthrough.)* |
| `perfect` | **Do not assign from a short automated headless run.** Reserve `perfect` for verified video, real audio, scripts, and save/load across full gameplay. |

---

## Step 6: Submit Directly to `Project-Shinkirou/shinki-metadata` with Screenshots

Do **not** gate submission on running `xtask metadata intake` locally—submit
directly using the exact `compatibility.yml` form headings so maintainers can
review and apply `compat:accepted` cleanly.

### A. Issue Title Convention

```text
[Compatibility] <Work Title> (<rID>) — <core-id> <short-tag-or-version> / <Platform> <Arch>
```

Example:
`[Compatibility] H2O -FOOTPRINTS IN THE SAND- (r1006) — crysirror-ethornell 0.2.0-shinki-4 / Windows x64`

### B. Issue Body Template (Exact Form Headings)

Keep `### Notes / reproduction` **strictly ≤ 1024 characters** (the metadata
schema enforces `MAX_NOTES_CHARS = 1024`).

```markdown
### VNDB vID

<vID>

### VNDB rID

<rID>

### Core

<exact-core-or-logical-core-id>

### Core version

<exact-catalog-or-core-json-version>

### Manager version

<exact-manager-version>

### Platform

<windows|linux|macos|android|ios|ohos>

### Architecture

<x86_64|aarch64>

### Variant

<desktop|device|simulator>

### Status

<unplayable|boot_only|flawed|completable>

### Notes / reproduction

<2-4 concise sentences: edition identification evidence, observed boot and fast-forward progression results, any visual/text anomalies, test environment (Manager version, headless, --audio-device nullaudiodevice, OS/GPU, isolated game copy), core package SHA-256 or release link, and explicit note of unverified items (audible output, saves/loading, full playthrough).>
```

### C. Attaching Screenshots

Attach 1–3 representative, **SFW / non-sensitive** screenshots (for example
title screen + dialogue progression frame, or failure/glitch frame). Choose the
cleanest method available in your session:

1. **CLI-first (GitHub Gist raw HTTPS URLs — works everywhere `gh` + `git` are authenticated)**:
   - Create a public GitHub Gist (`gh gist create --public -d "ShinkiEMU compatibility screenshots (<rID>)"`) or reuse one batch Gist per run, clone it into a temp dir, add the selected `.png` screenshots, commit, and push.
   - **Non-interactive push auth note**: Plain `git push` to `gist.github.com` can hang waiting for interactive credentials even when `gh` is logged in. Always set `GIT_TERMINAL_PROMPT=0` and pass an ephemeral in-memory `http.extraheader` derived from `gh auth token` with `git -c credential.helper=` (never print the token or persist it into `.git/config`):
     ```powershell
     $env:GIT_TERMINAL_PROMPT = '0'
     $b64 = [Convert]::ToBase64String([Text.Encoding]::ASCII.GetBytes("x-access-token:$(gh auth token)"))
     git -C $gistDir -c credential.helper= -c "http.https://gist.github.com/.extraheader=AUTHORIZATION: basic $b64" push origin HEAD
     ```
   - Build pinned raw URLs from the pushed commit SHA and verify they return HTTP `200`:
     `https://gist.githubusercontent.com/<user>/<gist-id>/raw/<commit-sha>/<filename>.png`
   - Post the screenshots as a **follow-up comment** on the newly created issue (`gh issue comment <number> -R Project-Shinkirou/shinki-metadata --body-file <comment.md>`) using standard Markdown `![Title screen](https://...)` so the images render natively in GitHub without bloating `### Notes / reproduction` past 1024 characters or triggering approval invalidation on body edits.
2. **Browser UI upload (when an authenticated GitHub browser tab is available)**:
   - Drag/upload the PNGs into a follow-up comment (or directly into the issue) so GitHub hosts them under `user-attachments/assets/...`.
3. **Never** embed `data:image/png;base64,...` URIs (GitHub strips them) and
   **never** commit screenshots into the `ShinkiEMU` or `shinki-metadata`
   repositories.

### D. Submit Command

Write `<path-to-body.md>` and `<comment.md>` as **UTF-8 without BOM** (in
PowerShell: `[IO.File]::WriteAllText($path, $text, [Text.UTF8Encoding]::new($false))`
or `Set-Content -Encoding utf8NoBOM`) so CJK titles and `### ` headings stay
clean without BOM artifacts.

```powershell
gh issue create -R Project-Shinkirou/shinki-metadata `
  --title "<title>" `
  --body-file <path-to-body.md>
```

Do not apply `compat:accepted` unless explicitly instructed by a maintainer.

---

## Step 7: Batch Summary Output

After completing the batch (or test subset), report a concise summary table to
the user covering every processed folder:

| Folder | Detected Engine / Core | Matched VNDB (`vID` / `rID`) & Confidence | Observed Progression | Status | Issue URL / Skip Reason |
|---|---|---|---|---|---|

Include any skipped non-VN directories, ambiguous releases awaiting user
confirmation, and local artifact paths for review.
