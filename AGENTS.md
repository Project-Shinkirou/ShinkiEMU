# ShinkiEMU

Manager and the engine cores ship independently. For a standalone v2 core implementing known engine families, use the producer repository and the reviewed `shinki-metadata/engines/producers` and `engines/runtime-cores` records. Do not add per-core Manager registrations, pins or tests for runtime discovery. Existing `build/core-producers.toml` pins apply to the corresponding build recipes. Check a core in its own repository and verify the artifact through Manager's consumer path for any ABI or packaging change.

## Manager capabilities

When building or adapting a core, use as many applicable Manager services as the engine and target can support through CoreKit. Check rendering, audio, input, timing, storage, captions and text replacement against the actual host interfaces before adding private equivalents.

Assess GPU scene submission, rendering at a requested internal resolution and per-asset upscaling separately. Prefer submitting layers and registering eligible textures before compositing. A GPU used inside the engine or a resized final frame alone proves none of these integrations. Preserve logical coordinates and a working fallback when optional services are absent.

Declare only implemented paths for each logical core and target. Verify what Manager detects and what the core actually uses, including fallback behavior. Record gaps and their reasons.

## Validation

Choose validation for the affected component and its declared targets. Record unsupported or untested cases with their actual reason. Release acceptance requires real game opens and rendering evidence when a core can run them.

For all headless tests, including automated runs, explicitly select a clocked null audio backend. Keep PCM decoding, mixing, buffering and audio timing active without opening or requiring a system audio device. For example, with a supported core and a test fixture, run

```sh
shinki-emu-manager headless --core core.zip --game-dir fixtures/game --audio-device nullaudiodevice --frames 180 --output artifacts/headless
```

Use the same option with `shinki-emu-headless run`. If the runner or core cannot provide null audio, report the test as blocked. Never retry with physical output. Only enable a real backend explicitly in a separate audio output or device integration test. Null audio results cannot establish audible playback or device compatibility.

Keep user saves and original game data intact. Coordinate ownership before publishing a release, moving distribution metadata, or writing to an organization fork.

## Community contributions

Use shinkiemu-community for player requests, single-game testing and issue help, shinkiemu-compat-batch for libraries, and shinkiemu-upstream for third-party fixes and attribution. Combine relevant skills as needed.

Route wishes and bugs to Project-Shinkirou/ShinkiEMU, verified compatibility reports and recipes to Project-Shinkirou/shinki-metadata. Prepare sanitized previews. Publish issues, comments, attachments or PRs only within explicit authorization already given for the destination and content. Otherwise leave a draft. Do not repeat an answered request for approval.

## GitHub Actions

Minimize hosted CI across Manager, CoreKit, engine repositories, metadata and the portal. Run focused checks locally first, including actionlint for workflow changes. Batch related edits into one push per repository. Check existing runs for the commit before dispatching anything.

Use one representative target for routine PR checks and cancel superseded PR runs. Keep upstream-only build matrices manual on forks. Avoid duplicate branch and tag builds. Reserve full matrices for reviewed release tags or an explicitly requested platform investigation. Preserve release checks, target coverage and immutable tags.

Stagger releases across repositories. Start with non-Apple targets where possible and check runner availability before starting the next batch. Do not push retry tags to diagnose missing CI. For a failed run, inspect the failing job and rerun only failed jobs when the cause is transient. Stop dispatches on permission errors or abuse warnings. Respect GitHub retry intervals and avoid tight polling.

Prefer event-driven updates. Keep scheduled fallback jobs infrequent and staggered. Verify workflow-only changes locally without creating test tags or dispatching a full matrix.

## ShinkiEMU native core builds

Use a thin Rust producer package for native engines, including C/C++ libretro cores. Its build.rs invokes the engine's build system and reports the actual target library, resources and license notices in CoreKit's core-build.json format. Keep engine-specific build flags and dependency pins in the producer. Share platform setup, validation, staging and publication through CoreKit.

Use the standard .shinki/core-ci.py entry point, locked Cargo build and reusable core-ci.yml workflow. Preserve the Cargo message log, dependency closure, tracked runtime descriptor and release identity. Use the common release verifier and publisher for standalone and signed-host ZIPs. Do not maintain a parallel per-engine packager or release workflow that bypasses those checks. Record compilation, assembly and device testing separately.

## Core release versions

- Tag external core releases `<upstream-version>-shinki-<revision>`. Before tagging, identify the nearest stable upstream release included in the exact upstream source used by the adapter. Verify ancestry with `git merge-base --is-ancestor <upstream-tag> <upstream-commit>` or document an equivalent import with auditable source and tree comparisons. Reject both an unrelated newer tag and a stale prefix carried over from a previous release.
- Increment the Shinki revision for adapter or packaging changes. For rolling upstreams or projects without a stable tag, document the agreed base version and exact upstream commit. Never invent an upstream tag. First-party cores use independent SemVer.
- Check that the release tag, package version, manifest, release notes and catalog describe the same release. Record the upstream tag when available, exact upstream commit and adapter revision. Preserve separate source-derived build identifiers where required by the package format.
- Correct published version mistakes in a new release. Never move published tags or replace published assets.

## Core delivery and catalog consistency

Before changing a producer, compare the active adapter SHA, the default branch's registered workflows, the expanded CI matrix and the current public catalog. Check the actual target triple in each job and staged manifest. Runner labels and job titles alone cannot establish the architecture. Verify both macOS slices independently and allow enough time for a cold build.

For an integrated core without a package, provide a manual, read-only candidate build reachable on the fork's default branch. Check Actions availability and existing runs before dispatch. Keep the previous usable release and metadata until its replacement passes acceptance. Never publish a candidate as a verified release.

Account separately for six desktop/Android targets, iOS and OpenHarmony assembly inputs, and Web. Web requires browser host integration and a verified browser artifact. Derive build and publication sets from the same reviewed inventory. Compare assets, Manager discovery and portal output after publication. Display logical cores and candidate status from structured records using shared rendering rules.

Keep dynamic loading optional and independent of static verification. For cross builds, select a host with the required SDK, verify target architecture and exports, and report skipped execution. Check the actual job labels after changing runner mappings.
