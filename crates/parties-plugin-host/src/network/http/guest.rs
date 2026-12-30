//! What a plugin says behind its headers. wasmtime-wasi-http would keep the
//! words of an error as long as the plugin likes them to be, and what is
//! behind a body before anybody asks for it. So the bodies of its requests and
//! answers are made here.

use std::convert::Infallible;
use std::error::Error as _;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use bytes::Bytes;
use http::{HeaderMap, Method};
use http_body::{Body, Frame};
use tokio::sync::oneshot;
use wasmtime::StoreContextMut;
use wasmtime::component::{
    Access, FutureConsumer, FutureReader, LinkerInstance, Resource, Source, StreamConsumer,
    StreamReader, StreamResult,
};
use wasmtime_wasi_http::p3::bindings::http::types::{
    ErrorCode, Fields, Headers, HostRequestWithStore, HostResponseWithStore, RequestOptions,
    Trailers,
};
use wasmtime_wasi_http::p3::{MaybeMutable, Request, Response};
use wasmtime_wasi_http::{Error, FieldMap, WasiBody, WasiHttp, WasiHttpView};

use crate::limits::WEB_STEP;
use crate::meter::lock;
use crate::plugin::Plugin;

type Behind = Result<Option<Resource<Trailers>>, ErrorCode>;
/// What became of a request or an answer on its way.
type Sent = FutureReader<Result<(), ErrorCode>>;

type NewRequest = (
    Resource<Headers>,
    Option<StreamReader<u8>>,
    FutureReader<Behind>,
    Option<Resource<RequestOptions>>,
);
type NewResponse = (
    Resource<Headers>,
    Option<StreamReader<u8>>,
    FutureReader<Behind>,
);

pub(super) fn add_to_linker(types: &mut LinkerInstance<'_, Plugin>) -> wasmtime::Result<()> {
    types.func_wrap(
        "[static]request.new",
        |mut store, (headers, contents, behind, options): NewRequest| {
            let (interested, interest) = oneshot::channel();
            let mut body = GuestBody::new(&mut store, contents, behind)?;
            let introduction = store.data_mut().web_hooks.introduction.clone();
            body.introduction = Some((introduction, interest));
            let table = store.data_mut().http().table;
            let headers = taken(table.delete(headers)?);
            let options = options.map(|options| table.delete(options)).transpose()?;
            let options = options.map(MaybeMutable::into_arc);
            let (request, sent) =
                Request::new(Method::GET, None, None, None, headers, options, body);
            let request = store.data_mut().http().table.push(request)?;
            let sent = async move {
                // It goes when the plugin does not want to be told.
                let _interested = interested;
                sent.await
            };
            Ok(((request, tell(store, sent)?),))
        },
    )?;
    types.func_wrap(
        "[static]response.new",
        |mut store, (headers, contents, behind): NewResponse| {
            let body = GuestBody::new(&mut store, contents, behind)?;
            let http = store.data_mut().http();
            let headers = taken(http.table.delete(headers)?);
            let (mut response, sent) = Response::from_http(http.hooks, http::Response::new(body));
            response.headers = headers;
            let response = http.table.push(response)?;
            Ok(((response, tell(store, sent)?),))
        },
    )?;
    types.func_wrap(
        "[static]request.consume-body",
        |mut store, (request, verdict): (Resource<Request>, Sent)| {
            let verdict = shorten(&mut store, verdict)?;
            let access = Access::<_, WasiHttp>::new(store, Plugin::http);
            let body = <WasiHttp as HostRequestWithStore<_>>::consume_body;
            Ok((body(access, request, verdict)?,))
        },
    )?;
    types.func_wrap(
        "[static]response.consume-body",
        |mut store, (response, verdict): (Resource<Response>, Sent)| {
            let verdict = shorten(&mut store, verdict)?;
            let access = Access::<_, WasiHttp>::new(store, Plugin::http);
            let body = <WasiHttp as HostResponseWithStore<_>>::consume_body;
            Ok((body(access, response, verdict)?,))
        },
    )
}

/// Nobody changes the headers of a request any more.
fn taken(mut headers: Fields) -> Fields {
    headers.set_immutable();
    headers
}

/// Tells the plugin what became of something it made.
fn tell(
    store: StoreContextMut<'_, Plugin>,
    sent: impl Future<Output = Result<(), Error>> + Send + 'static,
) -> wasmtime::Result<Sent> {
    let sent = async { Ok::<_, wasmtime::Error>(sent.await.map_err(|error| in_short(&error))) };
    FutureReader::new(store, sent)
}

