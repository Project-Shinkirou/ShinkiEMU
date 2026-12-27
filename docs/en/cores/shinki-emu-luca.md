---
title: LUCA System
description: Installing, configuring and using the LUCA System core in ShinkiEMU.
---

# LUCA System

`plugin_id: shinki.emu.luca` · Engine family: `luca-system`

This core is maintained in the standalone
[Project-Shinkirou/shinki-emu-luca](https://github.com/Project-Shinkirou/shinki-emu-luca)
repository. Its engine-format notes are in the core
[format reference](https://github.com/Project-Shinkirou/shinki-emu-luca/blob/main/docs/en/cores/shinki-emu-luca.md),
and the package and configuration reference is in
[Source/Cores/shinki.emu.luca](https://github.com/Project-Shinkirou/shinki-emu-luca/tree/main/Source/Cores/shinki.emu.luca).

## Recognition and installation

The core recognises a game directory containing a `.pak` package either at the
root or below `files/`, using the same structural header check as Manager
detection. A matching header does not establish that all scripts or resources
of a particular release are supported.

Install the packaged core from the **Cores** page when a catalog entry is
available, or use **Install from file** with a compatible core ZIP. Manager
validates the package manifest and file hashes before loading the library.
Restart Manager when prompted after installing, updating or removing the core;
Android builds require a restart after core changes. On desktop the core is a
standalone dynamic library. OpenHarmony ships the library bundled inside
Manager, and no iOS framework is published.

## Configuration

The core exposes these startup fields in the Manager configuration UI:

| Field | Type | Default | Notes |
| --- | --- | --- | --- |
| `script_root` | directory path | empty | Accepted and validated; empty selects automatic package discovery. |
| `save_root` | directory path | empty | Explicit save directory. Absolute paths are used as-is; relative paths must remain inside the game root. Empty uses Manager's persistent data directory under `luca/<game_id>`, then `<game>/savedata`. |
| `font_fallback` | boolean | on | Reserved for bundled CJK glyph fallback; currently has no effect. |
| `skip_movie` | boolean | off | Reserved for skipping movie playback; currently has no effect. |
| `headless_audio_device` | `native` or `nullaudiodevice` | `native` | Audio endpoint for the session. `nullaudiodevice` is intended for headless runs. |

Invalid field identifiers, value types or directory values cause the open
request to fail without creating a session. The core writes saves and cache
files only below the declared directories; a save root cannot escape the game
directory through relative path components.

## Session behavior and limits

The session publishes 1920×1080 RGBA8 top-down CPU frames at 60 Hz from the
host clock and queues keyboard, pointer and window input in arrival order.
Pause and resume control the frame pump and audio; closing drains the audio
worker before releasing the session. The audio output is 48 kHz stereo PCM
and starts lazily on the first playback command.

The current session renders scene and tween state with unresolved image
layers left transparent. Entry-script execution, image-word-to-texture
resolution and text or selection presentation are not yet connected to the
ABI session, so a recognized game opens and produces frames without reaching
interactive story playback. Earlier repository-level stages cover parsing,
script round-tripping, the VM, scene/tween evaluation, text layout and save
containers through the core library and probe tool; those pieces are not
wired into the session pump yet.

Other known limits: rendering is CPU-only, saves use the core's own container
rather than the original format, `MVT` movies report an unsupported diagnostic,
and glyphs missing from the package font are counted without a bundled CJK
fallback. Unknown opcodes, unrecorded parameter forms, unsupported text markers
and unknown transition parameters are counted and reported instead of failing
silently.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/)
for build and release status and
[compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/)
for specific releases. See also [Core ABI](../core-abi.md) and
[User guide](../user-guide.md).
