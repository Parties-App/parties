//! The bidirectional streams a client opens beside the control stream: bulk
//! requests, transfers and pages of plugins
//! (`docs/architecture/03-protocol-v2.md` section 2).

use core::net::IpAddr;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};

use parties_proto::codes::{CloseCode, StreamResetCode};
use parties_proto::frame::FrameCodec;
use parties_proto::ids::SessionId;
use parties_proto::limits::{MAX_BULK_STREAMS, MAX_FILE_STREAMS};
use parties_proto::prost::Message as _;
use parties_proto::stream::StreamType;
use parties_proto::v2;
use parties_transport::{
    Connection, FrameReader, FrameWriter, IncomingStream, RecvStream, SendStream,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};
use tokio::task::JoinSet;

use super::admission::AddressKey;
use super::command::{Command, refused};
use super::limits::STREAM_HEADER_TIMEOUT;
use super::outbox::Outbox;
use super::plugins::pages::{self, ConnectionPages};
use super::rate::{Charge, RequestRates, rate_class};
use super::{Counters, Shared, files, lock};

/// Serves every stream the client opens, each in a task of its own.
pub(super) async fn streams(
    shared: Arc<Shared>,
    session: SessionId,
    connection: Connection,
    outbox: Arc<Outbox>,
    rates: Arc<Mutex<RequestRates>>,
    address: IpAddr,
    knows_plugins: bool,
) {
    let bulk = Arc::new(Semaphore::new(
        usize::try_from(MAX_BULK_STREAMS).unwrap_or(4),
    ));
    let transfers = Arc::new(Semaphore::new(
        usize::try_from(MAX_FILE_STREAMS).unwrap_or(4),
    ));
    let pages = Arc::new(ConnectionPages::new(session));
    let mut handlers = JoinSet::new();
    loop {
        let incoming = tokio::select! {
            incoming = connection.accept_stream() => incoming,
            Some(_) = handlers.join_next(), if !handlers.is_empty() => continue,
        };
        let Ok(incoming) = incoming else {
            return;
        };
        let context = StreamContext {
            shared: Arc::clone(&shared),
            session,
            outbox: Arc::clone(&outbox),
            rates: Arc::clone(&rates),
            bulk: Arc::clone(&bulk),
            transfers: Arc::clone(&transfers),
            pages: knows_plugins.then(|| Arc::clone(&pages)),
            address,
        };
        handlers.spawn(stream(context, incoming));
    }
}

struct StreamContext {
    shared: Arc<Shared>,
    session: SessionId,
    outbox: Arc<Outbox>,
    rates: Arc<Mutex<RequestRates>>,
    bulk: Arc<Semaphore>,
    transfers: Arc<Semaphore>,
    /// Its pages of plugins, for a client that knows them on a server that has
    /// any.
    pages: Option<Arc<ConnectionPages>>,
    /// The client's address: its share of the server's transfer slots.
    address: IpAddr,
}

pub(super) fn reset(send: &mut SendStream, recv: &mut RecvStream, code: StreamResetCode) {
    send.reset(code);
    recv.stop(code);
}

async fn stream(context: StreamContext, incoming: IncomingStream) {
    let Ok(Ok((stream_type, mut send, mut recv))) =
        tokio::time::timeout(STREAM_HEADER_TIMEOUT, incoming.accept()).await
    else {
        return;
    };
    match stream_type {
        StreamType::Bulk => {
            let Ok(permit) = Arc::clone(&context.bulk).try_acquire_owned() else {
                reset(&mut send, &mut recv, StreamResetCode::LimitExceeded);
                return;
            };
            bulk(&context, send, recv).await;
            drop(permit);
        }
        StreamType::Upload | StreamType::Download | StreamType::PictureUpload => {
            let permits = Arc::clone(&context.transfers)
                .try_acquire_owned()
                .ok()
                .and_then(|own| Some((own, context.shared.transfer_slot(context.address)?)));
            let Some(permits) = permits else {
                Counters::add(&context.shared.counters.transfers_refused);
                reset(&mut send, &mut recv, StreamResetCode::LimitExceeded);
                return;
            };
            Counters::add(&context.shared.counters.transfers_started);
            let transfer = files::Transfer {
                shared: Arc::clone(&context.shared),
                session: context.session,
                send,
                recv,
            };
            match stream_type {
                StreamType::Upload => transfer.upload().await,
                StreamType::Download => transfer.download().await,
                _ => transfer.picture().await,
            }
            drop(permits);
        }
        StreamType::Plugin => {
            let Some(pages) = &context.pages else {
                reset(&mut send, &mut recv, StreamResetCode::NotAllowed);
                return;
            };
            let opening = pages::Opening {
                shared: &context.shared,
                pages,
                rates: &context.rates,
                outbox: &context.outbox,
            };
            pages::serve(opening, send, recv).await;
        }
        StreamType::Control | StreamType::VideoFrame => {
            reset(&mut send, &mut recv, StreamResetCode::NotAllowed);
        }
    }
}

