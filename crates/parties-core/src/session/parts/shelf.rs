//! The faces a session had and does not show. A server that starts anew names
//! its plugins one after the other as they run again, and each has its face at
//! once then: nothing is read or fetched for it, so it costs no pace.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::limits::{KEPT_FACE_BYTES, MAX_KEPT_FACES};
use crate::parts::{PartName, PluginFace};

/// The last face each plugin had before the one it shows, or before it went. The
/// one that was put here longest ago makes room.
pub(super) struct Shelf {
    faces: VecDeque<(String, Arc<PluginFace>)>,
    most_bytes: usize,
}

impl Default for Shelf {
    fn default() -> Self {
        Self::with_room(KEPT_FACE_BYTES)
    }
}

impl Shelf {
    fn with_room(most_bytes: usize) -> Self {
        Self {
            faces: VecDeque::new(),
            most_bytes,
        }
    }

    pub fn put(&mut self, plugin: String, face: Arc<PluginFace>) {
        self.faces.retain(|(had, _)| *had != plugin);
        self.faces.push_back((plugin, face));
        while self.faces.len() > MAX_KEPT_FACES || self.held_bytes() > self.most_bytes {
            self.faces.pop_front();
        }
    }

    /// The face with this name, which is not here any more then.
    pub fn take(&mut self, name: &PartName) -> Option<Arc<PluginFace>> {
        let is_it = |(plugin, face): &(String, Arc<PluginFace>)| {
            *plugin == name.plugin && *face.sha512() == name.sha512
        };
        let at = self.faces.iter().position(is_it)?;
        self.faces.remove(at).map(|(_, face)| face)
    }

    fn held_bytes(&self) -> usize {
        self.faces.iter().map(|(_, face)| face.held_bytes()).sum()
    }
}

#[cfg(test)]
mod tests {
    use parties_plugin_api::{Face, Package};
    use parties_testkit::TestPlugin;

    use super::*;
    use crate::parts::PartKind;

    fn face(mark: u8) -> Arc<PluginFace> {
        let package = TestPlugin::new("org.example.p", "1.0.0").pack();
        let package = Package::read(&package).expect("a package");
        let face = Face::read(package.parts().face.bytes()).expect("a face");
        Arc::new(PluginFace::new(face, [mark; 64]))
    }

    fn name(plugin: &str, face: &PluginFace) -> PartName {
        PartName {
            plugin: plugin.to_owned(),
            kind: PartKind::Face,
            sha512: *face.sha512(),
        }
    }

    #[test]
    fn the_last_face_of_each_plugin_is_here_and_the_oldest_makes_room() {
        let mut shelf = Shelf::default();
        let faces: Vec<_> = (0..=MAX_KEPT_FACES as u8).map(face).collect();
        let id = |at: usize| format!("org.example.p{at}");
        for (at, face) in faces[..MAX_KEPT_FACES].iter().enumerate() {
            shelf.put(id(at), Arc::clone(face));
        }
        // Another one of the same plugin takes no more room.
        shelf.put(id(1), Arc::clone(&faces[MAX_KEPT_FACES]));
        assert!(shelf.take(&name(&id(1), &faces[1])).is_none());
        assert!(shelf.take(&name(&id(0), &faces[0])).is_some());
        assert!(
            shelf.take(&name(&id(0), &faces[0])).is_none(),
            "it is taken"
        );
        assert!(shelf.take(&name("another", &faces[2])).is_none());
        shelf.put(id(0), Arc::clone(&faces[0]));
        shelf.put("one more".to_owned(), Arc::clone(&faces[0]));
        assert_eq!(shelf.faces.len(), MAX_KEPT_FACES);
        assert!(shelf.take(&name(&id(2), &faces[2])).is_none());
        assert!(shelf.take(&name(&id(3), &faces[3])).is_some());
    }

    #[test]
    fn they_have_so_many_bytes_together() {
        let face = face(1);
        let bytes = face.held_bytes();
        // Its icon and its texts, and where each of these begins.
        assert!(bytes > face.icon().len());
        let ids = ["a", "b", "c"];
        for (room, stay) in [(3 * bytes, &ids[..]), (3 * bytes - 1, &ids[1..])] {
            let mut shelf = Shelf::with_room(room);
            for id in ids {
                shelf.put(id.to_owned(), Arc::clone(&face));
            }
            let here: Vec<_> = shelf.faces.iter().map(|(id, _)| &id[..]).collect();
            assert_eq!(here, stay);
        }
    }
}
