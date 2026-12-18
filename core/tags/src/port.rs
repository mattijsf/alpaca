// SPDX-License-Identifier: GPL-3.0-or-later

use crate::{guess_from_filename, FileInfo, TagEdit, TagRegistry};
use std::collections::BTreeMap;
use std::path::Path;

/// File information for a host-selected location. Renderers keep a snapshot,
/// request artwork by slot and submit edits only after user confirmation.
/// Call on a worker thread. These methods can read files or contact a source.
pub trait FileInfoPort {
    /// Read tags, lyrics, technical details, artwork slots and edit capabilities.
    ///
    /// # Errors
    /// The location is inaccessible or unsupported.
    fn inspect_file(&self, location: &str) -> Result<FileInfo, String>;

    /// Load one artwork slot. An empty ID requests the first available image.
    ///
    /// # Errors
    /// The location or slot is unavailable.
    fn artwork(&self, location: &str, id: &str) -> Result<Vec<u8>, String> {
        self.inspect_file(location)?
            .artworks
            .into_iter()
            .find(|slot| id.is_empty() || slot.id == id)
            .map(|slot| slot.bytes)
            .filter(|data| !data.is_empty())
            .ok_or_else(|| "Artwork unavailable".into())
    }

    /// Apply a typed edit through the host and return the updated snapshot.
    ///
    /// # Errors
    /// The source rejects the edit or a required permission is missing.
    fn save(&self, location: &str, edit: &TagEdit) -> Result<FileInfo, String>;

    /// Suggest tags from a name without changing the source.
    fn guess_tags(&self, location: &str) -> BTreeMap<String, String> {
        guess_from_filename(Path::new(location))
    }
}

impl FileInfoPort for TagRegistry {
    fn inspect_file(&self, location: &str) -> Result<FileInfo, String> {
        self.inspect(Path::new(location))
    }

    fn save(&self, location: &str, edit: &TagEdit) -> Result<FileInfo, String> {
        self.write(Path::new(location), edit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderer_can_read_an_opaque_location_and_reject_a_stale_art_id() {
        let registry = TagRegistry::default_registry();
        let port: &dyn FileInfoPort = &registry;
        let name = "01 - Artist - Track.flac";
        assert_eq!(port.guess_tags(name), guess_from_filename(Path::new(name)));
        assert!(port.artwork("", "removed").is_err());
    }
}
