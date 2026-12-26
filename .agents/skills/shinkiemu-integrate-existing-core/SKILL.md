---
name: shinkiemu-integrate-existing-core
description: Use to port an existing engine into ShinkiEMU, audit upstream capabilities, change its adapter or verify a standalone producer package.
---

# Port an existing engine

Find the [runtime producer](https://github.com/Project-Shinkirou/shinki-metadata/tree/main/engines/producers) and work in its repository. A standalone v2 implementation of a known family needs no Manager inventory entry or rebuild. Verify the package through an unchanged Manager. Use the [organization fork layout](../shinkiemu-upstream/SKILL.md#organization-fork-layout) for third-party engines. Keep the upstream tracking branch clean and put CoreKit integration on shinki. Prefer upstream public APIs within that branch to minimize the patch set. Follow the [CoreKit producer CI rules](../shinkiemu-maintenance/references/release-acceptance.md#corekit-producer-ci).

## Execution and completion

For implementation requests, keep working through the entire agreed scope in the current turn, even without Goal. Use `commentary` for the baseline and batch updates. Immediately [continue with the next actionable item](../shinkiemu-new-core/references/coverage-audit.md#iterate) after each update. Never use `final` to hand off unfinished work to a future turn or automatic restart.

For full reconstruction, resolve every applicable instruction, branch and subsystem across the selected variants. If the user defers tests until implementation is complete, finish implementation first, then run the deferred checks automatically unless prohibited. Fix discrepancies and repeat affected checks.

Before `final`, reconcile the requested outcome with the coverage records. Finish only when the requested scope is complete, the user stops or pauses work, or every remaining item requires unavailable evidence, access or a user decision. Identify blockers and outstanding verification explicitly. Respect narrower requests such as audit only.

Keep the [current checkpoint](../shinkiemu-new-core/references/coverage-audit.md#resume-after-compaction) in the producer's coverage records. After compaction, reconcile it with the working tree and resume the next action. Read only relevant source ranges and evidence unless the scope requires a wider review.

## Before implementation

1. Follow the [shared audit](../shinkiemu-new-core/references/coverage-audit.md). On a first port analyze samples independently before grouping. Confirm selection across different engines or incompatible VMs. Trace all relevant paths for new capabilities and affected paths and callers for fixes.
2. Apply the [adapter audit](references/adapter-audit.md) to distinguish original behavior, upstream support and adapter gaps. Record the [instruction and branch baseline](../shinkiemu-new-core/references/coverage-tables.md) in the producer repository. Report findings and order the work before coding.
3. Review [core and SDK responsibilities](../../../docs/en/core-development.md#share-mechanisms-keep-policy-in-the-core). Map upstream host calls to existing SDK or RoukakuEngine facilities. Keep the upstream VM in control of input consumption, waits, choices and saves. Flag any adapter that changes their order or timing.

## Port and verify

Apply the [Manager capability rules](../../../AGENTS.md#manager-capabilities). Trace where the upstream renderer still exposes individual assets, scene commands and internal resolution controls. Use those interfaces through CoreKit where available. If the adapter receives only finished frames, document that boundary and [verify the available paths and fallbacks](../shinkiemu-new-core/references/behavior-validation.md#manager-services).

Preserve upstream formats, profiles and save semantics. Identify engine characteristics at `probe` and `open`. Obtain release data from original files or release-bound metadata and recipes. Use [shinkiemu-upstream](../shinkiemu-upstream/SKILL.md) for portable fixes and contributor attribution.

Proceed in batches, updating coverage and following the requested test schedule for [behavior validation](../shinkiemu-new-core/references/behavior-validation.md) on every affected sample. Exercise the packaged adapter through Manager. For registration or publication use the [build guide](../../../docs/en/build-and-release.md) and [release checklist](../shinkiemu-maintenance/references/release-acceptance.md), including redistribution terms and corresponding source.
