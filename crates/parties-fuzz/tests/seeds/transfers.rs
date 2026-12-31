//! The headers of the streams that carry files.

use parties_proto::bytes::Bytes;
use parties_proto::ids::AttachmentId;
use parties_proto::prost::Message as _;
use parties_proto::transfer::{self, Download};
use parties_proto::v2::{self, PictureFormat};

use super::super::common::fixtures;
use super::Seeds;

pub fn headers() -> Seeds {
    let part_of_a_plugin = Download::PluginPart {
        plugin: "org.example.dice".to_owned(),
        sha512: [9; 64],
    };
    vec![
        v2::UploadHeader {
            token: Bytes::from_static(&[8; 32]),
            resume: false,
        }
        .encode_to_vec(),
        v2::BeginUpload {
            channel_id: fixtures::general_channel(),
            name: "notes.txt".to_owned(),
            size: 12_000,
            sha512: Bytes::from_static(&[9; 64]),
            ..v2::BeginUpload::default()
        }
        .encode_to_vec(),
        v2::PictureUploadHeader {
            format: PictureFormat::Png.into(),
            size: 20_000,
            ..v2::PictureUploadHeader::default()
        }
        .encode_to_vec(),
        transfer::preview_header(7, 9000).encode_to_vec(),
        Download::Attachment(AttachmentId(fixtures::message_id(1, 2)))
            .header(500_000)
            .encode_to_vec(),
        part_of_a_plugin.header(500_000).encode_to_vec(),
    ]
}
