---
name: shinkiemu-upstream
description: Use for third-party ShinkiEMU core fixes, upstream PR routing, fork synchronization and preserving contributor credit when forwarding patches.
---

# Contribute a portable fix

Identify the original repository from [core inventory](../../../build/cores.toml), the [reviewed producer](../../../build/core-producers.toml), remotes and history. Verify actual bases and branches. Check existing work, license, contribution rules, AI policy and any CLA or DCO requirements before preparing a submission.

## Find the owner

Compare standalone upstream and the Manager-loaded artifact with equivalent inputs, configuration and versions where available. Record gaps. Failure to run upstream is not proof of an adapter bug.

- General script, resource, rendering or save fixes belong upstream. Discuss new embedding APIs before a large redesign.
- CoreKit glue, host integration and producer packaging belong to the adapter repository. Shared ABI changes belong to ShinkiEMU-CoreKit. Scanning and core selection belong to Manager.
- Release-specific data or recipes belong to shinki-metadata. Use shinkiemu-patch for recipes.

Split mixed fixes into independently reviewable changes. Base upstream work on clean upstream history without adapter or CI baggage. Test the native regression and the real producer artifact through Manager, reporting exact targets and gaps.

## Organization fork layout

- For a third-party engine use the Project-Shinkirou fork. Mirror upstream main (or the actual upstream branch such as master) without downstream commits. Base shinki on a reviewed upstream commit. Keep the adapter, CoreKit producer, packaging, downstream fixes and release workflows on shinki. Use public library APIs where available. Creating a separate wrapper repository or embedding the whole upstream as a submodule requires an explicit exception.
- Before migrating, compare the fork parent, upstream tip, actual merge base and adapter changes. Check the producer assignment, attribution, pinned revisions, tag ancestry gate, CI triggers, release URLs, save IDs and portal links. A tracking branch can be behind the tip without containing any adapter changes. The repository default may be the adapter branch when required by release checks.
- Standardize active adapters on lowercase `shinki` so rebase tooling can use one branch across forks. Preserve the upstream branch's exact name. Audit active PRs, CI and release jobs before renaming. For an authorized migration, preserve historical heads under archive names when they conflict with `shinki` (Git cannot store both `shinki` and `shinki/release`). Update active CI and attribution references together. Verify ancestry and old tag identities afterward. Do not change historical receipts, move release tags, force-reset branches or make private candidates public without explicit authorization.

## Sync a fork

Compare the current upstream base, proposed revision and downstream changes before merging. For each local patch identify its owner and origin, then decide whether to keep, adapt or retire it. Verify an upstream replacement by diff and the original regression case, including partial or squashed fixes. Keep unresolved changes traceable and preserve published history.

Check API, dependency, profile and save-format changes against the same inputs before and after synchronization. Test old saves on copies. Use the [adapter comparison](../shinkiemu-integrate-existing-core/references/adapter-audit.md) for divergent results. Coordinate organization fork writes and reviewed pin changes under [repository rules](../../../AGENTS.md).

Before handing off a synced fork for release, follow [Core release versions](../../../AGENTS.md#core-release-versions). Record the nearest included stable tag and the ancestry or import evidence against the exact upstream commit. For a rolling source, record the agreed base and commit.

## Preserve credit

Prefer submission by the contributor. Offer maintainer forwarding when requested. Prepare a draft in the target project's language with origin links, reproduction, checks and any required AI disclosure. Respect policies restricting AI work. If blocked, explain what can be shared instead.

For forwarding, inspect source commits and public identity preferences. Prefer `git cherry-pick -x` for portable commits and verify origin links after conflict resolution. Keep Git Author distinct from Committer and PR opener. Put maintainer changes in separate commits where practical. Preserve valid attribution and sign-offs. Never invent signatures, consent, DCO certification or authorship from tool use.

Credit actual co-authors with their approved identity. Credit reporting and testing separately with permission. Review the final diff, author emails and trailers before forwarding or squashing. Flag potential loss of attribution and avoid promising GitHub credit. Follow [community routing](../../../AGENTS.md) before publishing.
