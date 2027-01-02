//! Going into a voice room and out of it.
//!
//! Every press goes to the engine, also one that changes nothing here. The
//! server's word for where the user is, which is all the window has, still
//! names the room they were in while a join is under way or waits: a press
//! that was dropped for it would leave the user where they do not want to
//! be. The session knows what it asked for last, and asks the server for
//! nothing when a press changes nothing
//! (`docs/architecture/08-client-design.md` section 2, "From room to room").

use parties_proto::v2::ChannelKind;

use super::super::effect::{Effect, JoinEnd, Outcome, RoomJoin, VoiceRefusal};
use super::super::source::{SessionKey, SessionSource, Sources};
use super::super::text;
use super::super::view::{Press, ViewState};
use super::{activities, front, moves_upkeep, sound, voice};
use crate::{
    model::{CenterView, VoiceBlockMenu},
    msg,
};

/// What the voice rooms need after every turn: who is taken to another one, and
/// what runs in them.
pub fn rooms_upkeep(view: &mut ViewState, sources: &Sources, now_ms: i64) {
    moves_upkeep(view, sources, now_ms);
    view.room_presses.follow(|key, room| {
        let mut sessions = sources.sessions.iter();
        sessions.any(|session| session.key == key && session.data.own_room() == Some(room))
    });
    activities::upkeep(view, sources, now_ms);
}

/// The user asks for a voice room of the party in front.
pub(super) fn join(view: &mut ViewState, sources: &Sources, room: u64) -> Vec<Effect> {
    let Some((party, session)) = front(view, sources) else {
        return Vec::new();
    };
    if session.data.channel(room, ChannelKind::Voice).is_none() {
        return Vec::new();
    }
    // A room that was joined, or clicked again, comes into view.
    view.center = CenterView::Room;
    let own = session.data.own_room();
    let heads_there = view.room_presses.heads_for(session.key, own) == Some(room);
    view.pressed(if heads_there {
        Press::OwnRoom
    } else {
        Press::OtherRoom
    });
    // What is of the room the party has them in stays with them there, also where they
    // were on the way elsewhere. Should they be taken through another one, it goes by
    // itself.
    if own != Some(room) {
        // A stream stays in the room it was shared into.
        view.watched.clear();
        view.share = None;
        view.camera = None;
        sound::close_menu(view);
    }
    vec![Effect::JoinVoice(RoomJoin {
        number: view.room_presses.into_room(session.key, room),
        session: session.key,
        party,
        channel: room,
    })]
}

/// The user wants to be in no voice room: neither in the one they are in
/// nor in one they are on the way to.
pub(super) fn leave(view: &mut ViewState, sources: &Sources) -> Vec<Effect> {
    let voice = voice(view, sources);
    let own = voice.and_then(|(_, session)| Some((session.key, session.data.own_room()?)));
    view.room_presses.out(own);
    view.pressed(Press::OtherRoom);
    // The share dialog and the camera menu are the room's; the middle of
    // the window and the watched streams are the party in front's, and go
    // only when that is the room that is left.
    if voice.map(|(party, _)| party) == view.front {
        view.leave_room_view();
        view.watched.clear();
    }
    view.share = None;
    view.camera = None;
    if view.open_menu == Some(VoiceBlockMenu::Stream) {
        view.open_menu = None;
    }
    sound::close_menu(view);
    // One session is told, and the engine takes it for all of them: also for
    // a join the sources know nothing of yet.
    voice
        .filter(|(_, session)| session.data.own_room().is_some())
        .or_else(|| sources.of_party(sources.on_the_way))
        .or(voice)
        .map(|(party, session)| Effect::LeaveVoice {
            session: session.key,
            party,
        })
        .into_iter()
        .collect()
}

/// What became of a press about the user's voice.
pub(super) fn settle(view: &mut ViewState, outcome: Outcome, now_ms: i64) {
    let (failed, error) = match outcome {
        Outcome::JoinVoice(JoinEnd { number, result }) => {
            view.room_presses.ended(number);
            let Err(error) = result else { return };
            view.activities.pages.did_not_come(number);
            (msg::failed_join_room().to_owned(), error)
        }
        Outcome::VoiceRefused(VoiceRefusal::Leave(error)) => {
            view.room_presses.stays();
            (msg::failed_leave_room().to_owned(), error)
        }
        // They may be on the way out of the room all the same.
        Outcome::VoiceRefused(VoiceRefusal::Flag { failed, error }) => (failed, error),
        _ => return,
    };
    view.failed(text::refused(&failed, &error), now_ms);
}

impl Sources {
    /// The session that has the microphone, with the id of its party's
    /// record.
    pub fn microphone_session(&self) -> Option<(u64, &SessionSource)> {
        self.of_party(self.microphone)
    }

    /// A session with the id of its party's record.
    fn of_party(&self, key: Option<SessionKey>) -> Option<(u64, &SessionSource)> {
        let key = key?;
        let session = self.sessions.iter().find(|session| session.key == key)?;
        Some((session.party?, session))
    }
}
