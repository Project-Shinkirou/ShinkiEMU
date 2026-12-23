# Bootstrap recognition

The native scanner and the Web tree provider call the same bounded detection
rules. Cache revision 15 invalidates older native probe results. Rescan existing
library entries to apply the rules. A scan does not change saves or packages.

A family match is evidence for selecting a core. A directory can have several
matches. Keep them separate and let the user choose. Missing or contradictory
evidence may leave a directory unknown. A recognized family can have no installed
provider. Only loading the selected package and starting the project tests
execution. No package, platform support or compatibility rating follows from a match.

## Parser references and limits

The revisions below identify the source reviewed for these rules. They are
independent of the producer list and package versions.

| Family | Bootstrap evidence | Source |
| --- | --- | --- |
| alice-system123 | 67 first-sector CRC records for ADISK.DAT (12 also require matching BDISK.DAT). Unknown fingerprints require one-based DRI sector bounds, disk A page link and initial command and leave the VM generation unspecified. | kichikuou/system3-sdl2 @ 2a2c6f836709345894d16ae1cca1caa0460de9e0, src/sys/game_id.cpp, dri.cpp and scenario.cpp |
| system35 | Up to eight scenario ALDs, three-byte sector/link tables, bounded SCO with S35x through S39x marker and entry offset. | kichikuou/xsystem35-sdl2 @ 4cabebfdfe97a0aaeffc16acb2c3db112465f5a6, src/gameresource.c, dri.c and scenario.c |
| system4 | System40.ini or AliceStart.ini names the AIN. Check VERS or AI2 header and sizes. Opaque data needs additional project metadata and remains a layout hint. | nunuhara/xsystem4 @ 5d7336a6eee927b63833bbba4c40316360238f35, src/system4.c and libsys4 @ 5fdced55735778bb5d5856041930dbbc70daba2d, src/ain.c |
| ai5win | Engine INI with MES configuration and a plausible archive index or configured loose script. An AI6WIN index takes precedence. | nunuhara/ai5-sdl2 @ 5530d045a24b7d53ef9c97626420a3bc595b0efd, src/main.c and libai5 @ 9b490c3d311ff9f8c61a9ccca9a5fd419bfd926a, src/arc/open.c |
| onscripter | Existing NScripter checks plus UTF-8 BOM in numbered text scripts. Opaque nt2/nt3 names and NSA containers alone do not establish the dialect. | YuriSizuku/OnscripterYuri @ c8d053c1af1e80900974ee184d645b1bdf03bc74, src/onsyuri/ScriptHandler.cpp |
| yuka-system | YKS001 with ordered and bounded code, index and data regions in addition to the existing YKC rule. | kesmeey/YUka-Rs @ 276b1b2bb5622379e2e64c96615d12d0dd063471, src/script.rs and docs/yks.md |
| overflow-adv2, overflow-adv3 | Both use the same DAT container. Require matching generation INI and section, project keys, and script and graphics packs. Conflicting startup INIs suppress the DAT match. | Yamato6/VNRevival @ f0b738adbc373a694d81fdcdf9bc81a470c226bd, crates/vnr-adv2 and vnr-adv3, src/ini.rs |
| overflow-mainsys, overflow-mainsystem | MainSys.ini plus a bounded 512-byte sector index (up to 128 sectors) with end sentinel, or property.cnf plus scrth module and an MZ script CMP with an in-range index. | Same VNRevival revision, crates/vnr-lpp and vnr-mainsystem, and Yamato6/VNTools-rs @ 757688d100e5195674050e1b6a35a6bd2b1a25a3, overflow-lpp and overflow-mainsystem src/pack.rs |

The overflow-mainsys ID follows the MAINSYS.INI lineage (VNRevival vnr-lpp).
It is a provisional name, distinct from the later modular MainSystem.
The existing topcat-engine rule covers sectioned TCD containers. The additional
topcat-tcd3 candidate requires an executable and TSD with matching stems and a
pack record naming a validated TCD3 archive (ASCII pack names only, up to eight
packs and eight startup lists of at most 16 KiB each). See vnr-tcd3
src/assets.rs and VNTools-rs topcat-tcd3/src/save.rs. When both families have
installed providers, the linked startup match ranks the first TCD3 choice ahead
of generic TopCat. Manual selections remain available and a saved compatible
choice takes precedence on both hosts. A TCD match alone cannot establish which
versions a particular implementation supports.
The scanner does not unpack protected data or execute game files.

Run the synthetic filesystem and relative-tree parity checks with
`cargo test --locked -j2 -p shinki-emu-probe bootstrap_tests`. These exercise
parser boundaries without launching a game or accessing audio devices.
