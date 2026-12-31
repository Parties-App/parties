//! Whole pages, from either side, and some that break a rule.

use parties_proto::bytes::Bytes;
use parties_proto::prost::Message;
use parties_proto::v2::page_client_frame::Kind as FromClient;
use parties_proto::v2::page_server_frame::Kind as FromServer;
use parties_proto::v2::{
    OpenPage, PageClientFrame, PageCredit, PageEnd, PageEndReason, PagePicture, PageServerFrame,
};

use super::super::Seeds;

pub fn all() -> Seeds {
    let message = |len| FromClient::Message(Bytes::from(vec![b'm'; len]));
    let picture = |name: &str| FromClient::Picture(name.to_owned());
    let open = |language: &str| {
        FromClient::Open(OpenPage {
            activity_id: 7,
            language: language.to_owned(),
        })
    };
    let part = |name: &str, len, data: &'static [u8]| {
        FromServer::Picture(PagePicture {
            name: name.to_owned(),
            len,
            data: Bytes::from_static(data),
        })
    };
    let taken = |messages, bytes| FromServer::Taken(PageCredit { messages, bytes });
    let end = FromServer::End(PageEnd {
        reason: PageEndReason::Restarted.into(),
        retry_after_ms: 500,
    });
    let said = FromServer::Message(Bytes::from_static(b"a move"));
    vec![
        of_client(vec![
            open("en"),
            picture("cover"),
            message(10),
            message(0),
            FromClient::Taken(1064),
            message(300),
        ]),
        of_client(vec![open("no tag")]),
        of_client(vec![message(16 * 1024 + 1)]),
        of_client(vec![message(0); 100]),
        of_client(vec![FromClient::Taken(0)]),
        of_client(vec![FromClient::Taken(u32::MAX)]),
        of_client(vec![picture("")]),
        of_server(vec![
            FromServer::PartyTimeMs(1_790_000_000_000),
            said,
            taken(2, 200),
            part("cover", 9, b"one "),
            taken(1, 100),
            part("", 0, b"whole"),
            part("cover", 0, b""),
            end,
        ]),
        of_server(vec![part("cover", 9, b"one "), part("back", 4, b"else")]),
        of_server(vec![part("cover", u32::MAX, b"endless")]),
        of_server(vec![part("cover", 3, b"too long")]),
        of_server(vec![part("", 0, b"a part of nothing")]),
        of_server(vec![taken(65, 0)]),
    ]
}

fn of_client(kinds: Vec<FromClient>) -> Vec<u8> {
    let kinds = kinds.into_iter().map(Some);
    stream(0, kinds.map(|kind| PageClientFrame { kind }))
}

fn of_server(kinds: Vec<FromServer>) -> Vec<u8> {
    let kinds = kinds.into_iter().map(Some);
    stream(1, kinds.map(|kind| PageServerFrame { kind }))
}

fn stream(whose: u8, frames: impl Iterator<Item = impl Message>) -> Vec<u8> {
    let mut stream = vec![whose];
    for frame in frames {
        let frame = frame.encode_to_vec();
        let len = u16::try_from(frame.len()).expect("a short frame");
        stream.extend(len.to_be_bytes());
        stream.extend(frame);
    }
    stream
}
