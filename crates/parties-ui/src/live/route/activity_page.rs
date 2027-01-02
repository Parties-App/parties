//! The page of an activity: what opens one, what closes it, and the question
//! before the first.
//!
//! Every way in leads through [`come_in`], and none through anything else: a
//! press on the line or on "Open", also after the user came into the channel for
//! it, a start of theirs that began, and a page that is opened once more. It asks
//! where the user said nothing of the plugin and its maker yet, and until they
//! say yes nothing of the plugin is fetched. What was asked is about the plugin
//! it named: another maker by then is not opened by the answer.

use parties_core::{PageCodeName, PluginPageEnd};
use parties_proto::v2;

use super::super::effect::Effect;
use super::super::limits::PAGE_ROOM_WITHIN;
use super::super::project::activities::{room_on_show, runs_in};
use super::super::project::activity_page::{confirm_open, names_of, offers, page_of, plugin_of};
use super::super::source::{PartyData, SessionKey, SessionSource, Sources};
use super::super::view::{AheadPage, AskedPage, PageEnd, PageOf, PageStage, Press, ViewState};
use super::{rooms, save, show_party};
use crate::model::{ActivityRef, PageNumber, PageOffer};

/// The user wants the page of an activity of the party in front. In another
/// voice channel they go there first, as by a press on the channel, and the page
/// opens when they have come.
pub(super) fn open(
    view: &mut ViewState,
    sources: &Sources,
    activity: ActivityRef,
    now_ms: i64,
) -> Vec<Effect> {
    if view.front != Some(activity.party.0) {
        return Vec::new();
    }
    let Some(session) = sources.session_of(activity.party.0) else {
        return Vec::new();
    };
    // On the way to another channel, or out of this one, they come back for it. Also
    // where they are on the way back already: the party may still take them through
    // the other one, and what is open by then goes with the channel.
    let own_room = session.data.own_room();
    // The one that is open can be gone back to whatever its plugin does now.
    let pages = &view.activities.pages;
    let is_open = pages.is_open(session.key, activity);
    let room = match pages.open().filter(|_| is_open) {
        Some(page) => Some(page.of.room),
        None => page_of(sources, activity, now_ms).map(|of| of.room),
    };
    let Some(room) = room else {
        return Vec::new();
    };
    view.pressed(Press::ForPage);
    let is_on_the_way = view.room_presses.ahead().is_some();
    let stays = !is_on_the_way && !view.room_presses.leaves(session.key, room);
    if stays && (is_open || own_room == Some(room)) {
        show_page(view, sources, (session.key, activity), now_ms);
        return Vec::new();
    }
    view.close_menus();
    let effects = rooms::join(view, sources, room);
    view.activities.pages.ahead = view.room_presses.ahead().map(|press| AheadPage {
        session: session.key,
        activity,
        room,
        press: press.number,
        until_ms: None,
        stream_since: false,
    });
    effects
}

/// The user is where the page is: it comes to the front if it is open, and opens
/// if it is not.
fn show_page(
    view: &mut ViewState,
    sources: &Sources,
    (session, activity): (SessionKey, ActivityRef),
    now_ms: i64,
) {
    if view.activities.pages.is_open(session, activity) {
        view.bring_page_to_front();
    } else if let Some(of) = page_of(sources, activity, now_ms) {
        come_in(view, sources, of);
    }
}

/// Opens the page, or asks whether it is to be opened.
fn come_in(view: &mut ViewState, sources: &Sources, of: PageOf) {
    if sources.client.settings.plugins.trusts(&of.plugin) {
        view.begin_page(of, None);
        return;
    }
    // A dialog the user has under their hand is not taken from them.
    if !view.has_dialog() {
        view.close_menus();
        view.prompt = Some(confirm_open(sources, &of));
        view.activities.pages.asked = Some(AskedPage {
            session: of.session,
            activity: of.activity,
            plugin: of.plugin,
        });
    }
}

