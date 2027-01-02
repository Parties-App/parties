//! What a server part hears.

use crate::message::NotAMessage;
use crate::server::{Activity, ChatMessage, Command, Presence, SoundEnd, View};

/// Something happened. What the pages say is an `M`, and what alarms are about
/// an `A`; [`EventOf`](super::EventOf) has them from the server part.
#[derive(Clone, Debug, PartialEq)]
pub enum Event<M, A> {
    /// The first event of every run, and again when the settings or the channels of
    /// the plugin were changed, or when more people came and went than could
    /// wait. What was asked of the settings, of the channels and of who is in
    /// voice may be wrong now.
    Configured,
    /// An activity began, or was there before this run (`resumed`).
    ActivityStarted(Activity),
    /// It is over, and its pages are closed.
    ActivityEnded(Activity),
    /// Somebody opened a page. It knows nothing yet: say what it has to show.
    ViewOpened(View),
    /// It is closed, and nothing can be sent there any more.
    ViewClosed(View),
    /// A page said something. Whose it is, the server says: nobody can claim
    /// to be somebody else. What is said may be anything that fits the type.
    Message(View, M),
    /// A page sent what is no message of this plugin. Yours do not: somebody
    /// has another client, and nothing has to be done about it.
    Garbled(View, NotAMessage),
    /// Somebody came into a voice channel the plugin is on for.
    VoiceJoined(Presence),
    /// Somebody left one.
    VoiceLeft(Presence),
    /// Somebody gave a command of the plugin, to be answered within ten
    /// seconds ([`Party::answer`](super::Party::answer)).
    Command(Command),
    /// Something was written in a channel the plugin is on for, with the
    /// capability `chat-read`.
    ChatMessage(ChatMessage),
    /// A sound of the plugin is over.
    SoundEnded(SoundEnd),
    /// The time of an alarm has come ([`Party::wake_at`](super::Party::wake_at)).
    Alarm(A),
    /// The last event. Five seconds are left to write down what is to be kept.
    Stopping,
}

impl<M, A> Event<M, A> {
    /// What it is called in the log.
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Configured => "configured",
            Self::ActivityStarted(_) => "activity started",
            Self::ActivityEnded(_) => "activity ended",
            Self::ViewOpened(_) => "page opened",
            Self::ViewClosed(_) => "page closed",
            Self::Message(..) => "message of a page",
            Self::Garbled(..) => "garbled message of a page",
            Self::VoiceJoined(_) => "voice joined",
            Self::VoiceLeft(_) => "voice left",
            Self::Command(_) => "command",
            Self::ChatMessage(_) => "message of the chat",
            Self::SoundEnded(_) => "sound ended",
            Self::Alarm(_) => "alarm",
            Self::Stopping => "stopping",
        }
    }
}
