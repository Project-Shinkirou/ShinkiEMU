# ShinkiEMU

Manager and the engine cores ship independently. Use the current producer pins in `build/core-producers.toml`. Check a core in its own repository and verify the artifact through Manager's consumer path for any ABI or packaging change.

Choose validation for the affected component and its declared targets. Record unsupported or untested cases with their actual reason. Release acceptance requires real game opens and rendering evidence when a core can run them.

Keep user saves and original game data intact. Coordinate ownership before publishing a release, moving distribution metadata, or writing to an organization fork.
