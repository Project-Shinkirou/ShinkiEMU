# Audit before implementation

Use this workflow for both first-party cores and upstream adapters. Keep the requested task boundary. For an audit-only request deliver the findings without starting implementation.

## Set the scope

| Task | Establish before coding |
|---|---|
| First port | All supplied samples, entry points, reachable commands, native services, UI and exit paths. Follow the grouping procedure below. |
| New capability | Every entry, branch, shared dependency, exit and restore path for that capability across applicable samples. Reuse current audit evidence. |
| Routine fix | Reproduce the mismatch where possible, trace affected paths and callers, and identify other samples sharing them. Update only the affected records. |

Work on isolated copies. Preserve the original data and saves. Use the [coverage tables](coverage-tables.md) throughout. For adapters also use the [upstream comparison](../../shinkiemu-integrate-existing-core/references/adapter-audit.md).

## First port with one or more samples

1. **Analyze every sample independently.** Identify the edition, original build, language, patches and actual game root. Trace startup, archive mounting, script entry, VM dispatch, resource decoding, native services and save identity using available source, original program, scripts and assets. Record evidence and uncertainty for each sample, including ones that cannot boot. Avoid assuming the first sample defines the rest.
2. **Classify after the individual analyses.** Compare script structure, operand decoding, dispatch, control flow, native calls, version markers and resource formats. Group by engine family and compatible VM, retaining separate versions and variants. A shared archive signature or publisher alone is weak evidence. Keep unresolved samples separate with the missing discriminator.
3. **Resolve scope before group implementation.** Present groups, members, evidence, conflicting signals, existing producers and suggested reuse. For multiple engine families or incompatible VMs, ask which groups to port and wait for that choice unless already specified. Keep compatible variants together. With one confirmed group proceed directly. Do not silently assign uncertain samples or discard them from the report.
4. **Audit each selected group, then cross-check.** Trace the complete command set and subsystem paths for that group. Build the union of observed behavior and mark each sample's applicability. Compare even identical opcode numbers for argument layout, defaults, stack effects, return values, ordered side effects, state changes, waits, resume and failure. Separate incompatible meanings. Share code only where the evidence supports it.

## Establish a baseline

Map original entry points to handlers and observable outcomes, including indirect calls, native UI, optional features, errors, cancellation, re-entry and unlock conditions. Include commands found in dispatch but absent from a particular script. Record unresolved targets and uncertain reachability. Use targeted runtime probes for questions static analysis cannot answer.

Compare each branch against the current core, SDK and host. Identify the owning layer, missing behavior, dependencies and reproduction checkpoints. Report the initial counts, blind spots and ordered work before implementing. A missing runtime sample limits verification. Continue independently analyzable work.

## Resume after compaction

- Keep one short current checkpoint per active port in the producer's existing coverage index or work log. Update it alongside batch records and before switching subsystems. Replace stale next steps while preserving dated coverage history. Respect read-only requests.
- Record the agreed scope and exclusions, test schedule, active sample and branch IDs, relevant revision and uncommitted changes, last verified result, unresolved assumptions, deferred checks, blockers and the next concrete action. Link to evidence by path, symbol or address. Keep raw traces and game data out of the checkpoint.
- On resume, read the checkpoint and relevant coverage rows first. Reconcile them with current user instructions, repository changes and the owning code. Recheck stale evidence and dependent rows. If the checkpoint is missing, reconstruct it from the coverage records and diff. Continue the next action in the same turn.
- Query large sources by symbol, caller or address range. Filter logs locally and page through diagnostics as needed. Reuse unchanged evidence by reference. Expand to adjacent paths when dependencies or contradictions require it. Preserve the full audit scope even when reading in small pieces.

## Iterate

1. Choose the next dependency or shared blocker, then variant-specific gaps. Investigate Unknown rows and inventory blind spots, implement Analyzed and Partial rows, and correct Failed cases. Revise counts when new evidence changes the inventory and preserve the previous totals.
2. Test normal and failure branches and [regress affected samples](behavior-validation.md) on the agreed schedule. When tests are deferred until reconstruction, record pending checks per sample and keep implementing. Start those checks once implementation is complete. If an external dependency blocks that transition, continue all permitted independent work.
3. Update the producer records with the coverage delta, evidence, regressions, blockers and next action. Give progress updates in `commentary` and execute the next action immediately. A successful build, a finished batch, a long context or an active Goal is never a reason to end the turn. After context compaction, resume from the records.
4. Isolate blocked rows and continue other work. Ask only for unresolved decisions that affect scope, architecture or compatibility. If nothing can proceed, identify each remaining dependency, what was tried and what would unblock it.
5. Before reporting full restoration, check inventory completeness, including unobserved paths and subsystem behavior. Require Passed evidence for every applicable branch and all requested sample regressions. Reopen discrepancies and repeat the loop. Report implementation and verification separately when the user limits testing or evidence is unavailable.
