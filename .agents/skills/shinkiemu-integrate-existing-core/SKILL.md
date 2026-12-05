---
name: shinkiemu-integrate-existing-core
description: Use for adapting and publishing an existing engine in a standalone ShinkiEMU producer repository.
---

# Port an existing engine

For a first port or new capability, trace the upstream execution path and scope acceptance before implementation. For routine fixes, audit the affected behavior and consumer. Preserve upstream format and save compatibility. Probe engine characteristics and obtain per-release data from original files or release-bound metadata and recipes.

Keep upstream fixes separate from adapter changes. Verify the actual artifact from each declared supported target where possible. Review redistribution terms and source correspondence before publishing. Use the [Manager build guide](../../../docs/en/build-and-release.md) for producer registration.
