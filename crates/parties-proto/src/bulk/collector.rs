//! The client's side of a bulk stream: the frames of a result, checked, cut
//! and put together as they come.

use thiserror::Error;

use super::{MAX_PARTS_PER_PICTURE, MAX_PARTS_PER_TRACK_PREVIEW, Page, kind_of, with_page};
use crate::bulk::cut::Cut as _;
use crate::limits::{
    AUDIT_PAGE, BAN_PAGE, HISTORY_PAGE, JOIN_CODE_PAGE, MAX_MEMBER_LOOKUP, MAX_PICTURES_PER_FETCH,
    MAX_PINS_PER_CHANNEL, MAX_PLUGIN_PAGE_ENTRIES, MEMBER_PAGE, REPORT_PAGE, SEARCH_PAGE,
};
use crate::names::MAX_FORMER_MEMBERS_PER_PAGE;
use crate::plugins::{self, ListReader, PluginError};
use crate::request::RequestKind;
use crate::v2::client_frame::Body;
use crate::v2::response::Payload;
use crate::v2::{ClientFrame, Response, StatusCode};

/// Why the frames of a bulk stream are not a result. The client resets the
/// stream and treats the request as failed; the connection stays open.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum BulkError {
    /// The frame holds no request, or one that does not travel on a bulk
    /// stream.
    #[error("the request is not a bulk request")]
    NotABulkRequest,
    /// The request asks for more than it may: too many pictures or members
    /// by id, or none at all where at least one is needed.
    #[error("the bulk request names {found} entries; it may name 1 to {max}")]
    BadRequest {
        /// How many entries the request names.
        found: usize,
        /// How many it may name.
        max: usize,
    },
    /// The stream finished without a single frame.
    #[error("the bulk stream finished without a frame")]
    Empty,
    /// A frame answers another request id than the one sent.
    #[error("a bulk frame answers request {found}, not request {expected}")]
    WrongRequest {
        /// The id of the request that was sent.
        expected: u32,
        /// The id the frame carries.
        found: u32,
    },
    /// A frame without a failure status carries no page, or the page of
    /// another request.
    #[error("a bulk frame does not carry the page of its request")]
    WrongPage,
    /// A frame follows the frame that reported a failure.
    #[error("a bulk frame follows the frame that ended the result")]
    AfterFailure,
    /// The frames hold more entries than the request allows.
    #[error("the bulk result has more than {max} entries")]
    TooManyEntries {
        /// How many entries the request allows.
        max: usize,
    },
    /// The list of the plugins breaks a rule that is not of one plugin alone.
    #[error("the list of the plugins cannot be read: {0}")]
    Plugins(#[from] PluginError),
}

/// Collects the [`Response`] frames of one bulk stream.
///
/// Feed it every frame with [`BulkCollector::push`] and call
/// [`BulkCollector::finish`] when the server finishes the stream. Drop it
/// when the stream is reset: a reset stream has no result.
#[derive(Clone, Debug)]
pub struct BulkCollector {
    kind: RequestKind,
    request_id: u32,
    max_entries: usize,
    entries: usize,
    /// The frames merged so far, or the frame that reported a failure.
    result: Option<Response>,
    failed: bool,
    /// The entries of `ListPlugins` that came; `result` has none of them.
    plugins: ListReader,
}

impl BulkCollector {
    /// A collector for the answer to `request`.
    ///
    /// # Errors
    ///
    /// [`BulkError::NotABulkRequest`] when `request` does not belong on a
    /// bulk stream, and [`BulkError::BadRequest`] when it names more
    /// pictures or members than a request may.
    pub fn new(request: &ClientFrame) -> Result<Self, BulkError> {
        let body = request.body.as_ref().ok_or(BulkError::NotABulkRequest)?;
        let max_entries = max_entries(body)?;
        Ok(Self {
            kind: RequestKind::of(body),
            request_id: request.request_id,
            max_entries,
            entries: 0,
            result: None,
            failed: false,
            plugins: ListReader::default(),
        })
    }

    /// How many entries the result may hold: what the request asked for,
    /// within the default and the maximum of its kind.
    #[must_use]
    pub const fn max_entries(&self) -> usize {
        self.max_entries
    }

    /// Whether a frame reported a failure. Nothing may follow it.
    #[must_use]
    pub const fn has_failed(&self) -> bool {
        self.failed
    }

    /// Adds the next frame of the stream.
    ///
    /// # Errors
    ///
    /// A [`BulkError`] when the frame does not belong to the result. The
    /// collector is then of no further use.
    pub fn push(&mut self, frame: Response) -> Result<(), BulkError> {
        if self.failed {
            return Err(BulkError::AfterFailure);
        }
        if frame.request_id != self.request_id {
            return Err(BulkError::WrongRequest {
                expected: self.request_id,
                found: frame.request_id,
            });
        }
        if frame
            .status
            .as_ref()
            .is_some_and(|status| status.code != StatusCode::Ok as i32)
        {
            // The failure replaces whatever arrived before it.
            self.failed = true;
            self.entries = 0;
            self.plugins = ListReader::default();
            self.result = Some(Response {
                payload: None,
                ..frame
            });
            return Ok(());
        }
        let mut payload = frame.payload.ok_or(BulkError::WrongPage)?;
        if kind_of(&payload) != Some(self.kind) {
            return Err(BulkError::WrongPage);
        }
        let added = with_page!(&mut payload, page => page.entries().len(), _ => 0);
        self.entries = self.entries.saturating_add(added);
        if self.entries > self.max_entries {
            return Err(BulkError::TooManyEntries {
                max: self.max_entries,
            });
        }
        with_page!(&mut payload, page => cut(page), _ => ());
        if let Payload::ListPlugins(page) = &mut payload {
            for entry in core::mem::take(&mut page.entries) {
                self.plugins.push(entry)?;
            }
        }
        match &mut self.result {
            Some(result) => merge(result, payload),
            None => {
                self.result = Some(Response {
                    request_id: self.request_id,
                    status: None,
                    payload: Some(payload),
                });
            }
        }
        Ok(())
    }

