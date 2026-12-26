---
name: shinkiemu-maintenance
description: Use for ShinkiEMU Manager builds, signing, packaging, MCP setup and interaction, headless acceptance, producer pin updates and verifying Manager or core releases through delivery.
---

# ShinkiEMU maintenance

Choose checks for the affected component and targets from the [build guide](../../../docs/en/build-and-release.md). Build each core in its owning repository. For ABI or packaging changes, verify the actual artifact through Manager. Use the [headless guide](../../../docs/en/headless.md) for commands and [shinkiemu-community](../shinkiemu-community/SKILL.md) for player diagnostics.

For interactive play or testing, use the [MCP guide](references/mcp.md). Manager and standalone Headless expose the same tools. Verify the selected binary supports `mcp` before giving configuration instructions.

For packaging, producer updates or publication follow the [release runbook](../../../docs/en/release-runbook.md) and [release checklist](references/release-acceptance.md). Separate the upstream revision, reviewed producer pin and actual artifact identity. Respect [ownership and CI rules](../../../AGENTS.md). Coordinate shared Mac capacity when used. Release authorization is separate from issue submission.

Report the last confirmed delivery stage, observed runtime evidence and remaining gaps by target. Full sample reconstruction has [separate acceptance criteria](../shinkiemu-new-core/references/behavior-validation.md).

## Diagnose missing platforms

- For missing packages, record the fork default branch, adapter SHA, Actions enablement, registered workflow, trigger, run URL and first failed or cancelled job. Inspect the actual matrix JSON, artifact names and upload setting. A green read-only check can intentionally upload nothing.
- Compare the latest accepted version per target against release assets, signed-host inputs, v3 entries and the live portal. Distinguish missing builds, stale records and display filtering. Preserve working packages during migrations. Test candidate-to-release transitions and multiple logical cores without plugin-specific presentation branches.
- For Web verify the producer entry point, granted file access, persistent saves, bounded input and frame progress, worker/thread requirements, clocked PCM and shutdown. Exercise the packaged result in the browser host. Record the toolchain, tested sample and exact failing stage for omitted targets. Never mark a native matrix or a WASM compile as browser acceptance.
