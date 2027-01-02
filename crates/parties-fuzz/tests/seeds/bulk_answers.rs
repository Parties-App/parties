//! The first inputs of `bulk_answer`: the frames of an answer behind the byte
//! that says which request they answer.

use parties_proto::bulk;
use parties_proto::bytes::Bytes;
use parties_proto::plugins::{self, PluginListing};
use parties_proto::prost::Message as _;
use parties_proto::v2::{self, PictureFormat, response};

use super::super::common::fixtures;
use super::{Seeds, png};

/// The frames of an answer as the target reads them.
fn answer(kind: u8, frames: &[v2::Response]) -> Vec<u8> {
    let mut input = vec![kind];
    for frame in frames {
        let bytes = frame.encode_to_vec();
        input.extend_from_slice(&u16::try_from(bytes.len()).expect("short").to_be_bytes());
        input.extend_from_slice(&bytes);
    }
    input
}

pub fn all() -> Seeds {
    let mut history = fixtures::history_page();
    history.messages.truncate(6);
    let pages = [
        (0, response::Payload::FetchHistory(history)),
        (
            3,
            response::Payload::ListMembers(v2::MemberPage {
                members: fixtures::member_directory(6),
                reached_end: true,
            }),
        ),
        (9, response::Payload::ListReports(reports())),
        (
            10,
            response::Payload::ListPlugins(plugins::page(PluginListing {
                plugins: vec![fixtures::plugins::listed_music()],
                included: vec![fixtures::plugins::included_quiz()],
                is_reading_included: true,
            })),
        ),
    ];
    let mut inputs: Seeds = pages
        .into_iter()
        .map(|(kind, page)| {
            answer(
                kind,
                &bulk::split_with(1, page, 700).expect("parts that fit"),
            )
        })
        .collect();
    // Two pictures were asked for: one of one part, one that is gone.
    let mut parts = bulk::picture_parts(0, PictureFormat::Png, &Bytes::from(vec![5; 300]));
    parts.push(bulk::missing_picture(1));
    inputs.push(answer(
        16 + 2,
        &[v2::Response {
            request_id: 1,
            status: None,
            payload: Some(response::Payload::FetchPicture(v2::PicturePage { parts })),
        }],
    ));
    // A picture of two parts.
    let long = Bytes::from(vec![6; parties_proto::limits::PICTURE_PART_LEN + 40]);
    let frames: Vec<v2::Response> = bulk::picture_parts(0, PictureFormat::Jpeg, &long)
        .into_iter()
        .map(|part| v2::Response {
            request_id: 1,
            status: None,
            payload: Some(response::Payload::FetchPicture(v2::PicturePage {
                parts: vec![part],
            })),
        })
        .collect();
    inputs.push(answer(7, &frames));
    let still = Bytes::from(png(16, 9));
    inputs.push(answer(
        8,
        &[v2::Response {
            request_id: 1,
            status: None,
            payload: Some(response::Payload::FetchTrackPreview(
                bulk::track_preview_page(3, 16, 9, &still),
            )),
        }],
    ));
    inputs.push(answer(
        1,
        &[bulk::failure(
            1,
            v2::Status {
                code: v2::StatusCode::NotFound.into(),
                ..v2::Status::default()
            },
        )],
    ));
    inputs
}

/// A report of a message and one of a member.
fn reports() -> v2::ReportPage {
    let about = |id, message| v2::Report {
        id,
        reporter_id: 7,
        user_id: 8,
        reason: v2::ReportReason::Insults.into(),
        note: "Second time today".to_owned(),
        message,
        state: v2::ReportState::Open.into(),
        ..v2::Report::default()
    };
    let message = v2::ReportedMessage {
        message_id: 5,
        channel_id: fixtures::general_channel(),
        text: "You idiot".to_owned(),
        attachment_names: vec!["photo.png".to_owned()],
        ..v2::ReportedMessage::default()
    };
    v2::ReportPage {
        reports: vec![about(11, Some(message)), about(10, None)],
        reached_end: true,
        former_members: vec![v2::FormerMember {
            user_id: 8,
            name: "Ada".to_owned(),
        }],
    }
}
