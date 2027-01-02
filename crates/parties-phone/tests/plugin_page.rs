//! No code of a plugin runs on a phone (`docs/architecture/21-plugins.md`
//! section 13): the engine it has answers that it does not.
//!
//! Whether it does is decided for everything that one call of cargo compiles:
//! with `parties-core` or `parties-desktop` in the same call it has them. So
//! this is compiled only with the feature `alone`, which whoever asks for the
//! tests of this crate alone turns on:
//!
//! ```text
//! cargo test -p parties-phone --features alone --test plugin_page
//! ```
#![cfg(not(target_os = "android"))]

#[path = "common/server.rs"]
mod server;

use std::sync::Arc;

use parties_core::plugin_page::drawing::Size;
use parties_core::{
    Connect, Engine, EngineConfig, HeadlessPlatform, PageContext, RunPage, RunPageError, ServerRef,
};
use parties_identity::{JoinLink, PhraseV2};
use parties_store::{IdentitySecret, MemoryKeystore, NewKey, Store, Timestamp};
use parties_transport::handshake::client::ClientInfo;
use server::STEP;

/// An engine on an empty database, with an identity.
fn engine() -> Engine {
    let keystore = Arc::new(MemoryKeystore::new());
    let phrase = PhraseV2::from_entropy(&[0x21; 16]).expect("a phrase");
    let secret = IdentitySecret::from_phrase(phrase);
    let key = NewKey::Device {
        secret: &secret,
        label: "This device",
    };
    let mut store = Store::open_in_memory().expect("a database");
    let added = store.add_key(&*keystore, key, Timestamp::now());
    added.expect("an identity");
    let info = ClientInfo {
        name: "parties-phone tests".to_owned(),
        version: "0".to_owned(),
        platform: "test".to_owned(),
    };
    let platform = Arc::new(HeadlessPlatform::new(keystore, info));
    Engine::with_config(platform, store, EngineConfig::default()).expect("an engine")
}

#[test]
fn the_page_of_a_plugin_does_not_open_on_a_phone() {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let dir = tempfile::tempdir().expect("a directory");
    let (server, link) = server::server(&runtime, dir.path(), 0x52);
    let link: JoinLink = link.parse().expect("a link");
    let reference = ServerRef::link(&link).expect("a link");
    runtime.block_on(async {
        let engine = engine();
        let connected = tokio::time::timeout(STEP, engine.connect(reference)).await;
        let Ok(Ok(Connect::Connected(session))) = connected else {
            panic!("the server admits it: {connected:?}");
        };
        let session = engine.session(session).expect("the session");
        let mut wanted = RunPage {
            activity_id: 1,
            context: PageContext {
                place: Size {
                    width: 390.0,
                    height: 700.0,
                },
                touch: true,
                dark: false,
                still: false,
                seen: true,
                language: "en".to_owned(),
            },
            all_the_same: None,
            only: None,
        };
        let page = session.run_page(wanted.clone());
        assert_eq!(page.unwrap_err(), RunPageError::NotOnThisDevice);
        wanted.context.language = "no language".to_owned();
        let page = session.run_page(wanted);
        assert_eq!(page.unwrap_err(), RunPageError::Language);
        engine.close().await;
        server.shutdown().await.expect("stopped");
    });
}
