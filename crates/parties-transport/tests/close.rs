//! A close of a connection that has more to send than the path takes. What a
//! close says otherwise is in `streams.rs`.

mod common;

use core::time::Duration;

use common::{TestServer, admit_everyone, client, served, sign_in, soon};
use parties_proto::codes::CloseCode;
use parties_transport::ConnectionLost;

/// The close goes out although as much is on the way as the congestion window
/// allows: after a close no acknowledgement opens it again, and a peer that
/// is not told finds out at its next keep-alive, up to 10 s later
/// (`vendor/quinn-proto`).
#[test]
fn a_close_gets_through_a_full_congestion_window() {
    let server_side = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("a runtime");
    // It runs only inside of `block_on`: between two of them the client reads
    // and acknowledges nothing.
    let client_side = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let (server, task) = server_side.block_on(async {
        let server = TestServer::start();
        let task = server.serve(admit_everyone());
        (server, task)
    });
    let (_client_endpoint, client) = client_side.block_on(async {
        let endpoint = client();
        let session = sign_in(&endpoint, &server).await;
        (endpoint, session)
    });

    server_side.block_on(async {
        let mut session = served(task).await.expect("the handshake succeeds");
        let before = session.connection.stats();
        // Many times what the window allows at the start of a connection.
        let waiting = vec![0; 20 * usize::try_from(before.congestion_window).expect("a size")];
        soon(session.control_tx.send_encoded(&waiting))
            .await
            .expect("taken");
        soon(async {
            loop {
                let now = session.connection.stats();
                if now.sent_bytes - before.sent_bytes >= now.congestion_window {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await;
        session.connection.close(CloseCode::Kicked);
    });

    assert_eq!(
        client_side.block_on(soon(client.connection.closed())),
        ConnectionLost::ClosedByPeer(CloseCode::Kicked)
    );
}
