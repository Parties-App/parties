//! The types of the streams and their priorities, pinned
//! (`docs/architecture/03-protocol-v2.md` section 2). They are the protocol, as
//! the numbers in `constants.rs` are.

use parties_proto::codes::StreamResetCode;
use parties_proto::stream::{StreamDirection, StreamType, UnknownStreamType, priority};
use parties_proto::varint::VarInt;

#[rustfmt::skip]
const STREAM_TYPES: &[(StreamType, u32, StreamDirection, bool)] = &[
    (StreamType::Control,       0x00, StreamDirection::Bidirectional,  true),
    (StreamType::Bulk,          0x01, StreamDirection::Bidirectional,  false),
    (StreamType::Upload,        0x02, StreamDirection::Bidirectional,  false),
    (StreamType::Download,      0x03, StreamDirection::Bidirectional,  false),
    (StreamType::PictureUpload, 0x04, StreamDirection::Bidirectional,  false),
    (StreamType::Plugin,        0x05, StreamDirection::Bidirectional,  false),
    (StreamType::VideoFrame,    0x10, StreamDirection::Unidirectional, false),
];

#[test]
fn stream_types_are_pinned() {
    assert_eq!(StreamType::ALL.len(), STREAM_TYPES.len());
    for (&(stream_type, code, direction, before_auth), listed) in
        STREAM_TYPES.iter().zip(StreamType::ALL)
    {
        assert_eq!(listed, stream_type);
        assert_eq!(stream_type.code(), code, "{stream_type:?}");
        assert_eq!(stream_type.direction(), direction, "{stream_type:?}");
        assert_eq!(
            stream_type.allowed_before_authentication(),
            before_auth,
            "{stream_type:?}"
        );
        assert_eq!(StreamType::from_code(u64::from(code)), Ok(stream_type));
        assert_eq!(
            StreamType::try_from(VarInt::from_u32(code)),
            Ok(stream_type)
        );
        assert_eq!(VarInt::from(stream_type).get(), u64::from(code));

        // Every type is one byte on the wire: the byte is the number.
        let mut encoded = Vec::new();
        stream_type.encode(&mut encoded);
        assert_eq!(encoded, [u8::try_from(code).expect("one byte")]);
        assert_eq!(StreamType::decode(&encoded), Ok(Some((stream_type, 1))));
    }
}

#[test]
fn an_unknown_stream_type_resets_the_stream_and_keeps_the_connection() {
    let known: Vec<u64> = STREAM_TYPES.iter().map(|row| u64::from(row.1)).collect();
    for code in (0..0x40).filter(|code| !known.contains(code)) {
        let error = StreamType::from_code(code).expect_err("not a stream type");
        assert_eq!(error, UnknownStreamType(code));
        assert_eq!(error.reset_code(), StreamResetCode::UnknownStreamType);
        let byte = u8::try_from(code).expect("one byte");
        assert_eq!(StreamType::decode(&[byte]), Err(UnknownStreamType(code)));
    }
    // A type from a newer version may need more than one byte.
    assert_eq!(
        StreamType::decode(&[0x7B, 0xBD]),
        Err(UnknownStreamType(15_293))
    );
}

#[test]
fn a_stream_type_that_has_not_arrived_yet_is_not_an_error() {
    assert_eq!(StreamType::decode(&[]), Ok(None));
    // The first byte of a two-byte integer.
    assert_eq!(StreamType::decode(&[0x40]), Ok(None));
    // The type may be written on more bytes than it needs.
    assert_eq!(
        StreamType::decode(&[0x40, 0x10]),
        Ok(Some((StreamType::VideoFrame, 2)))
    );
}

#[test]
fn stream_priorities_are_ordered_as_the_document_orders_them() {
    // Control above video, keyframes above delta frames, video above the pages
    // of plugins, those above bulk, files last (section 2).
    const {
        assert!(priority::CONTROL > priority::VIDEO_KEYFRAME);
        assert!(priority::VIDEO_KEYFRAME > priority::VIDEO_DELTA);
        assert!(priority::VIDEO_DELTA > priority::PLUGIN);
        assert!(priority::PLUGIN > priority::BULK);
        assert!(priority::BULK > priority::FILE);
    }
    #[rustfmt::skip]
    let expected = [
        (StreamType::Control,       100),
        (StreamType::Bulk,          0),
        (StreamType::Upload,        -50),
        (StreamType::Download,      -50),
        (StreamType::PictureUpload, -50),
        (StreamType::Plugin,        25),
        (StreamType::VideoFrame,    50),
    ];
    for ((stream_type, value), listed) in expected.into_iter().zip(StreamType::ALL) {
        assert_eq!(listed, stream_type);
        assert_eq!(priority::of(stream_type), value, "{stream_type:?}");
    }
    assert_eq!(priority::VIDEO_KEYFRAME, 60);
}
