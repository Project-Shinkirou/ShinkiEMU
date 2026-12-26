---
title: Luau Patch Authoring & Sandbox API Guide
description: Developer handbook for localization teams and patch authors covering ShinkiEMU's sandboxed Luau offline patch engine, package format, security boundaries, full ctx.* API, receipts, and submission workflow.
---

# Luau Patch Authoring & Sandbox API Guide

This handbook is written for visual novel **localization teams, patch authors, and engine developers**. It documents the complete script contract, sandbox rules, `ctx.*` API, receipt formats, and local/catalog publishing workflow of ShinkiEMU's offline file patch engine (`Source/Tools/shinki-emu-patch`).

---

## 1. Why Use Sandboxed Luau Patch Recipes

Traditional Windows visual novel translation patches typically modify `.exe` binaries, inject hook DLLs, or bundle custom launchers. Those techniques fail on macOS, Linux, Android, iOS, and OpenHarmony, carry security risks, and easily corrupt mismatched editions. ShinkiEMU's offline patch recipes solve this with four core properties:

1. **Write once, run everywhere**: Recipes execute inside the host's built-in sandboxed Luau VM with identical behavior across desktop and mobile platforms.
2. **Never modify Windows `.exe` binaries**: Recipes transform archives, scripts, images, and fonts or emit native override packs and configuration profiles; the host strictly forbids creating new `.exe` files or altering a single byte of any existing `.exe`.
3. **Exact release fingerprint binding**: Online recipes declare original file paths, sizes, and SHA-256 digests under `releases`, automatically halting mismatched game directories before writing anything.
4. **Transactional safety & one-click restore**: Recipes can write into a brand-new output directory (leaving the original untouched) or run `--in-place` with SHA-256 backups, atomic rollback on failure, and lossless one-click restoration.

