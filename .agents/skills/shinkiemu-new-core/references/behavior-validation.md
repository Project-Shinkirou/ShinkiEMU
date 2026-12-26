# Validate original behavior across samples

Use the [regression table](coverage-tables.md) for each build. Apply the full procedure to a first port or a complete reconstruction claim. For a capability or fix repeat the affected checks and their dependencies on every applicable sample. Preserve previously established gaps.

Follow the user's test schedule. During a requested implementation-only phase, record expected results and pending comparisons without running deferred tests. Carry them into the validation phase automatically. Keep unverified implementations marked Implemented and return failures to the implementation loop.

## Compare equivalent scenarios

Use the requested primary platform, otherwise a local target that permits comparison with the original. Identify the edition, patch state, input sequence, settings, save state, expected transition and observable result. Keep original and candidate runs in separate disposable environments. If the original is unavailable, mark the comparison pending and keep source or fixture evidence separate.

1. Exercise the exact package through Manager. Follow the [repository validation rules](../../../../AGENTS.md#validation) for null audio on headless runs. Use the [headless guide](../../../../docs/en/headless.md) for replay and captures. Check the selected implementation and distinguish Manager discovery from direct library loading.
2. Compare the same scene and state. Native clocks can differ, so align by input, transition and visible outcome. Inspect frames, timing, state, return values and ordered side effects. Investigate differing hashes and apparent matches alike when a wait, animation or input may have been missed.
3. After each shared change repeat affected checkpoints across all samples using the code. Reopen failures, record newly discovered branches and retest the original reproducer after fixing them.

## Manager services

For each applicable feature, compare the core declaration, Manager negotiation and observed calls on the tested target. Check operation without the optional service. Distinguish caption publication from replacement of text inside the game.

For graphics, check scene submissions, the actual raster size relative to logical coordinates, and texture registration and filtering before composition. Compare the same scene at the same output size with resource upscaling off and on. Verify input alignment, alpha edges and text. If the runner lacks the relevant GPU service, record the gap and use a capable host for the comparison.

## Full acceptance for each selected sample

| Area | Required evidence where applicable |
|---|---|
| Resources and VM | Matching mount order, optional assets, variants, decoding, control flow, operands, waits, resume, native calls, failure handling and cancellation |
| Rendering and media | Fonts and layout, sprites, layers, masks, effects, transitions and movies at comparable checkpoints. Verify BGM, voice, effects, looping and sync on actual audio output. |
| Native UI and input | Title actions, settings persistence, backlog, skip/auto, choices, cancel/back, gallery, replay and locked/unlocked states with the supported input methods |
| Routes and endings | List entry points, choice outcomes, state prerequisites, route locks and endings. Revisit after unlocks. Track unexplored branches and distinguish a confirmed ending from an unexpected return to title. |
| Saves and progress | Follow the [isolated save procedure](../../shinkiemu-compat-batch/references/testing.md#save-and-restart). Compare scene, script position, flags, audio and global/read state. Where native interchange is supported, test both directions on copies. |
| Lifecycle | Pause/resume, focus changes, closing during startup, teardown, same-process reopen, switching games and absence of leaked session state |

On the primary platform traverse every reachable route, ending, unlock and applicable feature for each selected sample. Record why a feature is absent. A missing device, unknown branch, unexplored choice, unverified real audio or unexplained difference keeps full verification open. Reserve perfect reproduction claims for the specific sample, build and platform that passed everything.

For other declared targets check the actual package or signed bundle through Manager, launch and rendering, then platform-specific differences such as touch, suspend, media backends and storage. Label build-only and unavailable cases with their reasons. Do not extrapolate the primary result. Use the [release checklist](../../shinkiemu-maintenance/references/release-acceptance.md) independently of full reconstruction.
