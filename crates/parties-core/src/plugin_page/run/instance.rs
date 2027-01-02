//! A page that runs, and what it and its server part have for each other.

use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;

use parties_plugin_host::client::{self as host, News, Next, OpenPage};
use parties_proto::limits::{MAX_PAGE_MESSAGE_LEN, PAGE_WINDOW};
use parties_proto::plugins::page::{PageError, UnderWay, cost};
use parties_proto::v2::{Member, PageCredit};
use tokio::time::Instant;

use super::given::{AskedPictures, GivenShare};
use crate::page::{NotSent, Page};
use crate::parts::PluginAssets;
use crate::pictures::PictureHash;
use crate::plugin_page::{PageContext, PageMember};
use crate::state::{SessionState, Table};

/// One run of the code of a page, from the begin of its link to its end.
pub(super) struct Instance {
    pub page: OpenPage,
    /// The pictures and sounds of the package its code came with.
    pub assets: Arc<PluginAssets>,
    /// What it was given and has not taken, as the wire counts it: no more
    /// than a server may send.
    under_way: UnderWay,
    /// What the link does not take yet. The page counts it as not taken, and
    /// says no more than there is room for.
    outbox: VecDeque<Vec<u8>>,
    pictures: AskedPictures,
    /// Whom it names, and what it was told of them.
    named: BTreeSet<u64>,
    /// `None` before its first page.
    members: Option<Vec<PageMember>>,
    /// The user, as it was told.
    me: host::Member,
    /// The directory all this is from.
    directory: Table<u64, Member>,
}

/// The user, for a page.
pub(super) fn me(state: &SessionState) -> host::Member {
    host::Member {
        id: state.user_id,
        name: SessionState::member_name(&state.me).to_owned(),
    }
}

pub(super) fn context(me: host::Member, context: PageContext) -> host::Context {
    let PageContext {
        place,
        touch,
        dark,
        still,
        seen,
        language,
    } = context;
    host::Context {
        me,
        place,
        touch,
        dark,
        still,
        seen,
        language,
    }
}

impl Instance {
    pub fn new(page: OpenPage, assets: Arc<PluginAssets>, state: &SessionState) -> Self {
        Self {
            page,
            assets,
            under_way: UnderWay::default(),
            outbox: VecDeque::new(),
            pictures: AskedPictures::default(),
            named: BTreeSet::new(),
            members: None,
            me: me(state),
            directory: state.members.clone(),
        }
    }

    /// Whether it can be given whatever its server part says next.
    pub fn has_room(&self) -> bool {
        self.under_way
            .has_room(cost(MAX_PAGE_MESSAGE_LEN), PAGE_WINDOW)
    }

    /// Its server part says this.
    ///
    /// # Errors
    ///
    /// The server does not keep the rules.
    pub fn hear(&mut self, message: &[u8]) -> Result<(), PageError> {
        self.page.message(message)?;
        self.under_way.send(cost(message.len()));
        Ok(())
    }

    /// Its place, its language or its look is another.
    pub fn turn(&self, wanted: PageContext) {
        self.page.context(context(self.me.clone(), wanted));
    }

    /// Takes what it said to its server part.
    pub fn say(&mut self, news: &mut News, link: &Page) {
        self.outbox.extend(news.messages.drain(..));
        self.send(link);
        if let Some(taken) = news.taken {
            // It takes nothing it was not given.
            let _ = self.under_way.take(taken);
        }
    }

    /// Hands the link what it takes, and tells the page how much that was.
    pub fn send(&mut self, link: &Page) {
        let mut sent = PageCredit::default();
        while let Some(message) = self.outbox.front() {
            match link.send(message) {
                Ok(()) => {
                    sent.messages += 1;
                    sent.bytes += u32::try_from(message.len()).unwrap_or(u32::MAX);
                }
                // The link says when there is room.
                Err(NotSent::NoRoom | NotSent::TooOften) => break,
                // The page is new to its plugin in a moment, and this is over.
                Err(_) => return self.outbox.clear(),
            }
            self.outbox.pop_front();
        }
        if sent.messages > 0 {
            // It was the page that said it.
            let _ = self.page.taken(sent);
        }
    }

    /// Asks for the pictures the newest page shows and did not have.
    pub fn ask_pictures(&mut self, shown: &BTreeSet<&str>, link: &Page) {
        for name in self.pictures.show(shown) {
            // A link that is not open begins anew, and so does the page.
            let _ = link.ask_picture(&name);
        }
    }

    /// One of them came, or is none any more. `homeless` is its length when
    /// there was no room for it.
    pub fn has_picture(&mut self, picture: &str, homeless: Option<usize>) {
        self.pictures.came(picture, homeless);
    }

    /// When to [ask again](Self::ask_again).
    pub fn asks_again_at(&self) -> Option<Instant> {
        self.pictures.again_at()
    }

    /// Asks for a picture that found no room, if there is some now.
    pub fn ask_again(&mut self, room: &GivenShare, link: &Page) {
        if let Some(name) = self.pictures.again(room) {
            let _ = link.ask_picture(&name);
        }
    }

    /// Whether the newest page shows this picture.
    pub fn shows(&self, picture: &str) -> bool {
        self.pictures.is_shown(picture)
    }

    /// The newest page names these. Everything about them, if anything is
    /// another or it is the first page; the page hears of what is another.
    pub fn name(
        &mut self,
        named: BTreeSet<u64>,
        state: &SessionState,
    ) -> Option<Arc<[PageMember]>> {
        self.named = named;
        self.directory = state.members.clone();
        let known = |id: &u64| member(state, *id);
        let members: Vec<PageMember> = self.named.iter().filter_map(known).collect();
        if self.members.as_ref() == Some(&members) {
            return None;
        }
        if !members.is_empty() || self.members.is_some() {
            let told = members.iter().map(|member| host::Member {
                id: member.user_id,
                name: member.name.clone(),
            });
            self.page.members(told.collect());
        }
        let shown = members.as_slice().into();
        self.members = Some(members);
        Some(shown)
    }

    /// The state of the session is another. As [`name`](Self::name), and the
    /// page hears of another name of the user. Before its first page it names
    /// nobody, and that is no news of those the page before it names.
    pub fn look(
        &mut self,
        state: &SessionState,
        wanted: impl FnOnce() -> PageContext,
    ) -> Option<Arc<[PageMember]>> {
        let me = me(state);
        let is_same = me == self.me;
        if !is_same {
            self.me = me;
            self.turn(wanted());
        }
        if is_same && self.directory.same(&state.members) {
            return None;
        }
        self.members.as_ref()?;
        let named = core::mem::take(&mut self.named);
        self.name(named, state)
    }

    /// Waits for what it says next.
    pub async fn next(&mut self) -> Next {
        self.page.next().await
    }
}

fn member(state: &SessionState, user_id: u64) -> Option<PageMember> {
    let (name, picture) = match state.member(user_id) {
        Some(member) => {
            let picture = PictureHash::from_slice(&member.picture_sha512);
            (SessionState::member_name(member), picture)
        }
        None => (state.former.get(user_id)?, None),
    };
    Some(PageMember {
        user_id,
        name: name.to_owned(),
        picture,
    })
}
