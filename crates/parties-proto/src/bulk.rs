//! Bulk request streams (`docs/architecture/03-protocol-v2.md` section 7).
//!
//! A bulk stream has the type [`StreamType::Bulk`](crate::stream::StreamType)
//! and carries frames with the limit [`FrameCodec::BULK`](crate::frame::FrameCodec):
//!
//! 1. The client writes one [`ClientFrame`] whose body is a request of the
//!    area Bulk, or `ListPlugins`, and finishes its side.
//! 2. The server writes one or more [`Response`] frames and finishes the
//!    stream. A frame with a status other than OK refuses the request or
//!    reports a failure: it has no page, nothing follows it, and what came
//!    before it is discarded. Otherwise every frame carries a part of the
//!    request's page. The receiver appends the repeated fields of the page
//!    in the order received; every other field is sent in one frame only.
//!    The names of former members ([`crate::names`]) follow the entries.
//! 3. The end of the stream is the end of the result. A stream that is
//!    reset has no result, whatever frames arrived; either side resets with
//!    [`StreamResetCode::Cancelled`](crate::codes::StreamResetCode).
//!
//! [`split`] is the server's side: it spreads a page over frames.
//! [`BulkCollector`] is the client's side: it puts the frames back together
//! and holds the server to the number of entries the request allows. The lists
//! within an entry are cut when its frame comes, so a server cannot make a
//! client buffer without bound.
//!
//! The preview picture of a video track is larger than a frame too:
//! [`track_preview_page`] cuts one into the parts of its page, and
//! [`track_preview`] puts it together and checks it
//! (`docs/architecture/03-protocol-v2.md` section 6.6).
//!
//! Profile pictures are larger than a frame. `FetchPicture` therefore
//! returns [`PicturePart`]s: [`picture_parts`] cuts a picture, [`pictures`]
//! joins the parts and checks their order and sizes. Checking the bytes
//! against the hash is the caller's: this crate does not hash.
//!
//! # Example
//!
//! ```
//! use parties_proto::bulk::{self, BulkCollector};
//! use parties_proto::v2::{
//!     ClientFrame, FetchHistory, HistoryPage, Message, client_frame, response,
//! };
//!
//! let request = ClientFrame {
//!     request_id: 3,
//!     reason: String::new(),
//!     body: Some(client_frame::Body::FetchHistory(FetchHistory {
//!         channel_id: 9,
//!         limit: 2,
//!         ..FetchHistory::default()
//!     })),
//! };
//!
//! // The server: one page, as the frames of the stream.
//! let page = HistoryPage {
//!     messages: vec![
//!         Message { id: 1, channel_id: 9, text: "hello".into(), ..Message::default() },
//!         Message { id: 2, channel_id: 9, text: "there".into(), ..Message::default() },
//!     ],
//!     reached_start: true,
//!     reached_end: true,
//!     former_members: Vec::new(),
//! };
//! let frames = bulk::split(3, response::Payload::FetchHistory(page.clone()))?;
//!
//! // The client: every frame, then the end of the stream.
//! let mut collector = BulkCollector::new(&request)?;
//! for frame in frames {
//!     collector.push(frame)?;
//! }
//! let result = collector.finish()?;
//! assert_eq!(result.payload, Some(response::Payload::FetchHistory(page)));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod collector;
mod cut;
mod pictures;
mod track_preview;

use bytes::Bytes;
use thiserror::Error;

pub use self::collector::{BulkCollector, BulkError};
use self::cut::Cut;
pub use self::pictures::{FetchedPicture, PictureError, missing_picture, picture_parts, pictures};
pub use self::track_preview::{
    FetchedTrackPreview, TrackPreviewPageError, no_track_preview, track_preview, track_preview_page,
};
use crate::limits::{MAX_BULK_FRAME_LEN, MAX_PICTURE_LEN, MAX_TRACK_PREVIEW_LEN, PICTURE_PART_LEN};
use crate::pack::{Packer, PartTooLarge};
use crate::request::RequestKind;
use crate::v2::response::Payload;
use crate::v2::{
    AuditPage, BanPage, FormerMember, HistoryPage, JoinCodePage, MemberPage, PicturePage,
    PicturePart, PinsPage, PluginPage, ReportPage, Response, SearchPage, Status, TrackPreviewPage,
};

