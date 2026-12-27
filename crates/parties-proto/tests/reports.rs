//! Reports on the wire (`docs/architecture/07-server-management.md`
//! section 12): the bytes of the requests, the page over its frames, and the
//! rule of the note.

mod common;

use std::borrow::Cow;
use std::time::Duration;

use bytes::BytesMut;
use common::{fixtures, hex};
use parties_proto::bulk::{self, BulkCollector};
use parties_proto::frame::FrameCodec;
use parties_proto::limits::{
    MAX_ATTACHMENTS_PER_MESSAGE, MAX_BULK_FRAME_LEN, MAX_FILE_NAME_CHARS, MAX_MENTIONS_PER_MESSAGE,
    MAX_MESSAGE_CHARS_CEILING, MAX_OPEN_REPORTS_OF_FORMER_MEMBERS, MAX_OPEN_REPORTS_PER_MEMBER,
    MAX_REPORT_NOTE_CHARS, MAX_REPORTS, MAX_REPORTS_PER_WINDOW, REPORT_PAGE, REPORT_RETENTION,
    REPORT_WINDOW,
};
use parties_proto::prost::Message as _;
use parties_proto::snapshot::{ReadyAssembler, ReadyFrames};
use parties_proto::text::{self, TextError};
use parties_proto::v2::{
    ClientFrame, ListReports, Mentions, Ready, Report, ReportPage, ReportReason, ReportState,
    ReportedMessage, ServerHandshake, SettleReport, SubmitReport, client_frame::Body,
    response::Payload, server_handshake, submit_report::Subject,
};

fn request(request_id: u32, body: Body) -> ClientFrame {
    ClientFrame {
        request_id,
        reason: String::new(),
        body: Some(body),
    }
}

#[test]
fn the_requests_have_these_bytes() {
    let report = Body::SubmitReport(SubmitReport {
        subject: Some(Subject::MessageId(300)),
        reason: ReportReason::Insults.into(),
        note: "hi".to_owned(),
    });
    // submit_report = 106: key d2 06.
    assert_eq!(
        request(1, report).encode_to_vec(),
        hex("08 01 d2 06 09 08 ac 02 18 02 22 02 68 69")
    );
    let settle = Body::SettleReport(SettleReport {
        report_id: 9,
        outcome: ReportState::DealtWith.into(),
    });
    // settle_report = 107: key da 06.
    assert_eq!(
        request(2, settle).encode_to_vec(),
        hex("08 02 da 06 04 08 09 10 02")
    );
    let list = Body::ListReports(ListReports {
        before_id: 7,
        limit: 25,
        settled: true,
    });
    // list_reports = 233: key ca 0e.
    assert_eq!(
        request(3, list).encode_to_vec(),
        hex("08 03 ca 0e 06 08 07 10 19 18 01")
    );
}

#[test]
fn the_bounds_are_pinned() {
    assert_eq!(MAX_REPORT_NOTE_CHARS, 500);
    assert_eq!((REPORT_PAGE.default, REPORT_PAGE.max), (25, 50));
    assert_eq!(MAX_REPORTS_PER_WINDOW, 10);
    assert_eq!(REPORT_WINDOW, Duration::from_secs(600));
    assert_eq!(MAX_OPEN_REPORTS_PER_MEMBER, 20);
    assert_eq!(MAX_OPEN_REPORTS_OF_FORMER_MEMBERS, 200);
    assert_eq!(MAX_REPORTS, 2000);
    assert_eq!(REPORT_RETENTION, Duration::from_secs(30 * 86_400));
    // One person who leaves and joins again and again never fills the store.
    // Many keys that are members at the same time can.
    const {
        assert!(MAX_OPEN_REPORTS_OF_FORMER_MEMBERS + MAX_OPEN_REPORTS_PER_MEMBER < MAX_REPORTS / 5);
    }
}

