# roukaku-platform iOS document picker patch

Temporary vendored copy of `roukaku-platform` with the iOS folder picker fix for
[ShinkiEMU#84](https://github.com/Project-Shinkirou/ShinkiEMU/issues/84).

Upstream change: modern `UIDocumentPickerViewController` initializers replace
deprecated `initWithDocumentTypes:inMode:`, which stopped completing folder
selection on recent iOS releases.

Remove this directory and the `[patch]` entry in the workspace `Cargo.toml`
after merging the equivalent change into
[Project-Shinkirou/RoukakuEngine](https://github.com/Project-Shinkirou/RoukakuEngine)
and bumping the `roukaku-platform` git rev.