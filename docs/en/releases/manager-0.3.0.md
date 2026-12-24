---
title: ShinkiEMU Manager 0.3.0
description: Multi-keyword search & filtering, 45 classic visual novel engine detectors, and stability fixes.
---

# ShinkiEMU Manager 0.3.0

- Upgraded search and filtering across the library, Cores, and Patch pages: multi-term AND search across titles, aliases, localized titles, developers, tags, folder names, engine families, cores, and VNDB/release IDs; library filters by engine, playability, compatibility, metadata link status, and play status; active filter badges and one-click reset.
- Added search and an "Updates available" filter to the Cores page, plus full-field search and VNDB link-status filtering to Patch step 1.
- Expanded Manager's engine recognition by 45 classic visual novel engines (86 recognized families total).
- Games now fit to the window by default.
- Fixed a Windows exit crash (`STATUS_ACCESS_VIOLATION` in `nvoglv64.dll` during process exit after running a game), restored console stdout logging for desktop release builds, fixed compatibility report URL autofill fields, and repaired credential and self-update checks.

This release includes Windows x64, Linux x64, universal macOS, Android, iOS device sideload, and OpenHarmony packages. The Android APK uses the production signing certificate. The signed iOS and OpenHarmony packages ship without native cores.
