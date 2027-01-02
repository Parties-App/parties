//! The pages that are open: each runs the client part of the package, and some of
//! them are in the window.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::Duration,
};

use parties_plugin_api::page::{Action, Element, Page, Picture};
use parties_plugin_host::{
    Line,
    client::{Hand, Member, Next, OpenPage},
};
use parties_proto::{bytes::Bytes, v2::PageCredit};
use parties_ui::{
    components::plugin_page::{PageBoard, PageGiven},
    fixtures::plugin_pages::Told,
};
use tokio::{sync::mpsc, time::Instant};

use crate::{
    party::{Party, ToPage},
    steps::{Deed, Size},
};

/// Nobody presses what has only just come: a page does not hear that.
const LOOKS: Duration = Duration::from_millis(250);

type Shared<T> = Arc<OnceLock<T>>;

/// A page in the window, which is empty until the member opens it.
#[derive(Clone)]
pub struct Place {
    pub member: u64,
    pub size: Size,
    pub board: PageBoard,
    party: Shared<Arc<Party>>,
    hand: Shared<Hand>,
}

impl Place {
    pub fn new(member: u64, size: Size, touch: bool) -> Self {
        let (party, hand) = (Shared::<Arc<Party>>::default(), Shared::<Hand>::default());
        let (clock, acts) = (Arc::clone(&party), Arc::clone(&hand));
        let board = PageBoard::new(PageGiven {
            time: Arc::new(move || clock.get().map(|party| party.now())),
            texts: Arc::new(Told::default()),
            touch,
            acts: Arc::new(move |action| acts.get().is_some_and(|hand| hand.act(action))),
        });
        Self {
            member,
            size,
            board,
            party,
            hand,
        }
    }

    /// From now on it shows a page of this party, on which this hand acts.
    pub fn opens(&self, party: &Arc<Party>, hand: Hand) {
        let _ = self.party.set(Arc::clone(party));
        let _ = self.hand.set(hand);
    }
}

/// The newest page, for whoever looks at it from outside.
#[derive(Default)]
struct Looks {
    keys: BTreeSet<String>,
    /// What can be done, and since when it is there.
    usable: BTreeMap<String, Instant>,
}

/// A page as whoever acts on it has it.
pub struct Open {
    pub view: u64,
    pub member: u64,
    hand: Hand,
    looks: Arc<Mutex<Looks>>,
}

impl Open {
    /// Does this to one of these, if it is there for long enough.
    pub fn does(&self, deed: Deed, keys: &[String]) -> bool {
        let looks = locked(&self.looks);
        let is_seen = |key: &&String| {
            looks
                .usable
                .get(*key)
                .is_some_and(|since| since.elapsed() > LOOKS)
        };
        let Some(key) = keys.iter().find(is_seen).cloned() else {
            return false;
        };
        drop(looks);
        self.hand.act(match deed {
            Deed::Press => Action::Pressed(key),
            Deed::Slide(value) => Action::Moved(key, value),
        })
    }

    /// Whether a key on it begins like this.
    pub fn has(&self, begins: &str) -> bool {
        let looks = locked(&self.looks);
        looks.keys.iter().any(|key| key.starts_with(begins))
    }

    /// What can be done on it, for whoever wanted something else.
    pub fn keys(&self) -> String {
        let looks = locked(&self.looks);
        let keys: Vec<_> = looks.usable.keys().map(String::as_str).collect();
        keys.join(", ")
    }
}

/// A page of this member, and what carries it.
pub struct Opened {
    pub view: u64,
    pub member: u64,
    pub page: OpenPage,
    pub board: Option<PageBoard>,
    pub party: Arc<Party>,
    pub line: Line,
    /// The pictures of the package.
    pub pictures: Arc<BTreeMap<String, Bytes>>,
    pub hears: mpsc::UnboundedReceiver<ToPage>,
}

impl Opened {
    /// Lets it run until it is over.
    pub fn runs(self) -> Open {
        let looks = Arc::default();
        let open = Open {
            view: self.view,
            member: self.member,
            hand: self.page.hand(),
            looks: Arc::clone(&looks),
        };
        tokio::spawn(self.live(looks));
        open
    }

    async fn live(mut self, looks: Arc<Mutex<Looks>>) {
        let (mut had, mut met) = (BTreeSet::new(), BTreeSet::new());
        loop {
            let news = tokio::select! {
                heard = self.hears.recv() => match heard {
                    Some(heard) => {
                        self.hears(heard);
                        continue;
                    }
                    None => return,
                },
                next = self.page.next() => match next {
                    Next::News(news) => news,
                    Next::Ended(end) => {
                        eprintln!("the page of member {} is over: {end}", self.member);
                        return;
                    }
                },
            };
            if let Some(fault) = news.fault {
                eprintln!(
                    "no client shows this page of member {}: {fault}",
                    self.member
                );
            }
            for message in news.messages {
                let sent = self
                    .line
                    .view_message(self.view, self.member, message.into());
                if let Err(error) = sent {
                    eprintln!("member {} is not heard: {error}", self.member);
                }
            }
            if news.page.is_some() {
                self.shows(&looks, &mut had, &mut met);
            }
        }
    }

    fn hears(&self, heard: ToPage) {
        let told = match heard {
            ToPage::Said(data) => self.page.message(&data),
            ToPage::Took(credit) => self.page.taken(PageCredit {
                messages: 1,
                bytes: credit.bytes.try_into().unwrap_or(u32::MAX),
            }),
        };
        if let Err(error) = told {
            eprintln!("member {} is told too much: {error}", self.member);
        }
    }

    /// There is a new page: what of it can be used, whom it names, and which
    /// pictures it has that the one before did not.
    fn shows(&self, looks: &Mutex<Looks>, had: &mut BTreeSet<String>, met: &mut BTreeSet<u64>) {
        let page = self.page.page_to_keep();
        let mut looks = locked(looks);
        looks.keys = page.nodes().iter().map(|node| node.key.clone()).collect();
        looks.usable = usable_on(&page, &looks.usable);
        drop(looks);
        let names = page.names();
        if *met != names.members {
            let members = names.members.iter().map(|id| {
                let member = self.party.member(*id);
                Member {
                    id: member.id,
                    name: member.name,
                }
            });
            self.page.members(members.collect());
            met.clone_from(&names.members);
        }
        let Some(board) = &self.board else {
            return;
        };
        board.show(&page);
        let packed: BTreeSet<String> = names.packed.iter().map(|name| (*name).to_owned()).collect();
        for name in packed.difference(had) {
            let file = self.pictures.get(name).cloned();
            board.set_picture(&Picture::Packed(name.clone()), file);
        }
        *had = packed;
    }
}

fn usable_on(page: &Page, before: &BTreeMap<String, Instant>) -> BTreeMap<String, Instant> {
    let usable = page.nodes().iter().filter(|node| match &node.element {
        Element::Button(button) => button.enabled,
        Element::Slider(slider) => slider.enabled,
        _ => false,
    });
    let now = Instant::now();
    usable
        .map(|node| {
            (
                node.key.clone(),
                before.get(&node.key).copied().unwrap_or(now),
            )
        })
        .collect()
}

/// What is in there is whole between two steps.
fn locked(looks: &Mutex<Looks>) -> MutexGuard<'_, Looks> {
    looks.lock().unwrap_or_else(PoisonError::into_inner)
}