/// The errors of ours that have a name.
fn in_short(error: &Error) -> ErrorCode {
    match error {
        Error::ConnectionReadTimeout => ErrorCode::ConnectionReadTimeout,
        Error::ConnectionWriteTimeout => ErrorCode::ConnectionWriteTimeout,
        Error::HttpRequestBodySize(len) => ErrorCode::HttpRequestBodySize(*len),
        Error::HttpResponseBodySize(len) => ErrorCode::HttpResponseBodySize(*len),
        Error::Hyper(error) => {
            let source = error.source();
            let source = source.and_then(|source| source.downcast_ref::<Error>());
            source.map_or(ErrorCode::HttpProtocolError, in_short)
        }
        _ => ErrorCode::InternalError(None),
    }
}

/// What a plugin says about a body it reads, without the words. Whoever is
/// told that may not ask for a long time.
fn shorten(store: &mut StoreContextMut<'_, Plugin>, verdict: Sent) -> wasmtime::Result<Sent> {
    let (teller, told) = oneshot::channel();
    verdict.pipe(&mut *store, Verdict(Some(teller)))?;
    FutureReader::new(store, async {
        Ok::<_, wasmtime::Error>(told.await.unwrap_or(Ok(())))
    })
}

struct Verdict(Option<oneshot::Sender<Result<(), ErrorCode>>>);

impl FutureConsumer<Plugin> for Verdict {
    type Item = Result<(), ErrorCode>;

    fn poll_consume(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        store: StoreContextMut<'_, Plugin>,
        mut source: Source<'_, Self::Item>,
        _: bool,
    ) -> Poll<wasmtime::Result<()>> {
        let mut verdict = None;
        source.read(store, &mut verdict)?;
        if let (Some(verdict), Some(teller)) = (verdict, self.0.take()) {
            let _ = teller.send(verdict.map_err(|_| ErrorCode::InternalError(None)));
        }
        Poll::Ready(Ok(()))
    }
}

/// What stands behind the contents.
enum End {
    /// Nobody knows yet.
    Open,
    Good(Option<HeaderMap>),
    /// The plugin says that something is missing.
    Bad,
    Told,
}

struct State {
    /// Nothing is taken from the plugin before somebody wants to have it: there
    /// it counts to its memory.
    is_wanted: bool,
    /// Nobody will want it any more.
    is_gone: bool,
    piece: Option<Bytes>,
    is_empty: bool,
    end: End,
    /// Who waits for more, and those who wait to give it.
    taker: Option<Waker>,
    givers: [Option<Waker>; 2],
}

struct Shared(Mutex<State>);

/// Which of [`State::givers`].
const CONTENTS: usize = 0;
const BEHIND: usize = 1;

impl Shared {
    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        change(&mut lock(&self.0))
    }

    /// Something is there for whoever waits for it.
    fn give(&self, give: impl FnOnce(&mut State)) {
        let taker = self.change(|state| {
            give(state);
            state.taker.take()
        });
        taker.inspect(Waker::wake_by_ref);
    }

    /// Something is wanted, or never will be.
    fn ask(&self, ask: impl FnOnce(&mut State)) {
        let givers = self.change(|state| {
            ask(state);
            std::mem::take(&mut state.givers)
        });
        givers.iter().flatten().for_each(Waker::wake_by_ref);
    }
}

/// Closed when a plugin does not want to be told what became of its request.
pub(super) type Interest = oneshot::Receiver<Infallible>;

/// Where the body of a request leaves the [`Interest`] when it is asked for the
/// first time. wasmtime hands over the body alone, and as something that can
/// only be asked for more.
#[derive(Clone, Default)]
pub(crate) struct Introduction(Arc<Mutex<Option<Interest>>>);

impl Introduction {
    /// Asks for a body, whose parts are on their way from then on.
    pub(super) fn ask(&self, body: &mut WasiBody) -> Option<Interest> {
        let first = Pin::new(body).poll_frame(&mut Context::from_waker(Waker::noop()));
        debug_assert!(
            first.is_pending(),
            "nothing is there before it is asked for"
        );
        lock(&self.0).take()
    }
}

/// The body of a request or an answer of a plugin.
struct GuestBody {
    shared: Arc<Shared>,
    /// Until it was asked for the first time.
    introduction: Option<(Introduction, Interest)>,
}

