//! What feeds the board of a page: what the page drew, and what the party says of
//! the members and the plugin on it.
//!
//! All of it is made here, off the window's thread. While nobody sees the page
//! nothing is made; when they see it again, all of it is as it is then.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use parties_core::{PluginFace, PluginPage, PluginPageNews};
use parties_plugin_api::page::Picture;

use super::super::{Shared, lock};
use crate::components::plugin_page::{PageBoard, PagePerson};
use crate::l10n::tag;
use crate::live::project::plugin_texts::PluginTexts;
use crate::live::route::PageWish;

/// The language of the window.
pub(super) fn language() -> &'static str {
    tag(parties_l10n::language())
}

/// What the page is drawn with beside what its plugin says.
#[derive(Default)]
struct Around {
    face: Option<Arc<PluginFace>>,
    language: &'static str,
    people: Vec<PagePerson>,
    speaking: BTreeSet<u64>,
}

impl Around {
    fn of(shared: &Shared, wish: &PageWish, page: &PluginPage) -> Self {
        let members = page.members();
        let core = lock(&shared.core);
        let mut sessions = core.sources.sessions.iter();
        let Some(data) = sessions
            .find(|session| session.key == wish.session)
            .map(|session| &session.data)
        else {
            return Self::default();
        };
        let person = |member: &parties_core::PageMember| PagePerson {
            user_id: member.user_id,
            name: member.name.clone(),
            avatar: data.avatar(member.user_id, &member.name),
        };
        let speak = members.iter().map(|member| member.user_id);
        Self {
            face: data.plugins.faces.get(&wish.plugin).map(Arc::clone),
            language: language(),
            people: members.iter().map(person).collect(),
            speaking: speak.filter(|user| data.is_speaking(*user)).collect(),
        }
    }

    /// What its texts are made of is the same.
    fn reads_as(&self, other: &Self) -> bool {
        let file = |around: &Self| around.face.as_ref().map(|face| *face.sha512());
        let names = |around: &Self| -> Vec<(u64, String)> {
            let people = around.people.iter();
            people.map(|one| (one.user_id, one.name.clone())).collect()
        };
        self.language == other.language && file(self) == file(other) && names(self) == names(other)
    }

    fn texts(&self) -> Option<PluginTexts> {
        let people = self.people.iter();
        let members: HashMap<u64, String> =
            people.map(|one| (one.user_id, one.name.clone())).collect();
        Some(PluginTexts {
            face: self.face.clone()?,
            language: self.language.to_owned(),
            members,
        })
    }
}

pub(super) struct Feed {
    board: PageBoard,
    around: Around,
    is_seen: bool,
}

impl Feed {
    pub fn new(board: PageBoard, is_seen: bool) -> Self {
        board.set_seen(is_seen);
        Self {
            board,
            around: Around::default(),
            is_seen,
        }
    }

    /// The page has something new.
    pub fn takes(&mut self, news: &PluginPageNews, shared: &Shared, (wish, page): Whose<'_>) {
        if !self.is_seen {
            return;
        }
        if news.members || news.page.is_some() {
            self.looks_around(shared, (wish, page));
        }
        if news.page.is_some() {
            self.board.show(page.page());
        }
        if news.page.is_some() || news.packed {
            self.gives(pictures(page), page);
        } else {
            let changed = pictures(page).filter(
                |picture| matches!(picture, Picture::Given(name) if news.pictures.contains(name)),
            );
            self.gives(changed, page);
        }
    }

    /// The party says something else of what is on the page, maybe.
    pub fn looks_around(&mut self, shared: &Shared, (wish, page): Whose<'_>) {
        if !self.is_seen {
            return;
        }
        let now = Around::of(shared, wish, page);
        if !now.reads_as(&self.around)
            && let Some(texts) = now.texts()
        {
            self.board.set_texts(Arc::new(texts));
        }
        if now.people != self.around.people {
            self.board.set_people(now.people.iter().cloned());
        }
        if now.speaking != self.around.speaking {
            self.board.set_speaking(now.speaking.clone());
        }
        self.around = now;
    }

    /// Somebody sees the page from now on, or nobody.
    pub fn is_seen(&mut self, is_seen: bool, shared: &Shared, whose: Whose<'_>) {
        if is_seen == self.is_seen {
            return;
        }
        self.is_seen = is_seen;
        if is_seen {
            self.looks_around(shared, whose);
            self.board.show(whose.1.page());
            self.gives(pictures(whose.1), whose.1);
        }
        self.board.set_seen(is_seen);
    }

    fn gives<'a>(&self, pictures: impl Iterator<Item = &'a Picture>, page: &PluginPage) {
        for picture in pictures {
            self.board.set_picture(picture, page.picture(picture));
        }
    }
}

/// Which page was wanted, and the page that runs for it.
pub(super) type Whose<'a> = (&'a PageWish, &'a PluginPage);

/// The pictures the page shows, each as often as it shows it: the board takes
/// one it has for nothing.
fn pictures(page: &PluginPage) -> impl Iterator<Item = &Picture> {
    let nodes = page.page().nodes().iter();
    nodes.filter_map(|node| node.element.picture())
}
