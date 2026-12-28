//! The cards that are open on the canvas, one for each stream the user asked
//! the numbers of.

use super::super::super::diagnostics::DiagnosticsData;
use super::super::super::source::SessionSource;
use super::super::super::view::{ViewState, WatchedStream};
use super::super::video::stream_source;
use super::{share_card, watched_card};
use crate::model::{UserId, WatchedCard};

/// The cards of the watched streams of `session` that are in view.
pub(super) fn watched(
    data: &DiagnosticsData,
    session: &SessionSource,
    view: &ViewState,
) -> Vec<WatchedCard> {
    let open = view.watched.iter();
    let open = open.filter(|shown| view.watched.has_card_in_view(shown));
    open.filter_map(|shown| card(data, session, shown))
        .collect()
}

fn card(
    data: &DiagnosticsData,
    session: &SessionSource,
    shown: &WatchedStream,
) -> Option<WatchedCard> {
    let stream = session.data.stream(shown.owner, shown.kind)?;
    let card = if stream.own {
        share_card(data, session, stream.kind)
    } else {
        watched_card(data, session, stream)
    };
    Some(WatchedCard {
        stream: (UserId(shown.owner), stream_source(shown.kind)),
        card,
    })
}