/// A report with as much in it as anybody can put there: a message of the
/// longest a server allows, of four bytes a character.
fn largest_report() -> Report {
    let id = u64::MAX >> 1;
    let long = |chars: usize| "\u{1F600}".repeat(chars);
    Report {
        id,
        reporter_id: id,
        user_id: id,
        reason: ReportReason::Other.into(),
        note: long(MAX_REPORT_NOTE_CHARS),
        message: Some(ReportedMessage {
            message_id: id,
            channel_id: id,
            text: long(MAX_MESSAGE_CHARS_CEILING as usize),
            attachment_names: vec![long(MAX_FILE_NAME_CHARS); MAX_ATTACHMENTS_PER_MESSAGE],
            mentions: Some(Mentions {
                user_ids: vec![id; MAX_MENTIONS_PER_MESSAGE],
                role_ids: vec![id; MAX_MENTIONS_PER_MESSAGE],
                everyone: true,
            }),
            deleted: true,
        }),
        state: ReportState::Dismissed.into(),
        settled_by: id,
        settled_at_ms: id,
    }
}

#[test]
fn a_page_of_the_largest_reports_fits_its_frames_and_comes_back() {
    let page = ReportPage {
        reports: vec![largest_report(); REPORT_PAGE.max as usize],
        reached_end: true,
        former_members: Vec::new(),
    };
    let frames = bulk::split(4, Payload::ListReports(page.clone())).expect("every report fits");
    assert!(
        frames
            .iter()
            .all(|frame| frame.encoded_len() <= MAX_BULK_FRAME_LEN)
    );
    let asked = request(
        4,
        Body::ListReports(ListReports {
            limit: u32::MAX,
            ..ListReports::default()
        }),
    );
    let mut collector = BulkCollector::new(&asked).expect("a bulk request");
    assert_eq!(collector.max_entries(), REPORT_PAGE.max as usize);
    for frame in frames {
        collector.push(frame).expect("belongs to the page");
    }
    let result = collector.finish().expect("a page");
    assert_eq!(result.payload, Some(Payload::ListReports(page)));
}

#[test]
fn a_client_takes_no_more_reports_than_it_asked_for() {
    let asked = request(4, Body::ListReports(ListReports::default()));
    let mut collector = BulkCollector::new(&asked).expect("a bulk request");
    assert_eq!(collector.max_entries(), REPORT_PAGE.default as usize);
    let page = ReportPage {
        reports: vec![Report::default(); REPORT_PAGE.default as usize + 1],
        ..ReportPage::default()
    };
    let frames = bulk::split(4, Payload::ListReports(page)).expect("splits");
    assert!(
        frames
            .into_iter()
            .try_for_each(|frame| collector.push(frame))
            .is_err()
    );
}

#[test]
fn the_number_of_open_reports_survives_a_snapshot_of_many_frames() {
    let ready = Ready {
        members: fixtures::member_directory(400),
        ..fixtures::ready()
    };
    assert_ne!(ready.open_reports, 0);
    let frames = ReadyFrames::split_with(ready.clone(), 4096).expect("splits");
    assert!(frames.len() > 1);
    let mut assembler = ReadyAssembler::new();
    let mut whole = None;
    for frame in frames.frames() {
        let handshake: ServerHandshake = FrameCodec::CONTROL
            .decode_message(&mut BytesMut::from(&**frame))
            .expect("well-formed")
            .expect("complete");
        let Some(server_handshake::Kind::Ready(part)) = handshake.kind else {
            panic!("a part of the snapshot");
        };
        whole = assembler.push(part).expect("fits");
    }
    assert_eq!(whole, Some(ready));
}

#[test]
fn a_note_is_cleaned_and_bounded_and_keeps_its_emoji() {
    assert_eq!(text::report_note(""), Ok(Cow::Borrowed("")));
    assert_eq!(
        text::report_note("  one\r\ntwo\rthree \n").as_deref(),
        Ok("one\ntwo\nthree")
    );
    // A family, which the rule of names refuses for its zero-width joiners.
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    assert_eq!(text::report_note(family).as_deref(), Ok(family));
    assert_eq!(
        text::report_note("a\0b"),
        Err(TextError::Forbidden {
            character: '\0',
            index: 1
        })
    );
    let longest = "\u{1F600}".repeat(MAX_REPORT_NOTE_CHARS);
    assert_eq!(text::report_note(&longest).as_deref(), Ok(&*longest));
    assert_eq!(
        text::report_note(&"x".repeat(MAX_REPORT_NOTE_CHARS + 1)),
        Err(TextError::TooLong {
            chars: 501,
            max: 500
        })
    );
}
