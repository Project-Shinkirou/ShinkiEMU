---
title: Metadata & Patches
description: Submit game compatibility reports and Luau patches, and understand maintainer review and snapshot builds.
---

# Metadata & Patches

[`Project-Shinkirou/shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata) is the single source of truth shared by the official portal and ShinkiEMU Manager at `https://project-shinkirou.github.io/data/shinkiemu/v1/`. Community contributors submit compatibility reports and Luau patches through structured GitHub issue forms in `shinki-metadata`.

## 1. Submitting a Compatibility Report

Open the [Compatibility Report](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml) form in `shinki-metadata` and record your observed gameplay results:

1. **Find VNDB IDs**: Copy the work `vID` (e.g. `v17`) and exact release `rID` (e.g. `r1234`) from the VNDB URLs.
2. **Record exact versions & target**: Check Manager version (**Settings → About**), exact case-sensitive core ID and core version (**Cores**), plus OS platform, CPU architecture (`x86_64` / `aarch64`), and variant (`desktop` on PC; `device` or `simulator` on mobile).
3. **Pick a status**:

| Status | Meaning |
|---|---|
| `perfect` | Video, audio, scripts, and save/load work smoothly throughout |
| `completable` | Playable from start to finish with minor glitches |
| `flawed` | Playable in part, with major bugs affecting gameplay |
| `boot_only` | Reaches title or menus only; not playable further |
| `unplayable` | Fails to launch or crashes immediately |

> [!CAUTION]
> Never attach commercial game assets, game text, decryption keys, or saves. Successful builds or engine detection alone do not count as compatibility reports.

Each report is keyed by `(vn_id, release_id, emulator, platform, architecture, variant)` and stored in `shinki-metadata` at `compatibility/entries/<vid>/<rid>/<plugin_id>/<platform>-<architecture>-<variant>.json`.

## 2. Authoring & Submitting Luau Patches

Use the [Luau Patch Submission](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=patch.yml) form in `shinki-metadata` (see [shinkiemu-patch](../../.agents/skills/shinkiemu-patch/SKILL.md) for recipe details).

### Required Elements

- **Identity & metadata**: Stable ASCII `id`, SemVer `version`, `title` and `summary` (required `zh-CN` and `en`, optional `ja`), exact core IDs, source URL, license, and authorization link where applicable.
- **Release bindings (`releases`)**: Concrete VNDB `release_id`, `vn_id`, edition title, `edition`, `game_version`, and source file fingerprints (`path`, `size`, `sha256`). Manager verifies fingerprints before starting any writable transaction.
- **Explicit downloads (`downloads`)**: Every `ctx.download(url, sha256, size)` call must be declared with an HTTPS URL, 64-character lowercase SHA-256, and byte size (1 B – 1 GiB). Empty `downloads` forbids network downloads. Redirects must remain HTTPS; files are cached in `<game>/.shinki/patch/` and re-verified on reuse.
- **Sandbox rules**: Scripts run in the shared host sandbox — no process spawning, arbitrary networking, path escapes, symlinks, or EXE creation/modification. Submission checks validate fields and Luau syntax without executing scripts or fetching URLs.

> [!NOTE]
> Naming a license alone does not establish distribution authorization; include explicit permission references for third-party translations or assets.

## 3. Maintainer Review & Snapshot Pipeline

### Intake Review Flow

1. A maintainer with `write`, `maintain`, or `admin` permission reviews the issue in `Project-Shinkirou/shinki-metadata` and applies `compat:accepted` or `patch:accepted`.
2. Automated intake checks out trusted `ShinkiEMU` `main` tooling, treats the issue body purely as data, records the body SHA-256 and `updated_at`, and opens a review PR with keyed entries and `intake/<issue>.json` without executing scripts.
3. Editing the issue body after approval automatically revokes the approval label and closes the candidate PR for re-review.
4. A maintainer checks the keyed paths, schema, cross-references, permissions, and approval binding, then merges the intake PR. Local `intake` creates candidate files and `approval.json`; it does not approve or publish anything.

### Automated Core Release Catalog

Core release automation opens a data-only PR in `shinki-metadata` adding `engines/cores/<plugin_id>/<platform>/<version>.json`. Once the trusted metadata workflow passes schema checks, it merges automatically and the portal's scheduled build publishes the updated snapshot.

### Snapshot Schemas & Backwards Compatibility

- **Cores**: New Managers prefer `cores-v3.json` when the snapshot includes releases from designated core repositories. The same snapshot keeps `cores-v2.json` (including third-party `identity`) and `cores.json` (v1) monorepo-only for older Managers. See the [catalog rollout rules](https://github.com/Project-Shinkirou/shinki-metadata/blob/main/README.md).
- **Compatibility**: `compatibility-v5.json` permits 88-byte core versions and keeps the Manager version limit at 64. Legacy `compatibility.json` (v4) contains only reports whose core version fits 64 bytes; the source entries are retained unchanged.
- **Patches**: Publishes `patches-v2.json` (`shinki.emu.patches.v2`) from `patches/entries/` while retaining `legacy/` outputs (`patches.json`, `patches/catalog.json`) for older Managers.
- **Deterministic bounds**: `index.json` records SHA-256, size, and the `shinki-metadata` source commit for every file (≤ 8 MiB per file, ≤ 64 MiB total, ≤ 4096 files).

### Validation & Build Commands

Run from the `ShinkiEMU` root (when `--root` is omitted, `xtask` resolves `SHINKI_EMU_METADATA_DIR`, then `../shinki-metadata`, then `.work/shinki-metadata`):

```sh
cargo xtask metadata schema --out ../shinki-metadata/schema
cargo xtask metadata validate --root ../shinki-metadata
cargo xtask metadata build --root ../shinki-metadata --out .work/metadata-snapshot
cargo xtask metadata resolve-core --root ../shinki-metadata --plugin-id rfvp --platform windows-x86_64 --abi shinki.emu.native.c.v3
cargo xtask metadata intake --kind compatibility --event event.json --out .work/compat-candidate
cargo xtask metadata intake --kind patch --event event.json --out .work/patch-candidate
```

Schemas are exported to `shinki-metadata/schema/` directly from Rust DTOs; never hand-maintain a parallel schema.

`validate`, `build`, and `resolve-core` accept `--root` (or `SHINKI_EMU_METADATA_DIR`). Use a new output directory for `build` or `intake`. Indexed v2 and v3 core entries retain typed identities alongside legacy entries; see [external version rules](release-runbook.md#package-and-release).
