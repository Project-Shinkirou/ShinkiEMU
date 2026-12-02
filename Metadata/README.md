# ShinkiEMU Metadata

This directory is the sole source for the public metadata snapshot. Data is CC0-1.0; Luau recipes are MIT OR Apache-2.0 (see LICENSE).

- Compatibility: `compatibility/entries/<vid>/<rid>/<core>/<platform>-<architecture>-<variant>.json`.
- Core releases: `engines/cores/<core>/<platform>/<version>.json`.
- Presets: `engines/presets/<rid>/<core>.json`.
- Patches: release-bound `patches/entries/<id>.json` using `shinki.emu.patches.v2`; reviewed Luau scripts remain in `patches/`.

`cargo xtask metadata schema` exports schemas from the Rust DTOs. `cargo xtask metadata validate` checks schemas, paths, references and limits. `cargo xtask metadata build --out <new-dir>` generates a deterministic snapshot with `patches-v2.json`, release-binding sidecars (`patches/<script-stem>.patch.json`) and a SHA256 index tied to the source commit. Generated snapshots are not source data.

Official intake, validation and snapshot builds require exact core IDs from [`build/cores.toml`](../build/cores.toml). The metadata parsers accept any syntactically valid, path-safe core ID and preserve its case.

Separate core repositories use `cores-v3.json`, which includes both the new releases and the immutable monorepo releases. The snapshot builder emits v3 only when a separate-repository entry is present. It keeps `cores-v2.json` monorepo-only and `cores.json` monorepo-only without typed identities. New Managers prefer indexed v3; older Managers continue to read v2 or v1 from the same snapshot. Release the v3-capable Manager before adding the first separate-repository entries. Keep all published tags, asset URLs, hashes and snapshots unchanged.

Each separate release URL must name the exact Project-Shinkirou repository registered for its plugin ID. If the entry carries an upstream identity, its adapter repository must match as well.

Every catalog patch is an offline embedding recipe with nonempty concrete `releases` and a `downloads` declaration array. Each release uses the existing VNDB `release_id`/`vn_id`, localized title, actual edition label, optional actual game version and a nonempty `{path,size,sha256}` source fingerprint group. Manager identifies exactly one matching release before creating writable transaction state in either output mode. Local `.luau` scripts or ZIP packages use the same executor, are labelled unreviewed, and may run without a release manifest; those scripts validate their own inputs. Optional local release bindings use `<script-stem>.patch.json`.

Every recipe supports a new directory (default) and in-place overwrite through the existing `.shinki/backup` transaction. A failure leaves game files unchanged. New-directory output does not copy saves. ZIP packages require root `patch.luau`; modules use `ctx.load`, and resources are read-only through `ctx.open("package", path)`. Core semantic requirements still use the output-profile `required_capabilities` gate.

On Windows, patch output and transaction directories inherit their parent directories' permissions. Run patches in trusted directories; staging does not isolate files from other writers who have access.

Patches modify resources, not executable code. An output EXE must be byte-identical to the same source file; in-place transactions retain omitted original EXEs.

### Leaf resource recipe

