//! What a request is answered with.

use parties_proto::transfer::Download;

use super::*;
use crate::net::command::refused;
use crate::net::files::downloads::FileToSend;

impl WorldTask {
    /// Carries out a request, and answers it unless the world does that later.
    pub(super) fn request(
        &mut self,
        session: SessionId,
        frame: v2::ClientFrame,
        kind: Option<RequestKind>,
        now: Timestamp,
    ) {
        let handled = self.world.handle(session, frame, now);
        let mut outcome = handled.outcome;
        // A request that ends its own session (`LeaveServer`) is answered
        // before the session closes: the close goes out after the response.
        let own_close = outcome
            .closes
            .iter()
            .position(|close| close.session == session)
            .map(|index| outcome.closes.remove(index));
        self.apply(outcome);
        if let Some(mut response) = handled.response {
            if kind == Some(RequestKind::FetchServerStats) {
                self.complete_stats(&mut response);
            }
            self.answer(session, kind, response);
        }
        if let Some(close) = own_close {
            self.apply(Outcome {
                closes: vec![close],
                ..Outcome::default()
            });
        }
    }

    /// Sends the answer to a request.
    pub(super) fn answer(
        &mut self,
        session: SessionId,
        kind: Option<RequestKind>,
        response: v2::Response,
    ) {
        self.shared.requests.record(kind, response.status.as_ref());
        let frame = v2::ServerFrame {
            kind: Some(Kind::Response(response)),
        };
        self.send(session, &frame);
    }

    /// The answer to a bulk request.
    pub(super) fn answer_bulk(
        &mut self,
        kind: Option<RequestKind>,
        handled: BulkHandled,
        reply: oneshot::Sender<Vec<v2::Response>>,
    ) {
        self.apply(handled.outcome);
        let status = handled
            .frames
            .iter()
            .find_map(|frame| frame.status.as_ref());
        self.shared.requests.record(kind, status);
        let _ = reply.send(handled.frames);
    }

    /// The file a download names, if the session may have it.
    pub(super) fn download(
        &mut self,
        session: SessionId,
        wanted: Download,
        now: Timestamp,
    ) -> Result<FileToSend, v2::Status> {
        match wanted {
            Download::Attachment(attachment) => {
                let (ticket, outcome) = self.world.download_ticket(session, attachment, now);
                self.apply(outcome);
                ticket.map(|ticket| FileToSend {
                    path: self.shared.files.path(attachment),
                    size: ticket.size,
                    sha512: ticket.sha512,
                })
            }
            Download::PluginPart { plugin, sha512 } => {
                let ticket = self.world.part_ticket(session, &plugin, &sha512)?;
                let plugins = self.shared.plugins.as_ref();
                let plugins = plugins.ok_or_else(|| {
                    refused(v2::StatusCode::Unsupported, "this server has no plugins")
                })?;
                Ok(FileToSend {
                    path: plugins.store.part(&ticket.plugin, &sha512),
                    size: ticket.size,
                    sha512,
                })
            }
        }
    }

    fn complete_stats(&mut self, response: &mut v2::Response) {
        let Some(Payload::FetchServerStats(stats)) = response.payload.as_mut() else {
            return;
        };
        stats.unauthenticated_connections = self.shared.table().unauthenticated();
        let (ingress, egress) = self.bandwidth();
        stats.ingress_bps = ingress;
        stats.egress_bps = egress;
    }

    /// Bits per second in and out, over a window of about ten seconds: the
    /// rate since the window started, which starts again every ten seconds.
    fn bandwidth(&mut self) -> (u64, u64) {
        let traffic = &self.shared.traffic;
        let ingress = traffic.ingress.load(Ordering::Relaxed);
        let egress = traffic.egress.load(Ordering::Relaxed);
        let (start, start_in, start_out) = self.bandwidth_mark;
        let elapsed_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
        if elapsed_ms >= 1000 {
            let rate = |bytes: u64| bytes.saturating_mul(8_000) / elapsed_ms;
            self.bandwidth = (
                rate(ingress.saturating_sub(start_in)),
                rate(egress.saturating_sub(start_out)),
            );
        }
        if elapsed_ms >= 10_000 {
            self.bandwidth_mark = (std::time::Instant::now(), ingress, egress);
        }
        self.bandwidth
    }
}
