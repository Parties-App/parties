//! The stream of an open page of a plugin, as either side reads it: a member of
//! the server writes the one half, and the server the other.

use core::mem::discriminant;

use parties_proto::limits::{
    MAX_LANGUAGE_LEN, MAX_PAGE_LEN, MAX_PAGE_MESSAGES, MAX_PAGE_PICTURE_LEN, MAX_PAGE_PICTURE_NAME,
    MAX_PAGE_REQUEST_LEN, PAGE_PICTURE_PART_LEN, PAGE_WINDOW,
};
use parties_proto::plugins::page::{
    PictureParts, Took, UnderWay, Untaken, check_open, check_picture_name, cost,
};
use parties_proto::v2::page_client_frame::Kind as FromClient;
use parties_proto::v2::page_server_frame::Kind as FromServer;
use parties_proto::v2::{PageClientFrame, PageCredit, PageServerFrame};

use super::{message, room};
use crate::Reached;
use crate::alloc::{bounded, live};

/// The frames of one page. The first byte says whose they are; then each has
/// its length in two bytes.
pub(super) fn plugin_page(data: &[u8]) -> Reached {
    let Some((&whose, rest)) = data.split_first() else {
        return Reached::at("nothing");
    };
    if whose % 2 == 0 {
        read_by_server(rest)
    } else {
        read_by_client(rest)
    }
}

fn next_frame<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (len, after) = rest.split_first_chunk::<2>()?;
    let len = usize::from(u16::from_be_bytes(*len)).min(after.len());
    let (frame, after) = after.split_at(len);
    *rest = after;
    Some(frame)
}

/// The server keeps what the page sends until the plugin takes it, and counts
/// what the page says it took of what it was sent before.
fn read_by_server(mut rest: &[u8]) -> Reached {
    let (mut untaken, mut under_way) = (Untaken::default(), UnderWay::default());
    // The page was sent as much as it may get.
    let mut on_the_way = 0;
    while under_way.has_room(cost(1000), PAGE_WINDOW) {
        under_way.send(cost(1000));
        on_the_way += cost(1000);
    }
    let mut kept: Vec<Vec<u8>> = Vec::with_capacity(MAX_PAGE_MESSAGES);
    let before = live();
    let mut frames = 0_u32;
    while let Some(frame) = next_frame(&mut rest) {
        let Some(frame) = message::<PageClientFrame>(frame, 40) else {
            return Reached::at("malformed");
        };
        let checked = match &frame.kind {
            None => Ok(()),
            Some(FromClient::Open(open)) => check_open(open).inspect(|()| {
                assert!((1..=MAX_LANGUAGE_LEN).contains(&open.language.len()));
            }),
            Some(FromClient::Message(data)) => untaken.keep(data).map(|data| {
                assert!(data.len() <= MAX_PAGE_REQUEST_LEN);
                kept.push(data);
            }),
            Some(FromClient::Taken(taken)) => under_way.take(*taken).inspect(|()| {
                assert!(*taken > 0 && *taken as usize <= on_the_way);
                on_the_way -= *taken as usize;
            }),
            Some(FromClient::Picture(name)) => check_picture_name(name).inspect(|()| {
                assert!((1..=MAX_PAGE_PICTURE_NAME).contains(&name.chars().count()));
            }),
        };
        assert!(kept.len() <= MAX_PAGE_MESSAGES);
        let len = kept.iter().map(Vec::len).sum::<usize>();
        assert!(len <= MAX_PAGE_LEN);
        let place = frame.kind.as_ref().map(discriminant);
        // What counts is all that is left of the frame, or a page could hold
        // far more than its bound with short messages in long frames.
        drop(frame);
        let held = live() - before;
        assert!(held <= len.cast_signed(), "{held} bytes are held for {len}");
        if let Err(error) = checked {
            return Reached::at(("a page broke a rule", place, discriminant(&error)));
        }
        // The plugin takes one now and then, and the page has room for it again.
        frames += 1;
        if frames.is_multiple_of(3)
            && let Some(data) = kept.pop()
        {
            let bytes = u32::try_from(data.len()).expect("a short message");
            let taken = PageCredit { messages: 1, bytes };
            assert_eq!(untaken.take(taken), Ok(()), "it was sent");
        }
    }
    Reached::at(("a page", frames.min(4), kept.len().min(4)))
}

/// The client puts pictures together, and never holds more than one of the
/// longest that is not whole.
fn read_by_client(mut rest: &[u8]) -> Reached {
    let mut untaken = Untaken::default();
    for _ in 0..MAX_PAGE_MESSAGES {
        untaken.send(100).expect("there is room");
    }
    let (mut parts, mut took) = (PictureParts::default(), Took::default());
    let mut reached = Reached::at("nothing said");
    let mut whole = 0_u32;
    while let Some(frame) = next_frame(&mut rest) {
        let len = frame.len();
        let Some(frame) = message::<PageServerFrame>(frame, 40) else {
            return Reached::at("malformed");
        };
        let place = frame.kind.as_ref().map(discriminant);
        let arrived = match &frame.kind {
            Some(FromServer::Message(data)) => took.message(data.len()).map(|_| None),
            Some(FromServer::Taken(credit)) => untaken.take(*credit).map(|()| {
                assert!(credit.messages > 0);
                None
            }),
            Some(FromServer::Picture(part)) => {
                // The room grows with the parts, up to that of the longest.
                let most = room(len, 40) + MAX_PAGE_PICTURE_LEN;
                bounded(most, || parts.add(part))
            }
            Some(FromServer::End(end)) => {
                // A reason this client does not know is none.
                let _ = end.reason();
                return Reached::at(("the end", whole.min(3)));
            }
            Some(FromServer::PartyTimeMs(_)) | None => Ok(None),
        };
        match arrived {
            Ok(None) => {}
            Ok(Some(picture)) => {
                assert!((1..=MAX_PAGE_PICTURE_NAME).contains(&picture.name.chars().count()));
                let len = picture.file.as_ref().map_or(1, |file| file.len());
                assert!((1..=MAX_PAGE_PICTURE_LEN).contains(&len));
                whole += 1;
            }
            Err(error) => {
                return Reached::at(("a server broke a rule", place, discriminant(&error)));
            }
        }
        reached = Reached::at((place, whole.min(3), len > PAGE_PICTURE_PART_LEN));
    }
    reached
}