The Leaf core is maintained in [Project-Shinkirou/shinki-leaf](https://github.com/Project-Shinkirou/shinki-leaf) and registered in `build/cores.toml` under `whitealbum2-Android`.

[`patches/leaf-special-contents-cn.luau`](patches/leaf-special-contents-cn.luau) (catalog entry [`patches/entries/leaf-special-contents-cn.json`](patches/entries/leaf-special-contents-cn.json)) adapts the *WHITE ALBUM2 EXTENDED EDITION* Special Contents bonus disc (`r54856` / `v16493`). Select the installation as the source and the folder containing your authorized `script_cn.pak`, `gcn.pak` and `fon.pak` as the patch input (the installation itself if it already contains those files). The recipe verifies the base and translation archives by SHA-256, preserves the base script and graphics banks, and excludes Windows launchers and saved progress from new-directory output. It supplies a Leaf profile that selects the Chinese banks and starts directly at scene 4000. The native title flow still requires a graphic absent from both UI banks.

```sh
shinki-emu-manager patch apply \
  --script Metadata/patches/leaf-special-contents-cn.luau \
  --source "$GAME" --patch "$CHINESE_RESOURCES" --output "$NEW_DIRECTORY"
```

The recipe supplies no game or translation files. It does not apply to *WHITE ALBUM: Memories like Falling Snow*, which uses Aquaplus `Filename`/`Pack` PCK archives and has its own [official Traditional Chinese localization](https://store.steampowered.com/app/2432110/WHITE_ALBUM_Memories_like_Falling_Snow/).

### Native transforms

Use `ctx.transform(operation, input, args)` for a single native-format conversion. It returns a Luau buffer. The operation is a nonempty ASCII token (at most 64 bytes), the input and result are each limited to 64 MiB, and `args` is a Luau table serialized to a JSON object (at most 1 MiB; omitted means `{}`). Use `ctx.open` and output handles for file access; the transform receives only operation, bytes, and JSON, with no game paths or session. Manager uses the core selected for the source game. CLI callers select the installed core with `patch apply --core <plugin-id>`; a recipe cannot select a different core or supply a native library path. Missing cores and unsupported operations abort the transaction with distinct errors.

For example, Musica's `localize-script-v1` consumes one already-expanded SC script and an ordered v2 translation table. This is the `apply` function body for a local recipe, not a PAZ extraction pipeline:

```lua
local script = ctx.open("source", "expanded.sc")
local table_file = ctx.open("patch", "translations.json")
local translations = ctx.json.decode(buffer.tostring(table_file:read(0, table_file:size())))
local localized = ctx.transform("localize-script-v1", script:read(0, script:size()), {
    encoding = "gbk",
    translation_table = translations,
})
local output = ctx.create("localized.sc")
output:write(0, localized)
output:close()
return {plugin_id = "shinki.emu.musica", configuration = {}}
```

The active v2 catalog no longer advertises `musica-eden-cn`, `musica-ef-first-cn`, `musica-perseus-cn`, or `musica-yorino-cn`. They used removed host bindings for archive mounting, profile normalization, or frontend validation; those multi-file operations do not fit the single-buffer ABI. The experimental Lucifen repack and Yorino Recall/CG local scripts used the same retired interface and are also removed. Published snapshots and the frozen v1 catalog are unchanged.

Sakura Moyu recipe version 2 writes native GBK HCB and sets `font_path="font/HanaMinA.ttf"` with required capabilities 192. Use that shipped patch face for dialogue, names and ruby: its cmap covers all 3,801 non-whitespace characters in the pinned patch's translations, while AaGuiqi, Ryumin and Yu Mincho have gaps. Their subtitle fonts remain available for the original ASS styles. A version-1 conversion receipt containing `translation_table` and no `font_path` is still an external-table output; reapply the current recipe to the original game and authorized patch in a new directory. Changing encoding or installing a newer core alone does not convert that output. Fonts and translated game data are never redistributed in this repository.

Legacy `patches.json` (`patches.v1`) and `patches/catalog.json` are frozen from `legacy/`, with their scripts under generated `patches/legacy/`. They remain usable by old Managers. New Managers consume only `patches-v2.json`; they do not fall back to work-only or multi-category v1 data. Existing core v1 and compatibility v4 catalogs keep their established rules.

`ctx.download(url, sha256, size)` accepts HTTPS without credentials, a mandatory SHA256 and size 1..1073741824. It writes only verified hash-named files under game `.shinki/patch`, returns a read-only Source handle, checks cached files again and removes failed partial downloads. Catalog scripts may download only exact URL/SHA256/size triples in their entry's `downloads`; missing/empty declarations allow none. Local scripts have the same protocol/hash/size restrictions without a catalog allowlist. `ctx.check(label, passed, detail)` reports a check and aborts on failure. `ctx.fail(code, message)` and native Luau `error(message)` abort the transaction; Manager retains the error text and reports rollback. No process execution, ambient filesystem access or other networking is exposed.

Use the compatibility or Luau patch issue form. Intake validates fields and compiles Luau syntax without running the script, then opens a review PR containing the entry and `Metadata/patches/<id>.luau`; maintainers approve before merging. No trial mode, synthetic-download fallback or second executor is present.