    /// The server finished the stream: the whole result. Either a response
    /// with a failure status and no page, or a response with the page put
    /// together.
    ///
    /// # Errors
    ///
    /// [`BulkError::Empty`] when no frame arrived.
    pub fn finish(self) -> Result<Response, BulkError> {
        let mut result = self.result.ok_or(BulkError::Empty)?;
        if let Some(Payload::ListPlugins(page)) = &mut result.payload {
            // The entries are in the reader, and the rest is here.
            page.entries = plugins::page(self.plugins.finish()).entries;
        }
        Ok(result)
    }
}

/// How many entries the answer to a bulk request may hold.
fn max_entries(body: &Body) -> Result<usize, BulkError> {
    let page = |limit: crate::limits::PageLimit, asked: u32| {
        usize::try_from(limit.resolve(asked)).unwrap_or(usize::MAX)
    };
    Ok(match body {
        Body::FetchHistory(request) => page(HISTORY_PAGE, request.limit),
        Body::SearchMessages(request) => page(SEARCH_PAGE, request.limit),
        Body::FetchPins(_) => MAX_PINS_PER_CHANNEL,
        Body::ListMembers(request) if !request.user_ids.is_empty() => {
            let found = request.user_ids.len();
            if found > MAX_MEMBER_LOOKUP {
                return Err(BulkError::BadRequest {
                    found,
                    max: MAX_MEMBER_LOOKUP,
                });
            }
            found
        }
        Body::ListMembers(request) => page(MEMBER_PAGE, request.limit),
        Body::ListBans(request) => page(BAN_PAGE, request.limit),
        Body::ListJoinCodes(request) => page(JOIN_CODE_PAGE, request.limit),
        Body::FetchAuditLog(request) => page(AUDIT_PAGE, request.limit),
        Body::ListReports(request) => page(REPORT_PAGE, request.limit),
        Body::ListPlugins(_) => MAX_PLUGIN_PAGE_ENTRIES,
        Body::FetchPicture(request) => {
            let found = request.sha512.len();
            if found == 0 || found > MAX_PICTURES_PER_FETCH {
                return Err(BulkError::BadRequest {
                    found,
                    max: MAX_PICTURES_PER_FETCH,
                });
            }
            found * MAX_PARTS_PER_PICTURE
        }
        Body::FetchTrackPreview(_) => MAX_PARTS_PER_TRACK_PREVIEW,
        _ => return Err(BulkError::NotABulkRequest),
    })
}

/// Cuts what a frame brought to what is kept of it: the lists within its
/// entries, and the names of former members beyond
/// [`MAX_FORMER_MEMBERS_PER_PAGE`]. A name that is missing is shown as
/// nobody's, which is no reason to refuse the page.
fn cut(page: &mut impl Page) {
    for entry in page.entries() {
        entry.cut();
    }
    if let Some(former) = page.former() {
        former.truncate(MAX_FORMER_MEMBERS_PER_PAGE);
        former.shrink_to_fit();
    }
}

/// Merges the page of the next frame into the result so far. Both are
/// pages of the same request: the caller checked.
fn merge(result: &mut Response, part: Payload) {
    fn absorb<P: Page>(into: &mut P, mut part: P) {
        into.absorb_head(&part);
        into.entries().append(part.entries());
        if let (Some(names), Some(more)) = (into.former(), part.former()) {
            let room = MAX_FORMER_MEMBERS_PER_PAGE.saturating_sub(names.len());
            names.extend(more.drain(..).take(room));
        }
    }
    match (&mut result.payload, part) {
        (Some(Payload::FetchHistory(into)), Payload::FetchHistory(part)) => absorb(into, part),
        (Some(Payload::SearchMessages(into)), Payload::SearchMessages(part)) => absorb(into, part),
        (Some(Payload::FetchPins(into)), Payload::FetchPins(part)) => absorb(into, part),
        (Some(Payload::ListMembers(into)), Payload::ListMembers(part)) => absorb(into, part),
        (Some(Payload::ListBans(into)), Payload::ListBans(part)) => absorb(into, part),
        (Some(Payload::ListJoinCodes(into)), Payload::ListJoinCodes(part)) => absorb(into, part),
        (Some(Payload::FetchAuditLog(into)), Payload::FetchAuditLog(part)) => absorb(into, part),
        (Some(Payload::ListReports(into)), Payload::ListReports(part)) => absorb(into, part),
        (Some(Payload::ListPlugins(into)), Payload::ListPlugins(part)) => absorb(into, part),
        (Some(Payload::FetchPicture(into)), Payload::FetchPicture(part)) => absorb(into, part),
        (Some(Payload::FetchTrackPreview(into)), Payload::FetchTrackPreview(part)) => {
            absorb(into, part);
        }
        // Not reached: `push` lets only pages of the collector's request
        // through. A page of another kind would replace nothing.
        _ => {}
    }
}
