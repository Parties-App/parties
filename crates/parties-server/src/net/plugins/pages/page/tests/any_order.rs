//! A page whatever happens to it.

use std::collections::VecDeque;

use parties_proto::plugins::page::Untaken;
use proptest::prelude::*;

use super::*;

/// What can happen to a page, in any order.
#[derive(Clone, Debug)]
enum Step {
    /// The client sends a message.
    Says(usize),
    /// It takes the oldest it got.
    Takes,
    Asks(u8),
    /// The plugin takes the oldest.
    PluginTakes,
    PluginSays(usize),
    PluginShows(u8, usize),
    /// So many milliseconds go by.
    Passes(u64),
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let step = prop_oneof![
        (0..=MAX_PAGE_REQUEST_LEN).prop_map(Step::Says),
        Just(Step::Takes),
        any::<u8>().prop_map(Step::Asks),
        Just(Step::PluginTakes),
        (0..=MAX_PAGE_MESSAGE_LEN).prop_map(Step::PluginSays),
        (0..500_u64).prop_map(Step::Passes),
        (any::<u8>(), 0..100_000_usize).prop_map(|(name, len)| Step::PluginShows(name, len)),
    ];
    prop::collection::vec(step, 1..300)
}

/// A client that keeps to the rules, and what it was told.
#[derive(Default)]
struct Client {
    untaken: Untaken,
    took: Took,
    /// What it got and has not taken.
    got: VecDeque<usize>,
    parts: PictureParts,
    texts: Vec<usize>,
    pictures: Vec<ArrivedPicture>,
}

impl Client {
    fn hears(&mut self, frame: ToClient) {
        match frame {
            ToClient::Taken(credit) => self.untaken.take(credit).expect("it was sent"),
            ToClient::Message(data) => {
                self.got.push_back(cost(data.len()));
                self.texts.push(data.len());
            }
            ToClient::Picture(part) => {
                self.got.push_back(cost(part.data.len()));
                self.pictures.extend(self.parts.add(&part).expect("a part"));
            }
            other => panic!("nobody said {other:?}"),
        }
    }

    /// Hears all there is, and takes the oldest of it.
    fn takes(&mut self, page: &Page) {
        while let Next::Send(frame) = page.next(&fast()) {
            self.hears(frame);
        }
        let taken = self.got.pop_front().and_then(|cost| self.took.take(cost));
        if let Some(taken) = taken {
            assert_eq!(
                page.take(Some(FromClient::Taken(taken))),
                Ok(Asked::Nothing)
            );
        }
    }
}

proptest! {
    /// Whatever happens in which order: both sides get what is for them and in
    /// order, a client that keeps to the rules breaks none, and nothing waits
    /// beyond its bounds.
    #[test]
    fn everything_arrives_in_order_and_within_the_bounds(steps in steps()) {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .expect("a runtime");
        let _guard = runtime.enter();
        let passes = |ms| runtime.block_on(tokio::time::advance(Duration::from_millis(ms)));
        let budget = budget();
        let page = Page::new(&budget);
        let mut client = Client::default();
        let mut sent = VecDeque::new();
        let mut said = Vec::new();
        let mut shown = std::collections::BTreeMap::new();
        for step in steps {
            match step {
                Step::Says(len) => {
                    if client.untaken.send(len).is_ok() {
                        let data = Bytes::from(vec![1; len]);
                        let took = page.take(Some(FromClient::Message(data)));
                        prop_assert_eq!(took, Ok(Asked::Nothing));
                        sent.push_back(len);
                    }
                }
                Step::Takes => client.takes(&page),
                Step::Asks(name) => {
                    let name = format!("{}", name % 80);
                    ask(&page, &name);
                    // The book answers with what there is.
                    let len = shown.get(&name).copied().unwrap_or(0);
                    page.hear(picture(&name, len));
                }
                Step::PluginTakes => {
                    let next = page.state().from_client.pop_front();
                    prop_assert_eq!(next.as_ref().map(Vec::len), sent.pop_front());
                    if let Some(data) = next {
                        // It is no longer the page that has it.
                        page.state().give_back(cost(data.len()));
                        page.hear(PageNews::Taken(data.len()));
                    }
                }
                Step::PluginSays(len) => {
                    said.push(len);
                    page.hear(message(len));
                }
                Step::PluginShows(name, len) => {
                    let name = format!("{}", name % 80);
                    page.hear(picture(&name, len));
                    shown.insert(name, len);
                }
                Step::Passes(ms) => passes(ms),
            }
            if let Some(reason) = why_over(&page) {
                prop_assert_eq!(reason, PageEndReason::TooSlow);
                prop_assert_eq!(page.last_frames(None), []);
                prop_assert_eq!(budget.total(), page.state().under_way.len());
                return Ok(());
            }
            let state = page.state();
            let costs = state.from_client.iter().map(|data| cost(data.len()));
            let held = state.waiting + state.under_way.len() + costs.sum::<usize>();
            let part = state.part_held.as_ref().map_or(0, Held::len);
            prop_assert_eq!(budget.total(), held + part);
            prop_assert!(state.waiting <= MAX_PAGE_WAITING);
            prop_assert!(state.from_client.iter().map(Vec::len).sum::<usize>() <= MAX_PAGE_LEN);
            prop_assert!(state.wanted.len() <= MAX_PAGE_PICTURES);
            prop_assert!(state.due.len() <= MAX_PAGE_PICTURES);
            prop_assert!(client.got.iter().sum::<usize>() <= PAGE_WINDOW);
        }
        // A client that goes on reading has everything in the end.
        for _ in 0..5_000 {
            client.takes(&page);
            passes(20);
        }
        prop_assert_eq!(&client.texts, &said);
        let wanted = page.state().wanted.clone();
        for name in wanted {
            let last = client.pictures.iter().rfind(|picture| picture.name == name);
            let last = last.map(|picture| picture.file.as_ref().map_or(0, Bytes::len));
            prop_assert_eq!(last, Some(shown.get(&name).copied().unwrap_or(0)));
        }
    }
}
