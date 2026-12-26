---
name: shinkiemu-new-core
description: Use to audit, implement or extend a first-party ShinkiEMU engine core, including multi-game analysis, VM coverage and original behavior reconstruction.
---

# New ShinkiEMU core

Check the [runtime producers](https://github.com/Project-Shinkirou/shinki-metadata/tree/main/engines/producers) and upstream implementations first. For existing engine families, publish a self-describing v2 package and register its producer and runtime release in shinki-metadata without editing Manager. Use [shinkiemu-integrate-existing-core](../shinkiemu-integrate-existing-core/SKILL.md) for an existing upstream engine. Work in the owning core repository.

## CoreKit CI and release targets

Use the [shared release rules](../shinkiemu-maintenance/references/release-acceptance.md#corekit-producer-ci) from the first runnable package. A Windows development machine or first Windows game capture establishes only that test's scope. Never copy a Windows smoke target into the release allowlist. Check the producer entry point, platform gates, reusable workflow matrix and publisher together. A library that compiles with its ABI exports disabled is unusable.

## Execution and completion

For implementation requests, keep working through the entire agreed scope in the current turn, even without Goal. Use `commentary` for the baseline and batch updates. Immediately [continue with the next actionable item](references/coverage-audit.md#iterate) after each update. Never use `final` to hand off unfinished work to a future turn or automatic restart.

For full reconstruction, resolve every applicable instruction, branch and subsystem across the selected variants. If the user defers tests until implementation is complete, finish implementation first, then run the deferred checks automatically unless prohibited. Fix discrepancies and repeat affected checks.

Before `final`, reconcile the requested outcome with the coverage records. Finish only when the requested scope is complete, the user stops or pauses work, or every remaining item requires unavailable evidence, access or a user decision. Identify blockers and outstanding verification explicitly. Respect narrower requests such as audit only.

Keep the [current checkpoint](references/coverage-audit.md#resume-after-compaction) in the producer's coverage records. After compaction, reconcile it with the working tree and resume the next action. Read only relevant source ranges and evidence unless the scope requires a wider review.

## Before implementation

Follow the [shared audit](references/coverage-audit.md). On a first port analyze each sample independently, group by engine and VM, and confirm the selection if multiple groups emerge. For a new capability trace all relevant paths. For a fix follow affected paths and their callers.

Establish the per-instruction and per-branch baseline with the [coverage tables](references/coverage-tables.md) in the core repository. Report gaps and the implementation order before coding. Proceed in batches without waiting for routine approvals.

Review [core and SDK responsibilities](../../../docs/en/core-development.md#share-mechanisms-keep-policy-in-the-core) before choosing abstractions. Record the existing SDK or RoukakuEngine facility, the behavior the core must preserve and any evidence for sharing a primitive across VMs. Check script semantics independently of archive type.

### Naming a new engine

- For a general-purpose engine, use its established community name or codename. Check upstream sources. VNDB engine records can corroborate usage. A game title, developer credit or archive extension alone cannot identify an engine.
- For a proprietary runtime without an established name, prefer a lowercase `vendor-bytecode` repository slug. Combine a verified, stable vendor name with a distinctive script format, header magic or instruction signature. Name separate VMs from one vendor only when their semantics demonstrably differ. An archive type or generic magic alone cannot establish a generation.
- Mark uncertain names as `provisional`. Keep the display name separate from the repository slug and preserve existing core and format IDs.

## Implementation and verification

- Apply the [Manager capability rules](../../../AGENTS.md#manager-capabilities) while designing the host boundary. Plan GPU scene submission, internal render sizing and per-asset upscaling before flattening layers. Reuse CoreKit services and [verify each path](references/behavior-validation.md#manager-services) against its declaration and fallback.
- Start from the [example core](../../../Source/Examples/shinki-emu-tilefix) and the [ABI contract](../../../docs/en/core-abi.md). Keep discovery read-only, `query` free of I/O, and the native clock and workers owned by the core. Check cancellation, frame leases and shutdown when changing the session.
- Use consistent engine traits at `probe` and `open`. Derive game identity, menu data, resource names and save semantics from original data. Use release-bound presets or [recipes](../shinkiemu-patch/SKILL.md) for edition-specific inputs. Avoid title allowlists and hard-coded routes.
- Unless the user defers testing, after each batch run focused tests with synthetic or redistributable fixtures and regress affected samples. Update the tables and follow [behavior validation](references/behavior-validation.md) through Manager. Distinguish sample completeness from [release acceptance](../shinkiemu-maintenance/SKILL.md).
