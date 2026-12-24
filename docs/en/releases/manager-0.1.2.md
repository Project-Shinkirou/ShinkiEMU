---
title: ShinkiEMU Manager 0.1.2
description: In-game filter performance overlay, panel motion, Android seamless rotation, and dedicated core details.
---

# ShinkiEMU Manager 0.1.2

- Enable the in-game performance overlay from the video filter menu. It shows the game and filter output frame rates and CPU and GPU timings for individual filter stages.
- Bottom sheets and desktop side panels animate when they open and close. Page, dialog, and expansion animations follow the reduce motion setting.
- Android requests seamless rotation. The app displays a black frame while the native buffer and layout sizes differ, then resumes the game at its original aspect ratio.
- Dismissed game notifications release their screen space. Game settings load and save against the selected core. Unsupported window decoration and pointer requests log a warning and let the game continue.
- The cores page opens details in a separate panel. A missing core opens the list filtered by the game's engine. The interface uses system fonts first, with bundled CJK fonts available when needed.

This release includes Windows x64, Linux x64, universal macOS, Android, and OpenHarmony packages. The Android APK uses the production signing certificate. This release skips the iOS build.
