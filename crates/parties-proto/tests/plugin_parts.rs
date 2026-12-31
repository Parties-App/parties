//! A download that names a part of a plugin
//! (`docs/architecture/03-protocol-v2.md` section 7).

mod common;

use bytes::Bytes;
use common::hex;
use parties_proto::ids::AttachmentId;
use parties_proto::limits::CONTENT_HASH_LEN;
use parties_proto::prost::Message as _;
use parties_proto::transfer::{self, Download, TransferError};
use parties_proto::v2::{DownloadHeader, StatusCode};

#[test]
fn a_part_of_a_plugin_golden_bytes() {
    let part = Download::PluginPart {
        plugin: "a.b".to_owned(),
        sha512: [0xEE; CONTENT_HASH_LEN],
    };
    // plugin_part = 3, in it plugin_id = 1 and sha512 = 2.
    let expected = [hex("1a 47 0a 03 61 2e 62 12 40"), vec![0xEE; 64]].concat();
    assert_eq!(part.header(0).encode_to_vec(), expected);
}

#[test]
fn a_download_names_an_attachment_or_a_part_of_a_plugin() {
    let part = |plugin: &str| Download::PluginPart {
        plugin: plugin.to_owned(),
        sha512: [7; CONTENT_HASH_LEN],
    };
    let longest = part(&"p".repeat(64));
    for file in [Download::Attachment(AttachmentId(9)), part("a.b"), longest] {
        assert_eq!(transfer::downloaded(&file.header(5)), Ok(file));
    }
    // What an older server reads of the second: an attachment nobody has.
    assert_eq!(part("a.b").header(0).attachment_id, 0);

    let refused = |plugin: &str, change: fn(&mut DownloadHeader)| {
        let mut header = part(plugin).header(0);
        change(&mut header);
        let error = transfer::downloaded(&header).expect_err("no download");
        assert_eq!(error.status_code(), StatusCode::Invalid);
        error
    };
    let two = refused("a.b", |header| header.attachment_id = 1);
    assert_eq!(two, TransferError::TwoFiles);
    for id in ["", &"p".repeat(65)] {
        assert_eq!(refused(id, |_| ()), TransferError::BadPluginId);
    }
    let short = |header: &mut DownloadHeader| {
        let part = header.plugin_part.as_mut().expect("a part");
        part.sha512 = Bytes::from_static(&[7; 63]);
    };
    assert_eq!(refused("a.b", short), TransferError::BadHash { len: 63 });
}
