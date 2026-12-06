//! The same drive can hold different games at the same relative path. Use an
//! opaque library location and keep the validated native path in app state.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct OpticalGame {
    pub(super) volume: OpticalVolume,
    pub(super) path: PathBuf,
}

pub(super) fn is_optical(location: &str) -> bool {
    location.starts_with("optical:")
}

pub(super) fn game_location(volume: &OpticalVolume, path: &Path) -> Result<String, String> {
    let path = path.to_str().ok_or("SHINKI_EMU_GAME_PATH_UTF8")?;
    let identity = volume.identity();
    Ok(format!("optical:{}", sha256_id(&format!("{}:{identity}{path}", identity.len()))))
}

impl ShinkiEmuManagerController {
    pub(super) fn bind_scanned_optical_game(
        &mut self,
        mut game: GameRecord,
        volume: &OpticalVolume,
        path: &Path,
    ) -> Result<GameRecord, String> {
        game.location = game_location(volume, path)?;
        game.game_id = format!("game-{}", &game.location["optical:".len()..]);
        if dunce::simplified(path) == volume.root
            && let Some(label) = volume.label.as_ref().filter(|label| !label.trim().is_empty())
        {
            game.title.clone_from(label);
        }
        self.remember_optical_game(&game, volume, path)?;
        Ok(game)
    }

    pub(super) fn scan_optical_game_path<'a>(&'a self, location: &str, volume: &OpticalVolume) -> Option<&'a str> {
        let binding = self.optical_games.get(location)?;
        if binding.volume.root != volume.root || binding.volume.identity() != volume.identity() {
            return None;
        }
        binding.path.to_str()
    }

    fn remember_optical_game(&mut self, game: &GameRecord, volume: &OpticalVolume, path: &Path) -> Result<(), String> {
        if self.optical_games.contains_key(&game.location) {
            return Ok(());
        }
        let binding = OpticalGame { volume: volume.clone(), path: path.to_owned() };
        self.library.set_app_state(&game.location, &binding).map_err(|error| error.to_string())?;
        self.optical_games.insert(game.location.clone(), binding);
        Ok(())
    }

    pub(super) fn available_optical_game(&self, game: &GameRecord) -> Option<&OpticalGame> {
        self.optical_games.get(&game.location).filter(|binding| {
            self.opened_optical.get(&binding.volume.root)
                .is_some_and(|current| current.identity() == binding.volume.identity())
        })
    }

    pub(super) fn validate_optical_launch(&mut self, game: &GameRecord) -> Result<Option<OpticalGame>, String> {
        if !is_optical(&game.location) {
            return Ok(None);
        }
        let binding = self.available_optical_game(game).cloned().ok_or(OPTICAL_MEDIA_UNAVAILABLE)?;
        if let Err(error) = binding.volume.validate() {
            self.opened_optical.remove(&binding.volume.root);
            return Err(error);
        }
        Ok(Some(binding))
    }
}
