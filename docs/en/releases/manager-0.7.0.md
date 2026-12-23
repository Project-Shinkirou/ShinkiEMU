# ShinkiEMU Manager 0.7.0

Back up settings and saves before updating. CoreKit ABI v4 layout 2 is unchanged. iOS and OpenHarmony ship as base packages with no cores. Use the separate assembly and signing workflow for those platforms.

Open the [Web Manager](https://project-shinkirou.github.io/shinkiemu/manager/stable/) and install cores from the catalog. Existing compatible installations and saves remain on the same origin. The new host reports consumed audio frames and acknowledges single-file writes. Cores that require these services need 48 kHz audio enabled. Removing a portable upgrade reveals the previous compatible installation if present.

Threaded cores also require cross-origin isolation and SharedArrayBuffer. Use a current desktop Chrome or Edge. If isolation is unavailable, ordinary cores can still run on otherwise compatible browsers. Safari has not been tested. Public covers are requested without cross-origin credentials. Build and synthetic checks do not establish game compatibility.
