//! Two parties with plugins: what is under way in one goes on while the other
//! is in front, and says nothing of it.

use parties_proto::limits::MAX_PLUGINS;
use parties_proto::v2::PluginState;

use super::super::super::super::testing::{channel, record, table};
use super::*;
use crate::model::{Press, RoomId};

const NIGHT: SessionKey = SessionKey(1);
const FILMS: SessionKey = SessionKey(2);
const LOUNGE: u64 = LOBBY + 1000;

/// Two parties the user owns, the first in front with its plugins open.
fn in_the_first() -> Page {
    let mut sources = with_plugins(true);
    let mut films = with_plugins(true).sessions.remove(0);
    films.key = FILMS;
    films.party = Some(2);
    sources.sessions.push(films);
    sources.client.parties.push(record(2, "Film Club"));
    Page::open(sources)
}

/// Another party comes to the front, and its plugins with it.
fn turn_to(page: &mut Page, party: u64) {
    page.go(Command::ShowView(View::Party(PartyId(party))));
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
}

/// How many lists of a party are on their way.
fn lists_of(page: &Page, session: SessionKey) -> usize {
    let asked = page.asked.iter();
    asked
        .filter(|ask| ask.session == session && is_list(ask))
        .count()
}

/// This party answers the list it was asked for.
fn lists(page: &mut Page, session: SessionKey, plugins: &[ListedPlugin]) {
    let is_it = |ask: &PluginAsk| ask.session == session && is_list(ask);
    let place = page.asked.iter().position(is_it);
    let ask = page.asked.remove(place.expect("a list of this party"));
    page.asked.insert(0, ask);
    page.lists(plugins);
}

fn chess() -> ListedPlugin {
    listed("org.example.chess", "Chess")
}

fn turn_off(page: &mut Page) -> Vec<Effect> {
    let plugin = MUSIC.to_owned();
    page.press(PluginCommand::Turn { plugin, on: false })
}

fn turned_off(result: Result<(), RequestError>) -> PluginDone {
    let plugin = named(&listed(MUSIC, "Music").info);
    let on = false;
    PluginDone::Turned { plugin, on, result }
}

fn waits() -> PluginHead {
    let press = Press::Waits;
    PluginHead::Switch { on: false, press }
}

#[test]
fn a_late_list_of_one_party_is_not_shown_in_another() {
    let mut page = in_the_first();
    turn_to(&mut page, 2);
    lists(&mut page, NIGHT, &two());
    assert_eq!(page.shown().state, PluginsState::Loading);
    lists(&mut page, FILMS, &[chess()]);
    assert_eq!(page.names(), ["Chess"]);

    // And in the other order.
    let mut page = in_the_first();
    turn_to(&mut page, 2);
    lists(&mut page, FILMS, &[chess()]);
    lists(&mut page, NIGHT, &two());
    assert_eq!(page.names(), ["Chess"]);
}

/// A list says whose it is and which one, and both have to be right.
#[test]
fn no_two_lists_have_the_same_number() {
    let mut page = in_the_first();
    let mut numbers = Vec::new();
    for round in 0..6 {
        for ask in page.asked.clone() {
            let PluginCall::List(number) = ask.call else {
                panic!("a list: {:?}", ask.call);
            };
            assert!(!numbers.contains(&number), "{number:?}");
            numbers.push(number);
            // As if the other party had answered with this number.
            let other = if ask.session == NIGHT { FILMS } else { NIGHT };
            let list = PluginList {
                plugins: vec![chess()],
                included: Vec::new(),
                is_reading_included: false,
                number: 1,
            };
            page.done(other, PluginDone::Listed(number, Ok(list)));
            assert_eq!(page.shown().state, PluginsState::Loading);
            lists(&mut page, ask.session, &two());
        }
        turn_to(&mut page, 1 + (round + 1) % 2);
    }
    assert_eq!(numbers.len(), 6);
}

/// A list nobody waits for does not end the wait for the one that is on its
/// way.
#[test]
fn a_list_that_comes_twice_is_taken_once() {
    let mut page = in_the_first();
    let PluginCall::List(first) = page.asked[0].call else {
        panic!("a list: {:?}", page.asked);
    };
    page.lists(&two());
    page.go(Command::ShowPartySettings(PartySettingsPage::Members));
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    let list = PluginList {
        plugins: vec![chess()],
        included: Vec::new(),
        is_reading_included: false,
        number: 1,
    };
    page.done(NIGHT, PluginDone::Listed(first, Ok(list)));
    assert_eq!(page.shown().state, PluginsState::Loading);
    page.lists(&two());
    assert_eq!(page.names(), ["Music", "Poker"]);
}

#[test]
fn a_change_is_under_way_until_its_party_answers_whichever_is_in_front() {
    let mut page = in_the_first();
    page.lists(&two());
    turn_off(&mut page);
    let ask = page.only();
    turn_to(&mut page, 2);
    lists(&mut page, FILMS, &two());
    // The plugin of the same name here is another one.
    assert_ne!(page.head(), waits());

    turn_to(&mut page, 1);
    lists(&mut page, NIGHT, &two());
    assert_eq!(page.head(), waits());
    assert_eq!(turn_off(&mut page), []);

    // A refusal is told in whichever party the user is by now.
    turn_to(&mut page, 2);
    page.done(ask.session, turned_off(Err(conflict())));
    let failed = msg::failed_turn_off_plugin("Music");
    assert_eq!(page.toasts(), [text::refused(&failed, &conflict())]);
    turn_to(&mut page, 1);
    page.asked.retain(|ask| ask.session == NIGHT);
    page.lists(&two());
    assert_ne!(page.head(), waits());
}