> [!NOTE]
> This guide covers **offline file patches** (`shinki-emu-patch`) that transform game files before launch. To write **runtime Luau text extensions** that intercept dialogue during gameplay, use `shinki-emu-manager extension-*` (see [CLI Reference → Runtime Luau Text Extensions](cli-reference.md#runtime-luau-text-extensions)).

---

## 2. Patch Package Format & Entry Module Contract

### 1. Supported Package Formats

- **Single `.luau` script**: Best for self-contained transforms or scripts paired with sibling helper modules loaded via `ctx.load("common/helper.luau")`.
- **`.zip` patch package**: Best when bundling shared modules or compact assets alongside a recipe. Extraction and reads enforce fixed limits:
  - Archive root must contain **`patch.luau`**;
  - Compressed ZIP size **≤ 64 MiB**;
  - Total uncompressed size **≤ 1 GiB**;
  - Total archive entries **≤ 4096**;
  - Symlinks, special files, path traversal, and case-conflicting duplicate paths are rejected;
  - Non-script assets inside the archive are accessed via the read-only root `"package"`.

### 2. Entry Module Return Contract

The entry script must return a Luau table matching this shape:

```lua
return {
    id = "my-group.my-game.zh-hans",   -- Non-empty ASCII/UTF-8 identifier, no NUL bytes
    version = 1,                       -- Must be a positive integer (> 0)
    title = "Example Title Chinese Patch", -- Non-empty display title
    apply = function(ctx)
        -- Validate original inputs, transform assets, and write outputs...
        return {
            plugin_id = "crysirror-qlie",            -- Required: exact target core plugin_id
            configuration = {                        -- Required: string-to-string config map
                font_locale = "zh-Hans",
            },
            required_capabilities = 0,               -- Optional: semantic core capability bitmask (default 0)
        }
    end,
}
```

- The table returned by `apply(ctx)` may contain **only** `plugin_id`, `configuration`, and `required_capabilities`; any unknown key fails execution.
- Every key and value in `configuration` must be a string (pass booleans and numbers as strings, e.g. `"true"`; Manager validates typed values against the core's descriptor when activating the core).

---

## 3. Sandbox Security Boundaries & Limits

The host isolates the Luau VM strictly at creation time (see [`Source/Tools/shinki-emu-patch/src/vm.rs`](../../Source/Tools/shinki-emu-patch/src/vm.rs) and [`paths.rs`](../../Source/Tools/shinki-emu-patch/src/paths.rs)):

| Dimension | Sandbox Rule |
|---|---|
| **Exposed standard libraries** | Only `table`, `string`, `math`, `utf8`, `bit32`, `buffer`, and `coroutine`. |
| **Removed globals** | Explicitly set to `nil`: `print`, `warn`, `require`, `dofile`, `loadfile`, `os`, `io`, `package`, `debug` (prevents bypassing controlled module loading and prevents leaking game text or keys into logs). |
| **Memory & chunk limits** | Luau VM heap cap **`256 MiB`**; single native chunk (`buffer` I/O, codec, crypto, hash, parser, transform) cap **`64 MiB`**; numeric indices and offsets must be non-negative exact integers (`0 ..= 2^53 - 1`). |
| **Path normalization** | Accepts only `/`‑separated canonical relative paths; forbids `\`, `:`, NUL, control characters, leading/trailing slashes, `.`, `..`, trailing spaces or dots, and Windows reserved device names (`CON`/`PRN`/`AUX`/`NUL`/`COM1`–`COM9`/`LPT1`–`LPT9` and variants). |
| **Filesystem isolation** | Handle-based capability access via `cap-std`: blocks directory symlink and Windows junction traversal, forbids hard-linked outputs, forbids writing to reserved `.shinki`; input roots are strictly read-only and outputs stay confined to the transaction staging area. |
| **Process & network** | Subprocess spawning is forbidden; arbitrary networking is forbidden (only controlled, hash-verified `ctx.download` is permitted). |
| **`.exe` immutability** | Receipt generation validates every `.exe`: forbids creating any `.exe` absent from `"source"` and forbids altering any `.exe` byte (size and SHA-256 must match `"source"` identically); in-place mode also forbids deleting existing `.exe` files. |

---

## 4. Complete `ctx.*` API Reference

### 1. File I/O

Every input call requires a read-only `root`, which must be one of:

- `"source"`: The original game directory selected by the player;
- `"patch"`: The user-supplied local patch input directory (defaults to `"source"` when `--patch` is omitted on the CLI);
- `"package"`: The unpacked root of a `.zip` patch package (returns `INVALID_REQUEST` for standalone `.luau` scripts).

All output operations write into the transaction's isolated staging directory and are published atomically on completion.

| Function / Method | Signature | Behavior |
|---|---|---|
| `ctx.open` | `ctx.open(root, path) -> Source` | Opens a read-only input file and computes/records its SHA-256 for the receipt. If the file changes while being read, fails with `INTEGRITY`. |
| `Source:size` | `src:size() -> integer` | Returns file length in bytes. |
| `Source:read` | `src:read(offset, length) -> buffer` | Reads `length` bytes starting at `offset` into a Luau `buffer` (bounded per call). |
| `Source:sha256` | `src:sha256() -> string` | Returns the 64-character lowercase hexadecimal SHA-256 digest. |
| `ctx.exists` | `ctx.exists(root, path) -> boolean` | Reports whether a regular file or directory exists (errors on special files). |
| `ctx.list` | `ctx.list(root, path) -> { Entry, ... }` | Lists a directory (`path == ""` for root), returning an array sorted by `name` with `{ name = string, kind = "file" \| "directory" \| "link", size = integer }`. Hides `.shinki` at root. |
| `ctx.create` | `ctx.create(path) -> Output` | Exclusively creates a new output file (parent directory must already exist); fails with `OUTPUT_EXISTS` if the target exists. |
| `ctx.edit` | `ctx.edit(path) -> Output` | Opens an existing staged output file for read/write editing. |
| `Output:size` | `out:size() -> integer` | Returns the current output file length. |
| `Output:read` | `out:read(offset, length) -> buffer` | Reads a slice from a staged output file. |
| `Output:write` | `out:write(offset, buf)` | Writes a Luau `buffer` at `offset`. |
| `Output:truncate` | `out:truncate(length)` | Truncates or zero-extends the output file to `length` bytes. |
| `Output:close` | `out:close()` | Flushes and closes the handle (the host also closes all open output handles when `apply` returns). |
| `ctx.copy` | `ctx.copy(root, src_path, dst_path)` | Streams large files natively and records the source SHA-256 without consuming Luau VM heap (`dst_path`'s parent must exist unless at root; fails with `OUTPUT_EXISTS` if target exists). |
| `ctx.mkdir` | `ctx.mkdir(path)` | Recursively creates ordinary directories in the output staging area (idempotent if already present). |
| `ctx.remove` | `ctx.remove(path)` | Removes a regular file from output staging (cannot remove directories or links). |
| `ctx.rename` | `ctx.rename(from, to)` | Atomically renames a staged output file without overwriting (fails with `OUTPUT_EXISTS` if `to` exists). |

### 2. Module Loading, Progress & Diagnostic Controls

| Function | Signature | Behavior |
|---|---|---|
| `ctx.load` | `ctx.load(path) -> any` | Loads a relative `.luau` module as plain text from the script directory (or ZIP package) and returns its result. Cached, cycle-protected, and hashed into the receipt's `scripts` array. |
| `ctx.progress` | `ctx.progress(phase, completed, total?)` | Reports phase and progress to the UI or stderr (`total` may be omitted or `nil`). **Never include game text, private paths, or decryption keys in `phase`.** |
| `ctx.check` | `ctx.check(label, passed, detail?)` | Emits a structured check event (`label` ≤ 256 B, `detail` ≤ 2048 B). If `passed` is `false`, aborts immediately with `UNSUPPORTED_INPUT` and displays `detail` (or `label` if empty). |
| `ctx.check_cancelled` | `ctx.check_cancelled()` | Explicitly polls the cancellation flag (VM instruction hooks and native I/O also poll periodically). |
| `ctx.fail` | `ctx.fail(code, message)` | Aborts patching with one of the 12 standard error codes and triggers automatic rollback. |

The **12 error codes** accepted by `ctx.fail(code, message)` (mapped to host diagnostic prefix `SHINKI_EMU_PATCH_<CODE>`):

| Code | When to Use |
|---|---|
| `INVALID_REQUEST` | Invalid arguments or misconfigured caller input |
| `UNSUPPORTED_INPUT` | Unsupported original game version or unexpected file layout |
| `OUTPUT_EXISTS` | Target output file or directory already exists |
| `PATH` | Invalid relative path, forbidden characters, or out-of-bounds member path |
| `BOUNDS` | Byte, entry, or size limit exceeded |
| `MEMORY` | Memory budget or buffer allocation limit exceeded |
| `CODEC` | Compression stream, cipher block, encoding, or format parse failure |
| `INTEGRITY` | Hash mismatch or input file modified during conversion |
| `CANCELLED` | Operation cancelled by the user |
| `SCRIPT` | Recipe logic or return-contract violation |
| `IO` | Filesystem or network I/O error |
| `PUBLISH` | Transaction commit or publication failure |

> [!TIP]
> Beyond those 12 script-raisable codes, the host itself can emit five internal diagnostic codes—`RELEASE_MISMATCH`, `CHANGED`, `TRANSFORM_CORE_MISSING`, `TRANSFORM_UNSUPPORTED`, and `TRANSFORM_FAILED` (each prefixed with `SHINKI_EMU_PATCH_`)—to diagnose release fingerprint mismatches, externally modified files, or core transform failures.

### 3. Native Core Transforms (`ctx.transform`)

```lua
local out_buf = ctx.transform(operation, input_buf, args_table?)
```

- Dispatches the request to the selected core's owner thread via its optional C ABI extension `shinki.emu.patch_transform` v1.
- **`operation`**: 1–64 byte printable, non-whitespace ASCII string defined by the target core.
- **`input_buf` / return value**: Luau `buffer`, each capped at **`64 MiB`**.
- **`args_table`**: Optional Lua table serialized to a UTF-8 JSON object **≤ 1 MiB** (`{}` when omitted or `nil`).
- The core sees only raw bytes and JSON arguments—never game directory paths or writable handles. During CLI testing, pass `--core <PLUGIN-ID>` naming an installed core.

### 4. Controlled Hash-Verified Downloads (`ctx.download`)

```lua
local src = ctx.download(url, sha256, size)  -- Returns a read-only Source handle
```

- **Mandatory HTTPS**: `url` must use `https://` with no embedded credentials; up to 10 redirects are followed, and every hop must remain HTTPS.
- **Strict size & hash enforcement**: `size` must be in `1 B ..= 1 GiB` and `sha256` must be 64 hex characters. Exceeding the declared byte count immediately aborts the stream and deletes the temporary file.
- **Catalog allowlist**: When an online recipe from `shinki-metadata` calls `ctx.download`, every `(url, sha256, size)` tuple **must be pre-declared** in the patch metadata's `downloads` array, or the call fails with `INVALID_REQUEST`. An empty `downloads` array disables networking completely.
- **Verified cache**: Downloaded files are committed atomically to `<game>/.shinki/patch/<lowercase-sha256>.bin` and recorded in receipt inputs; cache hits re-verify size and SHA-256 before reuse.

### 5. Built-In Native Utility Libraries

All helpers execute natively with chunked cancellation checks and enforce the `64 MiB` per-call input/output cap:

#### `ctx.codec` (Compression & Decompression)

| Function | Signature | Description |
|---|---|---|
| `ctx.codec.inflate` | `(buf, expected) -> buffer` | Decompresses a single complete zlib stream; output must equal `expected` bytes exactly with no trailing bytes. |
| `ctx.codec.inflate_prefix` | `(buf, expected) -> (buffer, consumed)` | Decompresses an exact-length zlib stream from the start of `buf` and returns both output and input bytes `consumed`. |
| `ctx.codec.inflate_bounded` | `(buf, limit) -> buffer` | Decompresses a single complete zlib stream of unknown size up to `limit`, rejecting truncation and trailing bytes. |
| `ctx.codec.deflate` | `(buf) -> buffer` | Compresses with standard zlib and returns the compressed `buffer`. |
| `ctx.codec.aplib` | `(buf, expected) -> buffer` | Raw aPLib decompression requiring a terminator, full input consumption, and output length exactly equal to `expected`. |

#### `ctx.crypto` (Classic Container Ciphers)

| Function | Signature | Description |
|---|---|---|
| `ctx.crypto.blowfish` | `(buf, key, decrypt) -> buffer` | Big-endian ECB unpadded Blowfish; `buf` length must be a multiple of 8 bytes, `key` length 4..=56 bytes. |
| `ctx.crypto.newdes` | `(buf, key, decrypt) -> buffer` | Robert Scott NewDES cipher; `key` must be 15 bytes, leaving any trailing `< 8`-byte tail untouched per original container convention. |
| `ctx.crypto.rc4` | `(buf, key, skip) -> buffer` | RC4 stream cipher; `key` length 1..=256 bytes, optionally discarding the first `skip` keystream bytes. |

#### `ctx.hash` (Digests & Checksums)

| Function | Signature | Return Value |
|---|---|---|
| `ctx.hash.sha256` | `(buf) -> string` | 64-character lowercase hexadecimal string |
| `ctx.hash.md5` | `(buf) -> string` | 32-character lowercase hexadecimal string |
| `ctx.hash.crc32` | `(buf) -> integer` | Unsigned 32-bit IEEE CRC-32 integer |
| `ctx.hash.crc16_ibm` | `(buf) -> integer` | Unsigned CRC-16/IBM (polynomial `0xA001`) integer |

#### `ctx.encoding` (Strict Character Set Encoding)

| Function | Signature | Supported `encoding` Names |
|---|---|---|
| `ctx.encoding.decode` | `(buf, encoding) -> string` | `"utf8"`, `"utf16le"`, `"cp932"`, `"gbk"` |
| `ctx.encoding.encode` | `(str, encoding) -> buffer` | `"utf8"`, `"utf16le"`, `"cp932"`, `"gbk"` |

Uses **strict, no-replacement mode**: malformed byte sequences, odd-length UTF-16LE buffers, lone surrogates, or unrepresentable characters fail immediately with `CODEC` instead of silently inserting `U+FFFD`.

#### `ctx.json` & `ctx.toml`

- `ctx.json.decode(str) -> any` / `ctx.json.encode(value) -> string`
- `ctx.toml.decode(str) -> table` / `ctx.toml.encode(table) -> string` (root must be a table; pre-checks token and value memory budgets before decoding)
- Parse diagnostics report line, column, and byte offset only—never echoing raw text snippets—to avoid leaking script or private content.

#### `ctx.image` (Image Encoding & Decoding)

- `ctx.image.decode(buf) -> { width = integer, height = integer, rgba = buffer }` (decodes built-in formats including PNG/JPEG/WebP/BMP into tightly packed RGBA8)
- `ctx.image.png(width, height, rgba_buf) -> buffer` (encodes RGBA8 pixels as a PNG byte stream)

#### `ctx.pickle` (Data-Only Safe Python Pickle Bridge)

Designed for binary Pickle payloads used by engines such as Ren'Py. Accepts only binary protocols **2..=5**, rejecting text protocols 0/1, arbitrary object construction, `bytearray`/out-of-band buffers, and container memo aliasing. Hard budgets: ≤ 500,000 nodes, ≤ 250,000 memos, depth ≤ 64, ≤ 2,000,000 opcodes, ≤ 1 MiB per atom, and a 256 MiB cumulative memory envelope:

- `ctx.pickle.decode(buf) -> tagged_node`: Decodes into a tagged pure-data tree with nodes shaped as `{ kind = "none" }`, `{ kind = "bool"|"float"|"string"|"bytes", value = ... }`, `{ kind = "int", value = "<decimal-string>" }`, `{ kind = "list"|"tuple"|"set"|"frozenset", items = { ... } }`, or `{ kind = "dict", entries = { { key = ..., value = ... }, ... } }`.
- `ctx.pickle.strings(buf) -> { string, ... }`: Non-evaluating opcode scan returning all inline binary Unicode string literals in stream order (useful for safely inspecting `.rpyc` files that contain custom AST classes without executing constructors).
- `ctx.pickle.encode(tagged_node) -> buffer`: Encodes the same tagged data tree back to binary Pickle.

---

## 5. `required_capabilities` Bits & Receipt Formats

### 1. `required_capabilities` Bitmask

When a patch produces assets that rely on specific semantic behavior in the target core (such as embedded Unicode text or gallery layer clipping), declare the bitwise-OR mask in `required_capabilities` rather than relying on core version strings:

| Constant | Bit Value | Core Capability Required |
|---|---|---|
| `CAP_NATIVE_SCRIPT_IDENTITY` | `64` | Validates the converted script hash and isolates saves and read-state namespaces |
| `CAP_CONFIGURED_FONT_PRIORITY` | `128` | Prioritizes the configured font over script or restored font hints (including ruby and UI) |
| `CAP_NATIVE_EMBEDDED_TEXT` | `256` | Native SC display operands decode embedded Unicode text (Musica recipes) |
| `CAP_NATIVE_NAME_RESOURCES` | `512` | Reads name constants from native SC with read-only fallback to the original EXE |
| `CAP_AUTHORED_GALLERY_CLIP` | `1024` | Supports logical clip rectangles on authored gallery layers |

Manager checks the engine family and required capabilities when loading a patch. Musica recipes that need both embedded text and name resources require `256 | 512 = 768`. The Sakura Moyu conversion produces native GBK data. Another FVP implementation can open it with its own supported settings. RFVP script identity and font priority (bits 64 and 128) are optional for this conversion.

### 2. Output Receipt (`shinki.emu.file_patch.v1`)

After publishing a patch cleanly, the host automatically writes a receipt:

- **New directory mode**: `<output>/shinki-patch-result.json`
- **In-place mode**: `<game>/.shinki/patch-result.json`

```json
{
  "schema": "shinki.emu.file_patch.v1",
  "recipe": { "id": "qlie-overlay-local", "version": 1 },
  "scripts": [{ "path": "qlie-overlay-local.luau", "sha256": "..." }],
  "inputs": [{ "root": "source", "path": "GameData/data0.pack", "sha256": "..." }],
  "outputs": [{ "path": "GameData/zz-shinki-translation.pack", "size": 123456, "sha256": "..." }],
  "profile": {
    "plugin_id": "crysirror-qlie",
    "configuration": { "font_locale": "zh-Hans" }
  }
}
```

When `required_capabilities` is `0`, the receipt omits the field. Manager reads this receipt on import and validates both capability bits and typed configuration against the core's actual descriptor before advanced configuration or launch.

### 3. In-Place Backup Manifest (`shinki.emu.patch_backup.v1`)

Before replacing any file, `--in-place` copies every modified or removed original file under `<game>/.shinki/backup/<backup-id>/` and writes `manifest.json`:

```json
{
  "schema": "shinki.emu.patch_backup.v1",
  "recipe_id": "my-group.my-game.zh-hans",
  "created_utc": "2026-01-01T00:00:00Z",
  "entries": [
    {
      "relpath": "GameData/zz-shinki-translation.pack",
      "original_sha256": "absent",
      "new_sha256": "<64-hex>"
    },
    {
      "relpath": ".shinki/patch-result.json",
      "original_sha256": "absent",
      "new_sha256": "<64-hex>"
    }
  ],
  "created_directories": []
}
```

During `restore`, the host first verifies the SHA-256 of every patched file in the game directory (aborting with `CHANGED` if externally modified) and verifies backup integrity (aborting with `INTEGRITY` on corruption), then atomically restores original files and removes newly created empty directories.

---

## 6. Worked Examples & Repository Reference Recipe

### 1. Minimal Complete Luau Recipe Example

This minimal recipe verifies an original data file's SHA-256, streams the original asset into a new directory, transcodes UTF-8 translation text to UTF-16LE with BOM, and returns the core configuration:

```lua
return {
    id = "example.minimal-overlay",
    version = 1,
    title = "Minimal Text Overlay Patch Example",
    apply = function(ctx)
        -- 1. Open and verify the original data file fingerprint
        local expected = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        local base = ctx.open("source", "data.bin")
        ctx.check("Verify original data.bin", base:sha256() == expected,
            "Game directory does not match the target Japanese release")

        -- 2. Stream-copy the large original archive to the output directory
        ctx.progress("Copying original assets", 0, 2)
        ctx.copy("source", "data.bin", "data.bin")

        -- 3. Decode UTF-8 text from the patch input, re-encode as UTF-16LE, and write out
        ctx.progress("Building localized assets", 1, 2)
        local raw = ctx.open("patch", "script_zh.txt")
        local text = ctx.encoding.decode(raw:read(0, raw:size()), "utf8")
        local encoded = ctx.encoding.encode(text, "utf16le")

        ctx.mkdir("patch")
        local out = ctx.create("patch/script.bin")
        local bom = buffer.create(2)
        buffer.writeu16(bom, 0, 0xfeff)
        out:write(0, bom)
        out:write(2, encoded)
        out:close()

        ctx.progress("Done", 2, 2)
        return {
            plugin_id = "crysirror-qlie",
            configuration = { font_locale = "zh-Hans" },
        }
    end,
}
```

### 2. Reference Recipe Walkthrough: `qlie-overlay-local.luau`

[`Source/Tools/shinki-emu-patch/examples/qlie-overlay/qlie-overlay-local.luau`](../../Source/Tools/shinki-emu-patch/examples/qlie-overlay/qlie-overlay-local.luau) is a production-grade reference recipe worth studying section by section:

1. **Strict manifest & fingerprint validation** (L253–273): Opens `release.json` from `"patch"` with a hard 16 KiB size cap, decodes the target directory, base archive name, and 64-hex SHA-256 via `ctx.json.decode`, and validates the original archive's `FilePackVer1.0/2.0/3.0/3.1` footer signature and index bounds.
2. **Mount-order collision guard** (L275–284): Iterates `ctx.list("source", directory)` against CrySirror's rule of mounting archives last in lowercase lexicographical order, ensuring every original pack sorts before `zz-shinki-translation.pack`.
3. **Modular reuse & clean transcoding** (L124–246): When importing a Silvana translation launcher, loads `common/silvana_vfs.luau` via `ctx.load`, applies `gbk_paths` and heuristic detection (`has_gbk_as_cp932`) with `ctx.encoding.decode`/`encode` to convert GBK/CP932 scripts uniformly to BOM-prefixed UTF-16LE, and repacks a pure-resource `FilePackVer3.1` / `1.0` overlay—**without executing or copying any launcher code**.
4. **Minimal copy & profile return** (L299–333): Uses `ctx.load("common/copy.luau")` and `ctx.copy` to carry over original split packs, `key.fkey`, optional original `.exe`, and `movie` directories, returning `plugin_id = "crysirror-qlie"` and `font_locale = "zh-Hans"` (plus `mixed_resource_names = "true"` on the Silvana path).

---

## 7. Local Testing & Submitting to `shinki-metadata`

### 1. Local Debugging with the Manager CLI

On desktop, test catalog listing, new-directory output, in-place execution, and restoration (see [CLI Reference → `patch`](cli-reference.md#patch) for all flags):

```sh
# 1. List patches in the local metadata directory (NDJSON, without executing scripts)
shinki-emu-manager patch list

# 2. Apply to a new output directory (recommended during development)
shinki-emu-manager patch apply \
  --script my-patch.luau \
  --source C:/Games/OriginalGame \
  --patch C:/Work/TranslationFiles \
  --output C:/Games/TranslatedGame

# 3. If the recipe calls ctx.transform, pass an installed core's plugin_id via --core
shinki-emu-manager patch apply \
  --script my-patch.luau \
  --source C:/Games/OriginalGame \
  --core shinki.emu.musica \
  --output C:/Games/TranslatedGame

# 4. Test in-place mode and one-click restore (always test on a disposable copy)
shinki-emu-manager patch apply --script my-patch.luau --source C:/Temp/GameCopy --patch C:/Work/TranslationFiles --in-place
shinki-emu-manager patch restore --game C:/Temp/GameCopy
```

### 2. Headless Frame Regression Verification

After generating the patched directory, run `shinki-emu-headless run` against it with the real target core to verify clean startup, complete glyph rendering, zero crashes, and valid receipt configuration.

### 3. Submitting to the Official Patch Catalog

Once local testing passes and distribution rights for all translation text and assets are confirmed, submit the recipe via the [`shinki-metadata` Luau Patch Submission form](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=patch.yml). For `releases` fingerprint requirements, `downloads` declarations, bilingual summary rules, and the maintainer `patch:accepted` intake flow, see [Metadata & Patches → Authoring & Submitting Luau Patches](metadata.md#2-authoring--submitting-luau-patches).
