---
name: shinkiemu-maintenance
description: Use for ShinkiEMU Manager builds, signing, packaging, release ownership and headless acceptance.
---

# ShinkiEMU maintenance

Read [the release runbook](../../../docs/en/release-runbook.md) before packaging or publishing and [the headless guide](../../../docs/en/headless.md) for acceptance commands. Use the caller workflow and actual commit to identify which checks ran. Capture verification at the consumer boundary and record any platform that could only be build-tested.

Coordinate the Mac build slot and release ownership before publishing. Keep prior public tags and assets immutable. For external producer updates, verify upstream identity separately from the adapter pin and agree on the next release sequence before publishing.
