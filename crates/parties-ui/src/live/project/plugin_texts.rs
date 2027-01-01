//! The texts of a plugin's page, as the page is drawn: from the files of the
//! plugin, with the names of the members and the time zone of the user.

use core::fmt::Write;
use std::{collections::HashMap, sync::Arc};

use parties_core::PluginFace;
use parties_plugin_api::{Spent, page::Text};

use crate::components::plugin_page::PageTexts;
use crate::live::text::moment;

/// What makes the texts of a page, for one language and one set of names. When
/// either changes the page is given another one.
pub struct PluginTexts {
    pub face: Arc<PluginFace>,
    /// A tag such as `pt-BR`.
    pub language: String,
    /// The members the page names. One who is not among them has no name yet.
    pub members: HashMap<u64, String>,
}

impl PageTexts for PluginTexts {
    fn tell(&self, text: &Text, mut to: &mut dyn Write) -> Option<Spent> {
        let member = |id| self.members.get(&id).cloned().unwrap_or_default();
        self.face
            .tell(&self.language, text, member, moment, &mut to)
    }
}
