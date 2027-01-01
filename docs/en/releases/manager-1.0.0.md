# ShinkiEMU Manager 1.0.0

[简体中文](../../zh-cn/releases/manager-1.0.0.md) · [日本語](../../ja/releases/manager-1.0.0.md)

## For players

- Find the right VNDB release by language, platform, publisher or release ID. Use the Official, Patch and Steam filters to narrow the list. Manager can match a completed Steam installation to VNDB using its AppID.
- On the native Manager’s Patches page, install a verified `config.toml` for the selected game, release and core. Manager asks for confirmation and preserves existing files.
- Browse a game's resources from the library when its core supports the virtual file system. Expand folders, resize the preview panes and change the text encoding for preview. The encoding setting leaves exported files untouched.
- Try your translation settings on a sample before starting a game.
- Scan a Siglus game from its installation folder. Manager also recognizes more KID and Musica layouts and can identify extracted STCM2L game folders. Recognition alone does not guarantee that a game will run.

## For contributors

Headless can now drive the live Manager and test translation settings. Headless and MCP share native extension, caption and translation services. Both can present GPU scenes with supported cores and hardware.

When you [share a compatibility report](../community-guide.md), include the exact release, platform, core version and the point you reached. A reproducible startup failure is useful too.

Back up your saves and settings before upgrading. Manager and engine cores ship separately. The iOS and OpenHarmony base packages require core assembly and signing.
