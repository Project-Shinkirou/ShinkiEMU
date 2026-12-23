# ShinkiEMU Manager 0.6.3

**Install matching cores before switching.** Manager 0.6.3 requires CoreKit ABI v4 layout 2. Earlier experimental v4 binaries are incompatible. Keep Manager 0.5.0 and its v3 cores for titles that need them. Back up saves and settings before upgrading.

Core features, extensions and host services are negotiated by name and version. Install the matching core for each platform. The iOS and OpenHarmony packages ship without native cores and use their separate assembly and signing procedures.

ShinkiEMU CMVS 0.1.0 and the [cmvs-rs fork](https://github.com/Project-Shinkirou/cmvs-rs/releases/tag/snapshot-7887d98425ad-shinki-6) are separate implementations with independent settings and saves. The fork uses the untagged upstream commit `7887d98425ad15e22f993111d293fbc7a41ab54c`. The [art3m1s-core fork](https://github.com/Project-Shinkirou/art3m1s-core/releases/tag/snapshot-eead53799b3a-shinki-17) uses untagged upstream commit `eead53799b3add392d8acd7a6f15a26e59147330`. Both tags belong to Project-Shinkirou.

ShinkiEMU CMVS and Musica now use stable version 0.1.0. Build checks and synthetic samples do not establish compatibility with additional games.