/// "Open" in the question. It is about the plugin and the maker the question
/// named, in the channel the user is still in.
pub(super) fn open_asked(view: &mut ViewState, sources: &Sources, now_ms: i64) -> Vec<Effect> {
    let Some(asked) = view.activities.pages.asked.take() else {
        return Vec::new();
    };
    let Some(of) = still_asked(sources, &asked, now_ms) else {
        return Vec::new();
    };
    view.pressed(Press::ForPage);
    show_party(view, asked.activity.party.0);
    view.begin_page(of, None);
    save(sources, |settings| settings.plugins.trust(asked.plugin))
}

/// What the question asks about, as long as that is there: the activity, in the
/// session and the channel of then, of the plugin and the maker it named.
fn still_asked(sources: &Sources, asked: &AskedPage, now_ms: i64) -> Option<PageOf> {
    let session = sources.session_of(asked.activity.party.0)?;
    let of = page_of(sources, asked.activity, now_ms)?;
    let is_there = session.data.own_room() == Some(of.room);
    let is_same = of.session == asked.session && of.plugin == asked.plugin;
    (is_there && is_same).then_some(of)
}

/// The user gives the page with this number the whole screen, where they look at its
/// channel.
pub(super) fn fills_screen(view: &mut ViewState, number: PageNumber) {
    if looks_at_page(view) {
        view.fill_screen_with_page(number);
    }
}

/// Whether the middle of the window is the channel of the page that is open. Also while
/// the party does not have the user there yet, after a lost connection.
fn looks_at_page(view: &ViewState) -> bool {
    let page = view.activities.pages.open();
    page.is_some_and(|page| view.looks_at_the_room_of(page.of.activity.party.0))
}

/// "Close": the user wants no page of this activity, neither this one nor one that
/// is on its way.
pub(super) fn close(view: &mut ViewState, number: PageNumber) {
    if let Some(page) = view.activities.pages.named(number) {
        let press = Press::AgainstPage(page.of.session, page.of.activity);
        view.pressed(press);
        view.activities.pages.close();
    }
}

/// Opens a page that is over once more, where its frame offers that. It is
/// another page then, so one press does it once. `anyway`: the user knows that
/// Parties ended while it had this code.
pub(super) fn open_again(
    view: &mut ViewState,
    sources: &Sources,
    (number, anyway): (PageNumber, bool),
    now_ms: i64,
) {
    let Some(page) = view.activities.pages.named(number) else {
        return;
    };
    let PageStage::Over(end) = &page.stage else {
        return;
    };
    let offer = offers(end);
    if !offer.opens() || anyway != (offer == PageOffer::OpenAnyway) {
        return;
    }
    let all_the_same = match end {
        PageEnd::Page(PluginPageEnd::PartiesEnded(unexpected)) => Some(unexpected.code),
        _ => None,
    };
    let Some(of) = page_of(sources, page.of.activity, now_ms) else {
        return;
    };
    view.pressed(Press::ForPage);
    if sources.client.settings.plugins.trusts(&of.plugin) {
        view.begin_page(of, all_the_same);
    } else {
        // Another maker has it by now.
        come_in(view, sources, of);
    }
}

/// The page the window wants to run.
#[derive(Clone, Debug, PartialEq)]
pub struct PageWish {
    pub page: PageNumber,
    pub session: SessionKey,
    pub activity: u64,
    pub plugin: String,
    /// The code the user said yes to.
    pub code: PageCodeName,
    /// The code they want although Parties ended while it had it.
    pub all_the_same: Option<PageCodeName>,
    /// Somebody can see it.
    pub seen: bool,
}

/// The page that is to run: the one that is open, until it is over. While
/// nobody sees it, it runs on and nothing of it is drawn.
pub fn wanted_page(view: &ViewState, sources: &Sources) -> Option<PageWish> {
    let page = view
        .activities
        .pages
        .open()
        .filter(|page| !page.is_over())?;
    let of = &page.of;
    Some(PageWish {
        page: page.number(),
        session: of.session,
        activity: of.activity.id,
        plugin: of.plugin.plugin.clone(),
        code: of.code,
        all_the_same: page.all_the_same,
        seen: view.shown && is_drawn(view, sources, of.session),
    })
}