/// A list that was on its way when the party answered is from before that,
/// also when nobody looked at the page by then.
#[test]
fn a_list_from_before_an_answer_is_not_taken_by_the_next_page() {
    let mut page = in_the_first();
    page.lists(&two());
    turn_off(&mut page);
    page.wait(10);
    let ask = page.change();
    turn_to(&mut page, 2);
    page.done(ask.session, turned_off(Ok(())));
    turn_to(&mut page, 1);
    lists(&mut page, NIGHT, &two());
    assert_eq!(page.shown().state, PluginsState::Loading);
    let mut off = listed(MUSIC, "Music");
    off.info.enabled = false;
    off.info.state = PluginState::Off as i32;
    lists(&mut page, NIGHT, &[off]);
    assert_eq!(page.names(), ["Music"]);
    assert_ne!(page.head(), waits());
}

#[test]
fn a_second_switch_of_the_channels_is_sent_from_another_party() {
    let mut page = in_the_first();
    let rooms = [LOBBY, LOUNGE].map(|id| channel(id, v2::ChannelKind::Voice, "a room"));
    data(&mut page.sources).channels = table(rooms.to_vec(), |room| room.id);
    page.lists(&two());
    page.press(PluginCommand::ChooseChannels(MUSIC.to_owned()));
    for room in [LOBBY, LOUNGE] {
        let channel = AdminChannel::Voice(RoomId(room));
        page.press(PluginCommand::SetChannel { channel, on: true });
    }
    let first = page.only();
    turn_to(&mut page, 2);
    page.asked.clear();

    let answer = |ask: PluginAsk| {
        let PluginCall::SetChannels { plugin, channels } = ask.call else {
            panic!("the channels: {:?}", ask.call);
        };
        let result = Ok(());
        let done = PluginDone::ChannelsSet {
            plugin,
            channels: channels.clone(),
            result,
        };
        (ask.session, channels, done)
    };
    let (session, sent, done) = answer(first);
    assert_eq!((session, sent), (NIGHT, vec![LOBBY]));
    page.done(session, done);
    let (session, sent, done) = answer(page.only());
    assert_eq!((session, sent), (NIGHT, vec![LOBBY, LOUNGE]));
    page.done(session, done);
    assert_eq!(page.asked, []);
    assert_eq!(page.view.admin.plugins.wished(NIGHT, MUSIC), None);
}

#[test]
fn a_party_has_one_list_on_its_way_whoever_opens_and_closes_the_page() {
    let mut page = in_the_first();
    for _ in 0..20 {
        page.go(Command::ShowPartySettings(PartySettingsPage::Members));
        page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
        turn_to(&mut page, 2);
        turn_to(&mut page, 1);
        let on_their_way = (lists_of(&page, NIGHT), lists_of(&page, FILMS));
        assert_eq!(on_their_way, (1, 1));
    }
    // What came is shown, and one more is asked for: the page is newer.
    lists(&mut page, NIGHT, &two());
    assert_eq!(page.names(), ["Music", "Poker"]);
    assert_eq!(lists_of(&page, NIGHT), 1);
    lists(&mut page, NIGHT, &two());
    assert_eq!(lists_of(&page, NIGHT), 0);
    // Nobody looks at the other party, so nothing more is asked of it.
    lists(&mut page, FILMS, &two());
    assert_eq!(page.asked, []);
}

/// A list that failed for the page before is no failure of this one.
#[test]
fn a_page_that_was_opened_again_waits_for_its_own_list() {
    let mut page = in_the_first();
    page.go(Command::ShowPartySettings(PartySettingsPage::Members));
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    page.list_answers(Err(conflict()));
    assert_eq!(page.shown().state, PluginsState::Loading);
    page.list_answers(Err(conflict()));
    assert_eq!(page.shown().state, PluginsState::Failed);
}

/// Signed out, or left for good: the next session of the party begins with
/// nothing, and what comes for the old one is told to nobody.
#[test]
fn what_is_under_way_goes_with_its_session() {
    let mut page = in_the_first();
    page.lists(&two());
    turn_off(&mut page);
    let ask = page.only();
    assert!(page.view.admin.plugins.under_way(NIGHT, MUSIC).is_some());
    let mut next = page.sources.sessions.remove(0);
    page.turn();
    assert_eq!(page.view.admin.plugins.under_way(NIGHT, MUSIC), None);

    next.key = SessionKey(3);
    page.sources.sessions.insert(0, next);
    turn_to(&mut page, 1);
    page.lists(&two());
    assert_ne!(page.head(), waits());
    page.done(ask.session, turned_off(Err(conflict())));
    assert_eq!(page.toasts(), Vec::<String>::new());
    assert_eq!(page.view.admin.plugins.under_way(NIGHT, MUSIC), None);
}

/// A server may change its list at every look and never answer.
#[test]
fn no_more_is_held_for_a_party_than_it_can_have_plugins() {
    let mut page = in_the_first();
    let plugins = &mut page.view.admin.plugins;
    let name = |n: usize| NamedPlugin {
        id: format!("org.example.n{n}"),
        name: String::new(),
    };
    for n in 0..MAX_PLUGINS {
        assert!(plugins.begin(NIGHT, &name(n).id, PluginWish::Remove));
        let asked = plugins.set_channels(NIGHT, &name(n), BTreeSet::new());
        assert!(asked.is_some());
    }
    let more = name(MAX_PLUGINS);
    assert!(!plugins.begin(NIGHT, &more.id, PluginWish::Remove));
    assert_eq!(plugins.set_channels(NIGHT, &more, BTreeSet::new()), None);
    // Each party has its own.
    assert!(plugins.begin(FILMS, &more.id, PluginWish::Remove));
}