/// How many parts the largest picture takes.
const MAX_PARTS_PER_PICTURE: usize = MAX_PICTURE_LEN.div_ceil(PICTURE_PART_LEN);

/// How many parts the largest preview of a track takes.
const MAX_PARTS_PER_TRACK_PREVIEW: usize = MAX_TRACK_PREVIEW_LEN.div_ceil(PICTURE_PART_LEN);

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

/// What the pages of the bulk requests have in common: a repeated field of
/// entries, for some pages the names of former members beside them, and
/// fields that are sent once.
trait Page: prost::Message + Default {
    /// An entry of the repeated field.
    type Entry: prost::Message + Cut;

    /// The entries.
    fn entries(&mut self) -> &mut Vec<Self::Entry>;

    /// The names of the former members the entries name; `None` for a page
    /// whose entries name none.
    fn former(&mut self) -> Option<&mut Vec<FormerMember>> {
        None
    }

    /// Merges the fields of `part` that are sent once.
    fn absorb_head(&mut self, part: &Self);

    /// The page as the payload of a response.
    fn wrap(self) -> Payload;
}

macro_rules! page {
    ($page:ident, $variant:ident, $entries:ident: $entry:ty $(, $flag:ident)* $(; $former:ident)?) => {
        impl Page for $page {
            type Entry = $entry;

            fn entries(&mut self) -> &mut Vec<$entry> {
                &mut self.$entries
            }

            $(fn former(&mut self) -> Option<&mut Vec<FormerMember>> {
                Some(&mut self.$former)
            })?

            fn absorb_head(&mut self, part: &Self) {
                // The pattern names every field, so a field added to the
                // page does not compile until it is merged here.
                let Self { $entries: _ $(, $flag)* $(, $former: _)? } = part;
                $( self.$flag |= *$flag; )*
            }

            fn wrap(self) -> Payload {
                Payload::$variant(self)
            }
        }
    };
}

page!(HistoryPage, FetchHistory, messages: crate::v2::Message, reached_start, reached_end; former_members);
page!(SearchPage, SearchMessages, messages: crate::v2::Message, reached_end; former_members);
page!(PinsPage, FetchPins, messages: crate::v2::Message; former_members);
page!(MemberPage, ListMembers, members: crate::v2::Member, reached_end);
page!(BanPage, ListBans, bans: crate::v2::Ban, reached_end; former_members);
page!(JoinCodePage, ListJoinCodes, join_codes: crate::v2::JoinCode, reached_end; former_members);
page!(AuditPage, FetchAuditLog, entries: crate::v2::AuditEntry, reached_end; former_members);
page!(ReportPage, ListReports, reports: crate::v2::Report, reached_end; former_members);
page!(PluginPage, ListPlugins, entries: crate::v2::PluginEntry, is_reading_included);
page!(PicturePage, FetchPicture, parts: PicturePart);

impl Page for TrackPreviewPage {
    type Entry = Bytes;

    fn entries(&mut self) -> &mut Vec<Bytes> {
        &mut self.parts
    }

    fn absorb_head(&mut self, part: &Self) {
        // The pattern names every field, so a field added to the page does
        // not compile until it is merged here. The fields that are sent
        // once are 0 in every frame but the first.
        let Self {
            version,
            width,
            height,
            size,
            parts: _,
        } = part;
        self.version = self.version.max(*version);
        self.width = self.width.max(*width);
        self.height = self.height.max(*height);
        self.size = self.size.max(*size);
    }

    fn wrap(self) -> Payload {
        Payload::FetchTrackPreview(self)
    }
}

/// Runs `$body` with `$page` bound to the page of a bulk payload; gives
/// `$otherwise` for the payload of any other request.
macro_rules! with_page {
    ($payload:expr, $page:ident => $body:expr, _ => $otherwise:expr) => {
        match $payload {
            Payload::FetchHistory($page) => $body,
            Payload::SearchMessages($page) => $body,
            Payload::FetchPins($page) => $body,
            Payload::ListMembers($page) => $body,
            Payload::ListBans($page) => $body,
            Payload::ListJoinCodes($page) => $body,
            Payload::FetchAuditLog($page) => $body,
            Payload::FetchPicture($page) => $body,
            Payload::FetchTrackPreview($page) => $body,
            Payload::ListReports($page) => $body,
            Payload::ListPlugins($page) => $body,
            _ => $otherwise,
        }
    };
}
use with_page;