/// Whether the window draws the page that is open, which is of `session`: on the whole
/// screen, or its room is what the middle shows, the canvas has room for it, and no
/// stream is over it.
fn is_drawn(view: &ViewState, sources: &Sources, session: SessionKey) -> bool {
    let is_in_window = || {
        room_on_show(view, sources).is_some_and(|(_, it, _)| it.key == session)
            && view.on_canvas().page
            && view.watched.full_screen().is_none()
    };
    view.page_fills_screen() || is_in_window()
}

/// Opens the page of what the user started and what began: that is what they
/// started it for. Not where they pressed something else since ([`Press`]), look
/// elsewhere or have a question before them. The starts are over with it.
pub(super) fn begun(view: &mut ViewState, sources: &Sources, now_ms: i64) {
    let shown = room_on_show(view, sources);
    let shown = shown.map(|(party, session, room)| (party, session.key, room));
    let opens = view.activities.pages.starts.filter(|_| !view.has_dialog());
    let mut began = None;
    view.activities.keep_starts(|start| {
        let place = start.place();
        let Some(data) = session(sources, place.session).map(|it| &it.data) else {
            return false;
        };
        let activity = runs_in(data, place.room).find(|activity| {
            activity.plugin_id == place.plugin
                && activity.started_by == data.user_id
                && !start.is_known(activity.id)
        });
        let Some(activity) = activity else {
            return true;
        };
        let here =
            shown.filter(|(_, session, room)| (*session, *room) == (place.session, place.room));
        if let Some((party, ..)) = here.filter(|_| opens == Some(start.number())) {
            began = Some(ActivityRef {
                party: crate::model::PartyId(party),
                id: activity.id,
            });
        }
        false
    });
    if let Some(of) = began.and_then(|activity| page_of(sources, activity, now_ms)) {
        view.leave_screen();
        come_in(view, sources, of);
    }
}

fn session(sources: &Sources, key: SessionKey) -> Option<&SessionSource> {
    sources.sessions.iter().find(|session| session.key == key)
}

/// A member ended an activity for everybody. Whether the frame of its page says
/// so: then no notice does. Whoever ended it themselves has nothing to be told,
/// and its page closes. Both whatever the frame said before: also what was over
/// for another reason has stopped for everybody now.
pub(super) fn ended_by(
    view: &mut ViewState,
    sources: &Sources,
    session: SessionKey,
    (activity, by): (&v2::Activity, u64),
) -> bool {
    let is_drawn = is_drawn(view, sources, session);
    let Some(data) = self::session(sources, session).map(|it| &it.data) else {
        return false;
    };
    let Some(page) = view.activities.pages.open_mut() else {
        return false;
    };
    if (page.of.session, page.of.activity.id) != (session, activity.id) {
        return false;
    }
    if by == data.user_id {
        view.activities.pages.close();
        return false;
    }
    let who = data.member_name(by).to_owned();
    page.stage = PageStage::Over(PageEnd::EndedBy(who));
    is_drawn
}

/// How far the page with this number is, as the task that runs it says.
pub(super) fn stands(view: &mut ViewState, number: PageNumber, stage: PageStage) {
    match stage {
        // It has nothing to say: the session is gone, or the page was closed.
        PageStage::Over(PageEnd::Page(PluginPageEnd::Closed | PluginPageEnd::Left(_))) => {
            if view.activities.pages.named(number).is_some() {
                view.activities.pages.close();
            }
        }
        stage => view.activities.pages.stands(number, stage),
    }
}

/// What the page, the way to one and the question need after every turn. The page
/// goes with its channel: when the user leaves it, is moved or removed, it is
/// closed. The question goes with what it asks about.
pub(super) fn upkeep(view: &mut ViewState, sources: &Sources, now_ms: i64) {
    begun(view, sources, now_ms);
    page_upkeep(view, sources);
    menu_upkeep(view, sources);
    arrival(view, sources, now_ms);
    question_upkeep(view, sources, now_ms);
}

