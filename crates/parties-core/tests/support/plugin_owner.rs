//! The owner of a party on the real server, with the packages of plugins they
//! have on their device. For test files that have `playing` and `support` too.

use std::path::PathBuf;

use parties_core::{PluginFile, ServerRef, SessionHandle};
use parties_testkit::TestPlugin;

use crate::playing::{MUSIC, sign_in};
use crate::support::real::{RealServer, TempDir};
use crate::support::{Client, soon};

pub const TEXTS: &str = "name = Music\nsummary = Plays\nlabel = A setting\n";

/// A plugin that asks for one thing.
pub fn quiet(version: &str) -> TestPlugin {
    TestPlugin::new(MUSIC, version)
        .asking("chat-post = true")
        .with_texts(TEXTS)
        .with_file("l10n/de.ftl", b"name = Musik\n".to_vec())
}

/// The files somebody has on their device.
pub struct Files(pub TempDir);

impl Files {
    pub fn with(&self, name: &str, contents: &[u8]) -> PathBuf {
        let path = self.0.file(name);
        std::fs::write(&path, contents).expect("written");
        path
    }
}

/// A party on the real server, with its owner.
pub struct Party {
    pub server: RealServer,
    pub owner: SessionHandle,
    pub files: Files,
    /// The session lives as long as it.
    _client: Client,
}

impl Party {
    pub async fn new(seed: u8) -> Self {
        Self::on(RealServer::start(seed), seed).await
    }

    /// On this server, which has no owner yet.
    pub async fn on(server: RealServer, seed: u8) -> Self {
        let client = Client::new(seed);
        let link = ServerRef::link(&server.link(None)).expect("a link");
        let owner = sign_in(&client, link.with_join_code(server.owner_code())).await;
        Self {
            server,
            owner,
            _client: client,
            files: Files(TempDir::new(&format!("plugin-files-{seed}"))),
        }
    }

    pub async fn shown(&self, plugin: &TestPlugin, language: &str) -> PluginFile {
        let path = self.files.with("plugin.pplug", &plugin.pack());
        let file = soon(self.owner.read_plugin(path, language)).await;
        file.expect("a plugin")
    }
}
