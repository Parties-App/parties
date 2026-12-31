//! The icons of the plugins of a session, as the chat draws them.
//!
//! Nothing is asked for here: the engine has the face of every plugin of the
//! party fetched by itself, at its own pace and within its own bounds
//! (`docs/architecture/21-plugins.md` section 7), and what it has is in the
//! state of the session. A picture is made of an icon when the first message
//! that needs it is shown, once for all of them, and goes with the face: at
//! most one of `MAX_ICON_LEN` for each face the session holds.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use parties_core::{PluginFace, Plugins};
use parties_proto::bytes::Bytes;
use parties_proto::v2::Plugin;

use crate::model::{Picture, PluginPicture};

/// The icon of one plugin.
#[derive(Debug)]
struct Icon {
    file: Bytes,
    picture: OnceLock<Picture>,
}

impl Icon {
    fn new(file: Bytes) -> Self {
        let picture = OnceLock::new();
        Self { file, picture }
    }

    fn picture(&self) -> Picture {
        let picture = self
            .picture
            .get_or_init(|| Picture::from_bytes(&*self.file));
        picture.clone()
    }

    /// Whether it was made of this very file. The engine hands out the same
    /// buffer for as long as it holds a face.
    fn is_of(&self, file: &Bytes) -> bool {
        core::ptr::eq(&*self.file, &**file)
    }
}

/// The plugins a party has, by their id. One without an icon has none yet; one
/// that is not among them does not run now: it was removed, turned off, starts or
/// is being updated, and a member is not told which.
#[derive(Debug, Default)]
pub struct PluginIcons {
    by_id: BTreeMap<String, Option<Arc<Icon>>>,
}

impl PluginIcons {
    /// What stands beside a message of the plugin `id`.
    pub fn picture_of(&self, id: &str) -> PluginPicture {
        let icon = self.by_id.get(id);
        PluginPicture {
            icon: icon.and_then(Option::as_ref).map(|icon| icon.picture()),
            is_gone: icon.is_none(),
        }
    }

    /// The plugins `icons` says, for the tests of what is made of them.
    #[cfg(test)]
    pub fn with(icons: &[(&str, Option<&'static [u8]>)]) -> Arc<Self> {
        let icon = |file| Arc::new(Icon::new(Bytes::from_static(file)));
        let by_id = icons
            .iter()
            .map(|(id, file)| ((*id).to_owned(), file.map(icon)))
            .collect();
        Arc::new(Self { by_id })
    }
}

/// The icons of a session from one turn to the next, so that no picture is
/// made twice.
#[derive(Default)]
pub struct IconBook {
    running: Arc<BTreeMap<String, Arc<Plugin>>>,
    faces: Arc<BTreeMap<String, Arc<PluginFace>>>,
    icons: Arc<PluginIcons>,
}

impl IconBook {
    /// Brings the icons in line with the plugins of the session.
    pub fn follow(&mut self, plugins: &Plugins) -> Arc<PluginIcons> {
        let is_known = Arc::ptr_eq(&self.running, &plugins.running)
            && Arc::ptr_eq(&self.faces, &plugins.faces);
        if !is_known {
            self.running = Arc::clone(&plugins.running);
            self.faces = Arc::clone(&plugins.faces);
            let faces = self.faces.iter().map(|(id, face)| (&**id, face.icon()));
            self.icons = Arc::new(renewed(
                &self.icons,
                self.running.keys().map(|id| &**id),
                faces,
            ));
        }
        Arc::clone(&self.icons)
    }
}

/// The icons of the plugins that run and of those whose face is still there.
/// One of `before` stays as it is while its file is the same.
fn renewed<'a>(
    before: &PluginIcons,
    running: impl Iterator<Item = &'a str>,
    faces: impl Iterator<Item = (&'a str, &'a Bytes)>,
) -> PluginIcons {
    let mut by_id: BTreeMap<String, Option<Arc<Icon>>> =
        running.map(|id| (id.to_owned(), None)).collect();
    for (id, file) in faces {
        let kept = before.by_id.get(id).and_then(Option::as_ref);
        let kept = kept.filter(|icon| icon.is_of(file)).map(Arc::clone);
        let icon = kept.unwrap_or_else(|| Arc::new(Icon::new(file.clone())));
        by_id.insert(id.to_owned(), Some(icon));
    }
    PluginIcons { by_id }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RADIO: &str = "org.example.radio";
    const CARDS: &str = "org.example.cards";

    fn is_made(icons: &PluginIcons, id: &str) -> bool {
        let icon = icons.by_id[id].as_ref().expect("an icon");
        icon.picture.get().is_some()
    }

    #[test]
    fn a_picture_is_made_for_what_is_shown_and_once_for_all_of_its_messages() {
        let (radio, cards) = (Bytes::from(vec![1; 99]), Bytes::from(vec![2; 99]));
        let faces = [(RADIO, &radio), (CARDS, &cards)];
        let icons = renewed(
            &PluginIcons::default(),
            [RADIO].into_iter(),
            faces.into_iter(),
        );
        assert!(!is_made(&icons, RADIO), "nothing is shown yet");
        let first = icons.picture_of(RADIO).icon.expect("it has an icon");
        assert_eq!(first.bytes[..], radio[..]);
        for _ in 0..1000 {
            let again = icons.picture_of(RADIO).icon.expect("it has an icon");
            assert!(Arc::ptr_eq(&first.bytes, &again.bytes), "one copy for all");
        }
        assert!(!is_made(&icons, CARDS), "and none of what is not shown");

        // Another plugin came: what was made stays.
        let next = renewed(
            &icons,
            [RADIO, "org.example.new"].into_iter(),
            faces.into_iter(),
        );
        let again = next.picture_of(RADIO).icon.expect("it has an icon");
        assert!(Arc::ptr_eq(&first.bytes, &again.bytes));
        // An update brought another icon, and nobody holds the one before it.
        let newer = Bytes::from(vec![3; 99]);
        let before_it = next;
        let next = renewed(
            &before_it,
            [RADIO].into_iter(),
            [(RADIO, &newer)].into_iter(),
        );
        assert_eq!(
            next.picture_of(RADIO).icon.expect("an icon").bytes[..],
            newer[..]
        );
        drop((icons, before_it, again));
        assert_eq!(Arc::strong_count(&first.bytes), 1);
    }

    #[test]
    fn a_plugin_has_an_icon_or_none_yet_or_is_gone() {
        let file = Bytes::from_static(b"icon");
        let none = PluginIcons::default();
        // It runs and its face is not here; it stopped and its face still is.
        let icons = renewed(&none, [RADIO].into_iter(), [(CARDS, &file)].into_iter());
        let says = |id: &str| {
            let picture = icons.picture_of(id);
            (picture.icon.is_some(), picture.is_gone)
        };
        assert_eq!(says(RADIO), (false, false));
        assert_eq!(says(CARDS), (true, false));
        assert_eq!(says("org.example.left"), (false, true));
    }
}