/// One bulk request: a `ClientFrame` and FIN in, the frames of the page and
/// FIN out.
async fn bulk(context: &StreamContext, mut send: SendStream, recv: RecvStream) {
    let mut reader = FrameReader::<v2::ClientFrame>::new(recv, FrameCodec::BULK);
    let frame = match tokio::time::timeout(STREAM_HEADER_TIMEOUT, reader.next()).await {
        Ok(Ok(Some(frame))) => frame,
        Ok(Ok(None) | Err(_)) | Err(_) => {
            send.reset(StreamResetCode::Malformed);
            return;
        }
    };
    let shared = &context.shared;
    shared.traffic.add_in(frame.encoded_len());
    let mut writer = FrameWriter::<v2::Response>::new(send, FrameCodec::BULK);
    let charge = context
        .rates
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .charge(rate_class(frame.body.as_ref()), shared.now_us());
    match charge {
        Charge::Pass => {}
        Charge::Limited { retry_after_ms } => {
            shared.counters.rate_limited.fetch_add(1, Ordering::Relaxed);
            let refusal = v2::Response {
                request_id: frame.request_id,
                status: Some(v2::Status {
                    retry_after_ms,
                    ..refused(v2::StatusCode::RateLimited, "rate limited")
                }),
                payload: None,
            };
            if writer.send(&refusal).await.is_ok() {
                let _ = writer.stream_mut().finish();
            }
            return;
        }
        Charge::Close => {
            context.outbox.abort(CloseCode::RateLimited);
            return;
        }
    }
    let (reply, answer) = oneshot::channel();
    let command = Command::Bulk {
        session: context.session,
        frame: Box::new(frame),
        reply,
    };
    if shared.world.send(command).await.is_err() {
        return;
    }
    let Ok(frames) = answer.await else {
        return;
    };
    for frame in &frames {
        if writer.send(frame).await.is_err() {
            return;
        }
    }
    let _ = writer.stream_mut().finish();
}

/// A global transfer slot of one address, given back when dropped.
struct TransferSlot {
    shared: Arc<Shared>,
    address: AddressKey,
    _permit: OwnedSemaphorePermit,
}

impl Drop for TransferSlot {
    fn drop(&mut self) {
        let mut holders = lock(&self.shared.transfer_holders);
        if let Some(held) = holders.get_mut(&self.address) {
            *held = held.saturating_sub(1);
            if *held == 0 {
                holders.remove(&self.address);
            }
        }
    }
}

impl Shared {
    /// One of the server's transfer slots for a stream from `address`:
    /// `None` when every slot is taken, or when that address holds its
    /// share ([`super::limits::MAX_TRANSFERS_PER_ADDRESS`]) already.
    fn transfer_slot(self: &Arc<Self>, address: IpAddr) -> Option<TransferSlot> {
        let key = AddressKey::of(address);
        let mut holders = lock(&self.transfer_holders);
        let held = holders.get(&key).copied().unwrap_or(0);
        if held >= self.limits.max_transfers_per_address {
            return None;
        }
        let permit = Arc::clone(&self.transfers).try_acquire_owned().ok()?;
        holders.insert(key, held + 1);
        Some(TransferSlot {
            shared: Arc::clone(self),
            address: key,
            _permit: permit,
        })
    }
}
