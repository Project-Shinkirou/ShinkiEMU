//! Library roots, removed games, pinned releases, and small Manager state.

use std::{
    path::{Component, Path},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};

use super::{
    Library, LibraryError, MAX_LOCATION_BYTES, MAX_METADATA_BYTES, MAX_TITLE_CHARS, validate_id,
};

const MAX_RELEASE_ID_CHARS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryRoot {
    pub path: String,
    pub added_at_unix_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcludedGame {
    pub game_id: String,
    pub title: String,
    pub location: String,
    pub excluded_at_unix_ms: i64,
}

/// The VNDB release pinned for one installed copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameRelease {
    pub release_id: String,
    /// Release title that tells copies of one work apart; empty for pins
    /// stored before schema 7.
    pub title: String,
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn validate_root(path: &str) -> Result<(), LibraryError> {
    let parsed = Path::new(path);
    if path.is_empty()
        || path.len() > MAX_LOCATION_BYTES
        || path.contains('\0')
        || !(parsed.is_absolute() || android_tree_root(path))
        || parsed
            .components()
            .any(|component| matches!(component, Component::CurDir | Component::ParentDir))
    {
        return Err(LibraryError::InvalidLocation);
    }
    Ok(())
}

fn android_tree_root(path: &str) -> bool {
    if !cfg!(any(target_os = "android", test)) {
        return false;
    }
    let Some((authority, tree)) = path
        .strip_prefix("content://")
        .and_then(|uri| uri.split_once("/tree/"))
    else {
        return false;
    };
    !authority.is_empty()
        && authority
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        && !tree.is_empty()
        && !tree.contains(['/', '?', '#'])
        && !matches!(tree, "." | "..")
}

fn validate_release_id(release_id: &str) -> Result<(), LibraryError> {
    let digits = release_id
        .strip_prefix('r')
        .ok_or(LibraryError::InvalidReleaseId)?;
    if digits.is_empty()
        || release_id.len() > MAX_RELEASE_ID_CHARS
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(LibraryError::InvalidReleaseId);
    }
    Ok(())
}

pub(super) fn write_app_state<T: Serialize + ?Sized>(
    connection: &Connection,
    key: &str,
    value: &T,
) -> Result<(), LibraryError> {
    validate_id(key)?;
    let encoded = serde_json::to_string(value).map_err(|_| LibraryError::Serialization)?;
    if encoded.len() > MAX_METADATA_BYTES {
        return Err(LibraryError::Settings);
    }
    connection.execute(
        "INSERT INTO app_state(key, value_json) VALUES(?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json",
        params![key, encoded],
    )?;
    Ok(())
}