impl GuestBody {
    fn new(
        store: &mut StoreContextMut<'_, Plugin>,
        contents: Option<StreamReader<u8>>,
        behind: FutureReader<Behind>,
    ) -> wasmtime::Result<Self> {
        let shared = Arc::new(Shared(Mutex::new(State {
            is_wanted: false,
            is_gone: false,
            piece: None,
            is_empty: contents.is_none(),
            end: End::Open,
            taker: None,
            givers: [None, None],
        })));
        behind.pipe(&mut *store, BehindIt(Arc::clone(&shared)))?;
        if let Some(contents) = contents {
            contents.pipe(&mut *store, Contents(Arc::clone(&shared)))?;
        }
        Ok(Self {
            shared,
            introduction: None,
        })
    }
}

impl Drop for GuestBody {
    fn drop(&mut self) {
        self.shared.ask(|state| state.is_gone = true);
    }
}

impl Body for GuestBody {
    type Data = Bytes;
    type Error = Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Error>>> {
        if let Some((introduction, interest)) = self.introduction.take() {
            *lock(&introduction.0) = Some(interest);
        }
        let mut next = Poll::Pending;
        self.shared.ask(|state| {
            state.is_wanted = true;
            if let Some(piece) = state.piece.take() {
                next = Poll::Ready(Some(Ok(Frame::data(piece))));
            } else if !state.is_empty || matches!(state.end, End::Open) {
                state.taker = Some(context.waker().clone());
            } else {
                next = Poll::Ready(match std::mem::replace(&mut state.end, End::Told) {
                    End::Good(Some(trailers)) => Some(Ok(Frame::trailers(trailers))),
                    End::Bad => Some(Err(Error::InternalError(None))),
                    _ => None,
                });
            }
        });
        next
    }

    fn is_end_stream(&self) -> bool {
        self.shared.change(|state| {
            let is_over = matches!(state.end, End::Good(None) | End::Told);
            state.piece.is_none() && state.is_empty && is_over
        })
    }
}

/// Takes the contents from the plugin.
struct Contents(Arc<Shared>);

impl Drop for Contents {
    fn drop(&mut self) {
        self.0.give(|state| state.is_empty = true);
    }
}

impl StreamConsumer<Plugin> for Contents {
    type Item = u8;

    fn poll_consume(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        store: StoreContextMut<'_, Plugin>,
        source: Source<'_, u8>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        let is_gone = self.0.change(|state| {
            if state.is_gone {
                return Some(true);
            }
            if state.is_wanted && state.piece.is_none() {
                return Some(false);
            }
            state.givers[CONTENTS] = Some(context.waker().clone());
            None
        });
        match is_gone {
            Some(true) => return Poll::Ready(Ok(StreamResult::Dropped)),
            None if finish => return Poll::Ready(Ok(StreamResult::Cancelled)),
            None => return Poll::Pending,
            Some(false) => {}
        }
        let mut source = source.as_direct(store);
        let bytes = source.remaining();
        let len = bytes.len().min(WEB_STEP);
        if len > 0 {
            let piece = Bytes::copy_from_slice(&bytes[..len]);
            source.mark_read(len);
            self.0.give(|state| state.piece = Some(piece));
        }
        Poll::Ready(Ok(StreamResult::Completed))
    }
}

/// Takes what is behind them.
struct BehindIt(Arc<Shared>);

impl Drop for BehindIt {
    /// A plugin that is ended says nothing more.
    fn drop(&mut self) {
        self.0.give(|state| {
            if matches!(state.end, End::Open) {
                state.end = End::Bad;
            }
        });
    }
}

impl FutureConsumer<Plugin> for BehindIt {
    type Item = Behind;

    fn poll_consume(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        mut store: StoreContextMut<'_, Plugin>,
        mut source: Source<'_, Behind>,
        finish: bool,
    ) -> Poll<wasmtime::Result<()>> {
        let is_early = self.0.change(|state| {
            let is_early = !state.is_wanted && !state.is_gone;
            if is_early {
                state.givers[BEHIND] = Some(context.waker().clone());
            }
            is_early
        });
        if is_early {
            return if finish {
                Poll::Ready(Ok(()))
            } else {
                Poll::Pending
            };
        }
        let mut behind = None;
        source.read(&mut store, &mut behind)?;
        let end = match behind {
            Some(Ok(trailers)) => {
                let table = store.data_mut().http().table;
                let trailers = trailers
                    .map(|trailers| table.delete(trailers))
                    .transpose()?;
                End::Good(trailers.map(FieldMap::into))
            }
            // Its words end here.
            Some(Err(_)) => End::Bad,
            None => return Poll::Ready(Ok(())),
        };
        self.0.give(|state| state.end = end);
        Poll::Ready(Ok(()))
    }
}
