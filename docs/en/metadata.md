---
title: Metadata & Patches
description: How to submit game compatibility reports and Luau patch recipes, plus maintainer review, intake automation, and the v1/v2/v3 snapshot architecture.
---

# Metadata & Patches

[`Project-Shinkirou/shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata) is the single source of truth shared by the official portal and ShinkiEMU Manager, published at:

- Compatibility, patches, and presets snapshot (v1): `https://project-shinkirou.github.io/data/shinkiemu/v1/`
- Official core distribution catalog (v3): `https://project-shinkirou.github.io/data/shinkiemu/v3/`

Community contributors submit compatibility reports and Luau patches safely through structured issue forms in `shinki-metadata`.

## 1. Submitting a Game Compatibility Report

Click **Report compatibility** in the **Compatibility** tab of any game in Manager to pre-fill the form, or open the [`shinki-metadata` Game Compatibility Report form](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml) directly. For a beginner-friendly walkthrough on looking up `vID` and `rID`, see [Player Community Guide](community-guide.md#2-submit-a-game-compatibility-report-most-helpful-zero-coding).

1. **Look up VNDB IDs**: Copy the work `vID` (e.g. `v17`) from the VNDB title URL and the exact release `rID` (e.g. `r1234`) from the matching release URL. For a Japanese release played with a fan translation patch, enter the underlying Japanese release `rID` and mention the patch in the notes.
2. **Record exact versions and target**: Copy the exact Manager version (≤ 64 characters) from **Settings → About**, plus the case-sensitive core ID (for multi-engine `CrySirror`, specify the logical sub-core ID such as `crysirror-qlie`) and core version (≤ 88 characters) from **Cores**, along with platform, architecture (`x86_64` / `aarch64`), and variant (`desktop` on PC; `device` / `simulator` on mobile).
3. **Choose a status** (based strictly on observed gameplay—be conservative, never overstate):

| Status | Meaning |
|---|---|
| `perfect` | Graphics, audio, video, scripts, and save/load all work cleanly throughout (do not use for short headless runs) |
| `completable` | Played through to at least one ending with only minor glitches that do not hinder gameplay |
| `flawed` | Enters gameplay and progresses, but has clear defects (garbled text, missing glyphs, visual glitches, missing audio, crashes, etc.) |
| `boot_only` | Reaches logos, dialogs, or title menus only, or fails to progress after starting |
| `unplayable` | Fails to launch, crashes immediately, or stays permanently black with an error |

4. **Concise notes (≤ 1024 characters)**: `Notes / reproduction` is schema-bounded (`MAX_NOTES_CHARS = 1024`). Note how you identified the release, how far you tested, observed issues, special settings used, and anything left untested (such as audio or save/load).

> [!CAUTION]
> Never attach commercial game assets, script text, decryption keys, or save files. Compiling cleanly or detecting an engine does not count as a compatibility verdict.

Every report is keyed by the full 6-tuple `(vn_id, release_id, emulator, platform, architecture, variant)` and stored in `shinki-metadata` at `compatibility/entries/<vid>/<rid>/<plugin_id>/<platform>-<architecture>-<variant>.json`.

## 2. Authoring & Submitting Luau Patches

See the [Luau Patch Authoring & Sandbox API Guide](patch-authoring.md) and the repository skill [shinkiemu-patch](../../.agents/skills/shinkiemu-patch/SKILL.md) for the full `ctx.*` sandbox API and local debugging steps. Once verified locally, submit your recipe through the [`shinki-metadata` Luau Patch Submission form](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=patch.yml).

### Required Elements

- **Identity & metadata**: Stable ASCII `id`, SemVer version, `title` and `summary` (required `zh-CN` and `en`, optional `ja`), exact core IDs, source URL, license, and authorization URL where applicable.
- **Release bindings (`releases`)**: Concrete VNDB `release_id`, `vn_id`, release title, `edition`, `game_version`, and source file fingerprints (`path`, `size`, `sha256`). Manager checks every fingerprint before opening a writable transaction.
- **Explicit downloads (`downloads`)**: Every `ctx.download(url, sha256, size)` call must be declared in `downloads` with an allowed HTTPS URL, 64-character lowercase SHA-256, and byte size (1 B – 1 GiB). An empty list forbids network downloads. Redirects must stay HTTPS; files cache under `<game>/.shinki/patch/` and are re-verified before reuse.
- **Sandbox boundaries**: Scripts execute inside the shared host sandbox—no process spawning, arbitrary networking, path escapes, symlinks, or in-place EXE creation/modification. Automated checks validate fields and Luau syntax only without executing scripts or fetching external URLs.

> [!NOTE]
> Naming a license alone does not replace proof of distribution authorization; include explicit permission references for third-party translations or assets.

## 3. Maintainer Review & Snapshot Architecture

### Intake Review Flow

1. A maintainer with `write`, `maintain`, or `admin` permission reviews the issue in `Project-Shinkirou/shinki-metadata` and applies `compat:accepted` or `patch:accepted`.
2. Automated intake checks out trusted `ShinkiEMU` `main` tooling, treats the issue body purely as data, records the body SHA-256 and `updated_at`, and opens a regular PR containing the keyed source entries and `intake/<issue>.json` (without executing any script).
3. If the issue body is edited after approval, automation revokes the approval label and closes the candidate PR for fresh review.
4. A maintainer verifies keys and paths, schema validity, cross-references, distribution authorization, and the approved body before merging the intake PR. Running `intake` locally produces candidate files and `approval.json` without approving or publishing anything.

### Automated Core Release Catalog

After an independent release, review the producer and runtime records in `shinki-metadata` and verify the published entry for each target.

### Snapshot Schemas & Backwards Compatibility

- The official [core catalog](https://project-shinkirou.github.io/data/shinkiemu/v3/cores.json) uses v3. Native ZIPs still use the `shinki.emu.core_package.v2` manifest. Loading requires a matching target and CoreKit ABI v4.
- The official v3 index also lists `core-titles.json`. To rename a package or candidate, edit `engines/core-titles.json` in shinki-metadata using the package ID. Manager and the portal use the title for display only. Older snapshots can omit the file. The package runtime name remains part of installation verification.
- **Compatibility index**: `compatibility-v5.json` permits core versions up to 88 bytes while keeping Manager versions at 64 bytes. Legacy `compatibility.json` (v4) includes only records whose core version fits within 64 bytes; source entries stay unchanged.
- **Patch catalog**: `patches-v2.json` (`shinki.emu.patches.v2`) compiles `patches/entries/<id>.json` and reviewed `.luau` scripts; older Managers continue reading v1 `patches.json` and `patches/catalog.json` generated from `legacy/`.
- **Deterministic snapshot & bounds**: `index.json` records SHA-256, byte size, and the `shinki-metadata` source commit hash for every index file (≤ 8 MiB per file, ≤ 64 MiB total, ≤ 4096 files).

### Validation & Build Commands

Run from the `ShinkiEMU` root (when `--root` is omitted, `xtask` resolves `SHINKI_EMU_METADATA_DIR`, then `../shinki-metadata`, then `.work/shinki-metadata`):

```sh
cargo xtask metadata schema --out ../shinki-metadata/schema
cargo xtask metadata validate --root ../shinki-metadata
cargo xtask metadata build --root ../shinki-metadata --out .work/metadata-snapshot
cargo xtask metadata build-runtime --root ../shinki-metadata --out .work/metadata-runtime-v2
cargo xtask metadata resolve-core --root ../shinki-metadata --plugin-id rfvp --platform windows-x86_64 --abi shinki.emu.native.c.v4
cargo xtask metadata intake --kind compatibility --event event.json --out .work/compat-candidate
cargo xtask metadata intake --kind patch --event event.json --out .work/patch-candidate
```

Schemas are exported to `shinki-metadata/schema/` directly from Rust DTOs—never hand-maintain a duplicate schema. `build`, `build-runtime`, and `intake` require an output directory that does not yet exist. For external core versioning rules, see [Release & Maintainer Runbook](release-runbook.md#package-and-release).

## Install a release configuration

After syncing metadata, link the exact VNDB title and release and select the matching core. In **File patches**, choose the game. When the v3 index includes its `resources/<vid>/<rid>/<logical-core>/config.toml`, **Install configuration** shows the destination and SHA-256 for confirmation. This native action uses the synced copy offline, verifies its size, hash and TOML, and creates only `config.toml` in the selected game folder. An existing file is never replaced. Older snapshots, Web and editions without an exact match do not offer the action. The configuration files are CC0-1.0.