impl Library {
    pub fn library_roots(&self) -> Result<Vec<LibraryRoot>, LibraryError> {
        let mut statement = self
            .connection
            .prepare("SELECT path, added_at_unix_ms FROM library_root ORDER BY path")?;
        let roots = statement
            .query_map([], |row| {
                Ok(LibraryRoot {
                    path: row.get(0)?,
                    added_at_unix_ms: row.get(1)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(roots)
    }

    /// Add a canonical absolute root. Returns `false` when it is already present.
    pub fn add_library_root(&mut self, path: &str) -> Result<bool, LibraryError> {
        validate_root(path)?;
        let inserted = self.connection.execute(
            "INSERT INTO library_root(path, added_at_unix_ms) VALUES(?1, ?2)
             ON CONFLICT(path) DO NOTHING",
            params![path, now_unix_ms()],
        )?;
        Ok(inserted > 0)
    }

    pub fn remove_library_root(&mut self, path: &str) -> Result<bool, LibraryError> {
        let removed = self
            .connection
            .execute("DELETE FROM library_root WHERE path=?1", [path])?;
        Ok(removed > 0)
    }

    /// Hide a game from the library and from later scans until restored.
    pub fn exclude_game(&mut self, game_id: &str) -> Result<(), LibraryError> {
        validate_id(game_id)?;
        if self.game(game_id)?.is_none() {
            return Err(LibraryError::GameNotFound);
        }
        self.connection.execute(
            "INSERT INTO excluded_game(game_id, excluded_at_unix_ms) VALUES(?1, ?2)
             ON CONFLICT(game_id) DO NOTHING",
            params![game_id, now_unix_ms()],
        )?;
        Ok(())
    }

    pub fn restore_game(&mut self, game_id: &str) -> Result<bool, LibraryError> {
        validate_id(game_id)?;
        let restored = self
            .connection
            .execute("DELETE FROM excluded_game WHERE game_id=?1", [game_id])?;
        Ok(restored > 0)
    }

    pub fn excluded_games(&self) -> Result<Vec<ExcludedGame>, LibraryError> {
        let mut statement = self.connection.prepare(
            "SELECT game.game_id, COALESCE(game.user_title, game.title), game.location,
                    excluded.excluded_at_unix_ms
             FROM excluded_game AS excluded
             JOIN library_game AS game ON game.game_id=excluded.game_id
             ORDER BY COALESCE(game.user_title, game.title) COLLATE NOCASE, game.game_id",
        )?;
        let games = statement
            .query_map([], |row| {
                Ok(ExcludedGame {
                    game_id: row.get(0)?,
                    title: row.get(1)?,
                    location: row.get(2)?,
                    excluded_at_unix_ms: row.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(games)
    }

    pub fn game_release(&self, game_id: &str) -> Result<Option<GameRelease>, LibraryError> {
        validate_id(game_id)?;
        self.connection
            .query_row(
                "SELECT release_id, title FROM game_release WHERE game_id=?1",
                [game_id],
                |row| {
                    Ok(GameRelease {
                        release_id: row.get(0)?,
                        title: row.get(1)?,
                    })
                },
            )
            .optional()
            .map_err(LibraryError::from)
    }

    /// Pin a VNDB release (`r<decimal>`) for a game; `None` clears the pin.
    /// Each installed copy keeps its own pin, even when copies share a work.
    pub fn set_game_release(
        &mut self,
        game_id: &str,
        release: Option<&GameRelease>,
    ) -> Result<(), LibraryError> {
        validate_id(game_id)?;
        let Some(release) = release else {
            self.connection
                .execute("DELETE FROM game_release WHERE game_id=?1", [game_id])?;
            return Ok(());
        };
        validate_release_id(&release.release_id)?;
        if release.title.chars().count() > MAX_TITLE_CHARS || release.title.contains('\0') {
            return Err(LibraryError::InvalidTitle);
        }
        if self.game(game_id)?.is_none() {
            return Err(LibraryError::GameNotFound);
        }
        self.connection.execute(
            "INSERT INTO game_release(game_id, release_id, title) VALUES(?1, ?2, ?3)
             ON CONFLICT(game_id) DO UPDATE SET
                release_id=excluded.release_id,
                title=excluded.title",
            params![game_id, release.release_id, release.title],
        )?;
        Ok(())
    }

    pub fn app_state<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>, LibraryError> {
        validate_id(key)?;
        let raw: Option<String> = self
            .connection
            .query_row(
                "SELECT value_json FROM app_state WHERE key=?1",
                [key],
                |row| row.get(0),
            )
            .optional()?;
        raw.map(|raw| serde_json::from_str(&raw).map_err(|_| LibraryError::Settings))
            .transpose()
    }

    pub fn set_app_state<T: Serialize + ?Sized>(
        &mut self,
        key: &str,
        value: &T,
    ) -> Result<(), LibraryError> {
        write_app_state(&self.connection, key, value)
    }

    pub fn remove_app_state(&mut self, key: &str) -> Result<(), LibraryError> {
        validate_id(key)?;
        self.connection
            .execute("DELETE FROM app_state WHERE key=?1", [key])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GameRecord;

    fn library_with(ids: &[&str]) -> Library {
        let mut library = Library::in_memory().unwrap();
        for id in ids {
            library
                .add_game(&GameRecord {
                    game_id: (*id).into(),
                    title: format!("Title {id}"),
                    user_title: None,
                    location: format!("location-{id}"),
                    family_id: None,
                    content_fingerprint: None,
                    added_at_unix_ms: 1,
                })
                .unwrap();
        }
        library
    }

    #[test]
    fn library_roots_are_unique_absolute_paths() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().to_str().unwrap().to_owned();
        let mut library = Library::in_memory().unwrap();
        assert!(library.add_library_root(&root).unwrap());
        assert!(!library.add_library_root(&root).unwrap());
        let roots = library.library_roots().unwrap();
        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0].path, root);
        assert!(roots[0].added_at_unix_ms > 0);
        let parent = format!("{root}{}..", std::path::MAIN_SEPARATOR);
        for invalid in ["", "relative/games", parent.as_str()] {
            assert!(matches!(
                library.add_library_root(invalid),
                Err(LibraryError::InvalidLocation)
            ));
        }
        let long = format!("{root}{}", "a".repeat(MAX_LOCATION_BYTES));
        assert!(library.add_library_root(&long).is_err());
        assert!(library.remove_library_root(&root).unwrap());
        assert!(!library.remove_library_root(&root).unwrap());
        assert!(library.library_roots().unwrap().is_empty());
    }

    #[test]
    fn repeated_android_tree_selection_keeps_one_reference_across_reopen() {
        let data = tempfile::tempdir().unwrap();
        let database = data.path().join("library.db");
        let root = "content://com.android.externalstorage.documents/tree/primary%3AGames";
        {
            let mut library = Library::open(&database).unwrap();
            assert!(library.add_library_root(root).unwrap());
            assert!(!library.add_library_root(root).unwrap());
            assert!(
                library
                    .add_library_root("content://cloud.docs/tree/token/document/child")
                    .is_err()
            );
        }
        let mut library = Library::open(&database).unwrap();
        assert_eq!(library.library_roots().unwrap()[0].path, root);
        assert!(!library.add_library_root(root).unwrap());
        assert!(library.remove_library_root(root).unwrap());
        assert!(library.library_roots().unwrap().is_empty());
    }

    #[test]
    fn excluded_game_is_hidden_from_snapshot_and_restorable() {
        let mut library = library_with(&["g1", "g2"]);
        library.exclude_game("g1").unwrap();
        library.exclude_game("g1").unwrap();
        let snapshot = library.library_snapshot().unwrap();
        assert_eq!(
            snapshot
                .games
                .iter()
                .map(|game| game.game_id.as_str())
                .collect::<Vec<_>>(),
            ["g2"]
        );
        let excluded = library.excluded_games().unwrap();
        assert_eq!(excluded.len(), 1);
        assert_eq!(excluded[0].game_id, "g1");
        assert_eq!(excluded[0].title, "Title g1");
        assert_eq!(excluded[0].location, "location-g1");
        assert!(matches!(
            library.exclude_game("absent"),
            Err(LibraryError::GameNotFound)
        ));

        assert!(library.restore_game("g1").unwrap());
        assert!(!library.restore_game("g1").unwrap());
        assert!(library.excluded_games().unwrap().is_empty());
        assert_eq!(library.library_snapshot().unwrap().games.len(), 2);

        library.exclude_game("g2").unwrap();
        assert!(!library.delete_excluded_game("g1").unwrap());
        assert!(library.delete_excluded_game("g2").unwrap());
        assert!(!library.delete_excluded_game("g2").unwrap());
        assert!(library.game("g2").unwrap().is_none());
        assert!(library.game("g1").unwrap().is_some());
        assert!(library.excluded_games().unwrap().is_empty());
    }

    fn release(release_id: &str, title: &str) -> GameRelease {
        GameRelease {
            release_id: release_id.into(),
            title: title.into(),
        }
    }

    #[test]
    fn game_release_accepts_only_vndb_release_ids() {
        let mut library = library_with(&["g1", "g2"]);
        assert_eq!(library.game_release("g1").unwrap(), None);
        let pinned = release("r12345", "初回限定版");
        library.set_game_release("g1", Some(&pinned)).unwrap();
        assert_eq!(library.game_release("g1").unwrap(), Some(pinned.clone()));
        let too_long = format!("r{}", "1".repeat(64));
        for invalid in ["12345", "r", "rabc", "v123", "r12 3", too_long.as_str()] {
            assert!(matches!(
                library.set_game_release("g1", Some(&release(invalid, ""))),
                Err(LibraryError::InvalidReleaseId)
            ));
        }
        let long_title = "a".repeat(MAX_TITLE_CHARS + 1);
        for invalid in [long_title.as_str(), "bad\0title"] {
            assert!(matches!(
                library.set_game_release("g1", Some(&release("r1", invalid))),
                Err(LibraryError::InvalidTitle)
            ));
        }
        assert_eq!(library.game_release("g1").unwrap(), Some(pinned.clone()));
        assert!(matches!(
            library.set_game_release("absent", Some(&release("r1", ""))),
            Err(LibraryError::GameNotFound)
        ));
        let other = release("r12346", "");
        library.set_game_release("g2", Some(&other)).unwrap();
        library.set_game_release("g1", None).unwrap();
        assert_eq!(library.game_release("g1").unwrap(), None);
        assert_eq!(library.game_release("g2").unwrap(), Some(other));
    }
}