fn page_upkeep(view: &mut ViewState, sources: &Sources) {
    let Some(page) = view.activities.pages.open_mut() else {
        return;
    };
    let data = session(sources, page.of.session).map(|session| &session.data);
    let Some(data) = data.filter(|data| room_of(data) == Some(page.of.room)) else {
        view.activities.pages.close();
        return;
    };
    let found = data.plugins.activities.get(page.of.activity.id);
    if let Some(found) = found {
        page.of.names = names_of(data, found);
    } else if data.connection.is_connected() {
        page.activity_is_gone();
    }
    // The user said yes to one maker. The engine tells another code and not
    // another maker of the same. Nor did it say yet that the activity ended, if
    // that is gone.
    let now = plugin_of(data, &page.of.plugin.plugin);
    if now.is_some_and(|(now, _)| now != page.of.plugin) && !page.is_over() {
        let end = match found {
            Some(_) => PluginPageEnd::Updated,
            None => PluginPageEnd::ActivityEnded,
        };
        page.stage = PageStage::Over(PageEnd::Page(end));
    }
    // What is over in its line has nothing to come back to. Nor has what ended where a
    // stream has the room there is: nobody would read on its frame what a notice said
    // long ago.
    if page.is_over() && !view.on_canvas().page {
        view.activities.pages.put_away();
    }
    // Who looks elsewhere has the window back, and it does not fill the screen again by
    // itself when they return.
    if view.page_fills_screen() && !looks_at_page(view) {
        view.leave_screen();
    }
}

/// The menu in the bar of the page closes with the last of the bar that is drawn: it
/// does not come back open with it.
fn menu_upkeep(view: &mut ViewState, sources: &Sources) {
    let open = view.activities.pages.open();
    let of = open.map(|page| (page.number(), page.of.session));
    let drawn = of.filter(|(_, session)| is_drawn(view, sources, *session));
    let drawn = drawn.map(|(number, _)| number);
    let menu = &mut view.activities.page_menu;
    menu.take_if(|number| Some(*number) != drawn);
}

/// The voice channel the user is in, or goes back to as soon as the connection
/// is there again.
fn room_of(data: &PartyData) -> Option<u64> {
    let wanted = data.voice.channel_id;
    if data.connection.is_connected() {
        data.own_room().or(wanted)
    } else {
        wanted
    }
}

/// The user has come into the channel of a page they pressed, or does not come.
/// It opens only where they still look at the channel: nothing opens under what
/// they turned to meanwhile, a question among it, and nothing after a way that led
/// nowhere.
fn arrival(view: &mut ViewState, sources: &Sources, now_ms: i64) {
    let has_dialog = view.has_dialog();
    let Some(mut ahead) = view.activities.pages.ahead.take() else {
        return;
    };
    let party = ahead.activity.party.0;
    let looks = view.front == Some(party) && !has_dialog && view.looks_at_the_room_of(party);
    let Some(session) = session(sources, ahead.session).filter(|_| looks) else {
        return;
    };
    // The party says where the user is beside its answer.
    if view.room_presses.ahead().is_none() {
        if session.data.own_room() == Some(ahead.room) {
            show_page(view, sources, (ahead.session, ahead.activity), now_ms);
            if ahead.stream_since {
                view.activities.pages.stream_opened();
            }
            return;
        }
        let wait = i64::try_from(PAGE_ROOM_WITHIN.as_millis()).unwrap_or(i64::MAX);
        let until = *ahead.until_ms.get_or_insert(now_ms.saturating_add(wait));
        if until <= now_ms {
            return;
        }
    }
    view.activities.pages.ahead = Some(ahead);
}

fn question_upkeep(view: &mut ViewState, sources: &Sources, now_ms: i64) {
    let asks = view.asks_about_a_page();
    let asked = view.activities.pages.asked.take().filter(|_| asks);
    if !asks {
        return;
    }
    let still = asked.and_then(|asked| Some((still_asked(sources, &asked, now_ms)?, asked)));
    view.prompt = still.as_ref().map(|(of, _)| confirm_open(sources, of));
    view.activities.pages.asked = still.map(|(_, asked)| asked);
}
