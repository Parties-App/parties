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
use super::super::view::{
    AheadPage, AskedPage, OpenPage, PageEnd, PageOf, PageStage, RoomShows, ViewState,
};
use super::{rooms, save, show_party};
use crate::model::{
    ActivityRef, CenterView, Confirm, ConfirmAction, PageNumber, PageOffer, Prompt,
};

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
    // On the way to another channel they come back for it.
    let own_room = session.data.own_room();
    let goes_on = view.room_presses.ahead();
    let stays =
        goes_on.is_none_or(|press| press.session == session.key && Some(press.room) == own_room);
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
        view.activities.pages.ahead = None;
        view.bring_page_to_front();
    } else if let Some(of) = page_of(sources, activity, now_ms) {
        come_in(view, sources, of);
    }
}

/// Opens the page, or asks whether it is to be opened.
fn come_in(view: &mut ViewState, sources: &Sources, of: PageOf) {
    // The user wants this one from now on, and no other they are on the way to.
    view.activities.pages.ahead = None;
    if sources.client.settings.plugins.trusts(&of.plugin) {
        view.begin_page(of, None);
        return;
    }
    // A dialog the user has under their hand is not taken from them.
    if view.prompt.is_none() {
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

/// Closes a page for the user alone.
pub(super) fn close(view: &mut ViewState, number: PageNumber) {
    if view.activities.pages.named(number).is_some() {
        view.close_page();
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
    let on_show = room_on_show(view, sources).is_some_and(|(_, it, _)| it.key == of.session);
    Some(PageWish {
        page: page.number(),
        session: of.session,
        activity: of.activity.id,
        plugin: of.plugin.plugin.clone(),
        code: of.code,
        all_the_same: page.all_the_same,
        seen: view.shown && page.in_front && on_show,
    })
}

/// What the middle of the room shows now.
pub(super) fn room_shows(view: &ViewState) -> RoomShows {
    RoomShows {
        canvas: view.watched.canvas(),
        page: view.activities.pages.last(),
    }
}

/// Opens the pages of what the user started and what began: that is what they
/// started it for. Not where they went elsewhere meanwhile, opened something else
/// or are on the way to another page. The starts are over with it.
pub(super) fn begun(view: &mut ViewState, sources: &Sources, now_ms: i64) {
    let shown = room_on_show(view, sources);
    let shown = shown.map(|(party, session, room)| (party, session.key, room));
    let shows = room_shows(view);
    let stays = view.activities.pages.ahead.is_none();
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
        if let Some((party, ..)) = here.filter(|_| stays && start.from() == shows) {
            began = Some(ActivityRef {
                party: crate::model::PartyId(party),
                id: activity.id,
            });
        }
        false
    });
    if let Some(of) = began.and_then(|activity| page_of(sources, activity, now_ms)) {
        come_in(view, sources, of);
    }
}

fn session(sources: &Sources, key: SessionKey) -> Option<&SessionSource> {
    sources.sessions.iter().find(|session| session.key == key)
}

/// A member ended an activity for everybody. Whether the frame of its page says
/// so: then no notice does. Whoever ended it themselves has nothing to be told,
/// and its page closes.
pub(super) fn ended_by(
    view: &mut ViewState,
    sources: &Sources,
    session: SessionKey,
    (activity, by): (&v2::Activity, u64),
) -> bool {
    let is_shown = room_on_show(view, sources).is_some_and(|(_, it, _)| it.key == session);
    let Some(data) = self::session(sources, session).map(|it| &it.data) else {
        return false;
    };
    let Some(page) = view.activities.pages.open_mut() else {
        return false;
    };
    if (page.of.session, page.of.activity.id) != (session, activity.id) || !may_be_that(page) {
        return false;
    }
    if by == data.user_id {
        view.close_page();
        return false;
    }
    let who = data.member_name(by).to_owned();
    page.stage = PageStage::Over(PageEnd::EndedBy(who));
    is_shown && page.in_front
}

/// Whether the page is over, if it is, because its activity is. The page may hear
/// of the end first, and not by whom.
fn may_be_that(page: &OpenPage) -> bool {
    match &page.stage {
        PageStage::Over(PageEnd::Page(end)) => {
            matches!(end, PluginPageEnd::ActivityEnded | PluginPageEnd::NotFound)
        }
        PageStage::Over(_) => false,
        _ => true,
    }
}

/// How far the page with this number is, as the task that runs it says.
pub(super) fn stands(view: &mut ViewState, number: PageNumber, stage: PageStage) {
    match stage {
        // It has nothing to say: the session is gone, or the page was closed.
        PageStage::Over(PageEnd::Page(PluginPageEnd::Closed | PluginPageEnd::Left(_))) => {
            close(view, number);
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
    arrival(view, sources, now_ms);
    question_upkeep(view, sources, now_ms);
}

fn page_upkeep(view: &mut ViewState, sources: &Sources) {
    let Some(page) = view.activities.pages.open_mut() else {
        return;
    };
    let data = session(sources, page.of.session).map(|session| &session.data);
    let Some(data) = data.filter(|data| room_of(data) == Some(page.of.room)) else {
        view.activities.pages.goes_with_its_room();
        return;
    };
    let found = data.plugins.activities.get(page.of.activity.id);
    if let Some(found) = found {
        page.of.names = names_of(data, found);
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
    // Whichever was opened last has the middle. What is over in its line has
    // nothing to come back to.
    if page.in_front && view.watched.has_canvas() || (!page.in_front && page.is_over()) {
        view.activities.pages.put_away();
    }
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
/// they turned to meanwhile, and nothing after a way that led nowhere.
fn arrival(view: &mut ViewState, sources: &Sources, now_ms: i64) {
    let Some(mut ahead) = view.activities.pages.ahead.take() else {
        return;
    };
    let party = ahead.activity.party.0;
    let looks = view.front == Some(party)
        && view.view == crate::model::View::Party(ahead.activity.party)
        && view.party_settings.is_none()
        && view.center == CenterView::Room;
    let Some(session) = session(sources, ahead.session).filter(|_| looks) else {
        return;
    };
    match view.room_presses.ahead() {
        Some(press) if press.number != ahead.press => return,
        Some(_) => {}
        // The party says where the user is beside its answer.
        None => {
            if session.data.own_room() == Some(ahead.room) {
                show_page(view, sources, (ahead.session, ahead.activity), now_ms);
                return;
            }
            let wait = i64::try_from(PAGE_ROOM_WITHIN.as_millis()).unwrap_or(i64::MAX);
            let until = *ahead.until_ms.get_or_insert(now_ms.saturating_add(wait));
            if until <= now_ms {
                return;
            }
        }
    }
    view.activities.pages.ahead = Some(ahead);
}

fn question_upkeep(view: &mut ViewState, sources: &Sources, now_ms: i64) {
    let asks = matches!(
        &view.prompt,
        Some(Prompt::Confirm(Confirm {
            action: ConfirmAction::OpenActivity(_),
            ..
        }))
    );
    let asked = view.activities.pages.asked.take().filter(|_| asks);
    if !asks {
        return;
    }
    let still = asked.and_then(|asked| Some((still_asked(sources, &asked, now_ms)?, asked)));
    view.prompt = still.as_ref().map(|(of, _)| confirm_open(sources, of));
    view.activities.pages.asked = still.map(|(_, asked)| asked);
}