/// The request whose result `payload` is, when it is a bulk request.
fn kind_of(payload: &Payload) -> Option<RequestKind> {
    Some(match payload {
        Payload::FetchHistory(_) => RequestKind::FetchHistory,
        Payload::SearchMessages(_) => RequestKind::SearchMessages,
        Payload::FetchPins(_) => RequestKind::FetchPins,
        Payload::ListMembers(_) => RequestKind::ListMembers,
        Payload::ListBans(_) => RequestKind::ListBans,
        Payload::ListJoinCodes(_) => RequestKind::ListJoinCodes,
        Payload::FetchAuditLog(_) => RequestKind::FetchAuditLog,
        Payload::FetchPicture(_) => RequestKind::FetchPicture,
        Payload::FetchTrackPreview(_) => RequestKind::FetchTrackPreview,
        Payload::ListReports(_) => RequestKind::ListReports,
        Payload::ListPlugins(_) => RequestKind::ListPlugins,
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// The server's side
// ---------------------------------------------------------------------------

/// Why a page cannot be sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum BulkSplitError {
    /// The payload is not the page of a bulk request.
    #[error("the payload is not the page of a bulk request")]
    NotAPage,
    /// One entry of the page, or its fields that are sent once, do not fit
    /// a frame by themselves.
    #[error("a part of the page of {len} bytes does not fit one frame")]
    PartTooLarge {
        /// The encoded length of the part, in bytes.
        len: usize,
    },
}

impl From<PartTooLarge> for BulkSplitError {
    fn from(part: PartTooLarge) -> Self {
        Self::PartTooLarge { len: part.0 }
    }
}

/// Splits the page of a bulk request into the frames of its stream, each
/// within the limit of a bulk frame. There is at least one frame: an empty
/// page is one frame with an empty page.
///
/// The frames carry no status, which means OK. The entries keep their
/// order, the names of former members follow them, and the fields that are
/// sent once are in the first frame.
///
/// # Errors
///
/// [`BulkSplitError::NotAPage`] when `page` is the result of a request that
/// is not a bulk request, and [`BulkSplitError::PartTooLarge`] when an entry
/// does not fit a frame.
pub fn split(request_id: u32, page: Payload) -> Result<Vec<Response>, BulkSplitError> {
    split_with(request_id, page, MAX_BULK_FRAME_LEN)
}

/// As [`split`], with frames of at most `max_frame_len` bytes of message. A
/// limit above the bulk stream's is lowered to it.
///
/// # Errors
///
/// As [`split`].
pub fn split_with(
    request_id: u32,
    page: Payload,
    max_frame_len: usize,
) -> Result<Vec<Response>, BulkSplitError> {
    let max_frame_len = max_frame_len.min(MAX_BULK_FRAME_LEN);
    // A frame is a `Response`: the request id (a key and at most five
    // bytes), then the page with a key of two bytes and its length.
    let budget = max_frame_len
        .saturating_sub(1 + 5)
        .saturating_sub(2 + prost::length_delimiter_len(max_frame_len));
    with_page!(page, page => split_page(request_id, page, budget), _ => Err(BulkSplitError::NotAPage))
}

fn split_page<P: Page>(
    request_id: u32,
    mut page: P,
    budget: usize,
) -> Result<Vec<Response>, BulkSplitError> {
    let entries = core::mem::take(page.entries());
    let former = page.former().map(core::mem::take).unwrap_or_default();
    let mut packer = Packer::new(page, budget)?;
    for entry in entries {
        packer.push(entry, P::entries)?;
    }
    for name in former {
        packer.push_with(name, |part, name| {
            if let Some(names) = part.former() {
                names.push(name);
            }
        })?;
    }
    Ok(packer
        .finish()
        .into_iter()
        .map(|part| Response {
            request_id,
            status: None,
            payload: Some(part.wrap()),
        })
        .collect())
}

/// The one frame that refuses a bulk request or reports its failure. On a
/// stream that already carried frames it is the last one, and the client
/// discards what came before it.
#[must_use]
pub fn failure(request_id: u32, status: Status) -> Response {
    Response {
        request_id,
        status: Some(status),
        payload: None,
    }
}
