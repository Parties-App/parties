//! Which optional features a connection uses: those both sides name, and none
//! the server is set up not to have
//! (`docs/architecture/03-protocol-v2.md` section 11).

mod common;

use common::{TestServer, admit_everyone, client, client_info, connect, info, served, soon};
use parties_proto::version::{FEATURE_PLUGINS, FEATURES};

#[tokio::test]
async fn a_feature_the_server_goes_without_is_not_offered() {
    for (info, expected) in [
        (info(), FEATURES.to_vec()),
        (
            info().without_feature(FEATURE_PLUGINS),
            FEATURES
                .iter()
                .copied()
                .filter(|&feature| feature != FEATURE_PLUGINS)
                .collect(),
        ),
    ] {
        let server = TestServer::start();
        let task = server.serve_as(info, admit_everyone());
        let endpoint = client();
        let connection = connect(&endpoint, &server).await;
        let greeted = soon(connection.hello(&client_info()))
            .await
            .expect("HelloAck");
        assert_eq!(greeted.server().features, expected);
        drop(greeted);
        assert!(served(task).await.is_err(), "nobody signed in");
    }
}
