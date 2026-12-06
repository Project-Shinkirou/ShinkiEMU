---
name: shinkiemu-new-core
description: Use when implementing a new standalone engine core with ShinkiEMU CoreKit.
---

# New ShinkiEMU core

Start from the [example core](../../../Source/Examples/shinki-emu-tilefix) and the [ABI contract](../../../docs/en/core-abi.md). Verify the package through Manager with real content on declared targets.

Identify engine traits at probe/open. Load per-work data from original files or release-bound metadata and recipes. Preserve upstream save semantics and exercise real save/load and scene transitions. Use synthetic or redistributable fixtures for regression coverage.
