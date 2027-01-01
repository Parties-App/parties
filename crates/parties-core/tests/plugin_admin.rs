//! What those who administer a party do with its plugins, through the calls a
//! page makes (`docs/architecture/21-plugins.md` section 8).

#[path = "support/playing.rs"]
mod playing;
mod support;

use core::time::Duration;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use parties_core::{
    AddPluginError, AddStep, PluginFile, PluginFileError, RequestError, ServerRef, SessionHandle,
};
use parties_proto::bulk;
use parties_proto::limits::{MAX_PLUGIN_PACKAGE_LEN, MAX_PLUGINS};
use parties_proto::plugins::{ListedPlugin, page};
use parties_proto::v2::client_frame::Body;
use parties_proto::v2::plugin_setting_change::Value;
use parties_proto::v2::response::Payload;
use parties_proto::v2::{
    self, ChannelKind, PluginAbilityKind, PluginCause, PluginPackageFault, PluginSettingFault,
    PluginState, Status, StatusCode,
};
use parties_testkit::TestPlugin;
use playing::{MUSIC, RUNS_WITHIN, obeys, sign_in, that_obeys};
use support::real::{RealServer, TempDir};
use support::{Client, TestServer, snapshot, soon};

const TEXTS: &str = "name = Music\nsummary = Plays\nlabel = A setting\n";
const SETTINGS: &str = r#"
[[setting]]
key = "greeting"
kind = "text"
label = "label"
most = 20
[[setting]]
key = "token"
kind = "secret"
label = "label"
required = true
"#;

/// A plugin that asks for one thing.
fn quiet(version: &str) -> TestPlugin {
    TestPlugin::new(MUSIC, version)
        .asking("chat-post = true")
        .with_texts(TEXTS)
        .with_file("l10n/de.ftl", b"name = Musik\n".to_vec())
}

/// The files somebody has on their device.
struct Files(TempDir);

impl Files {
    fn with(&self, name: &str, contents: &[u8]) -> PathBuf {
        let path = self.0.file(name);
        std::fs::write(&path, contents).expect("written");
        path
    }
}

/// A party on the real server, with its owner.
struct Party {
    server: RealServer,
    client: Client,
    owner: SessionHandle,
    files: Files,
}

impl Party {
    async fn new(seed: u8) -> Self {
        let server = RealServer::start(seed);
        let client = Client::new(seed);
        let link = ServerRef::link(&server.link(None)).expect("a link");
        let owner = sign_in(&client, link.with_join_code(server.owner_code())).await;
        Self {
            server,
            client,
            owner,
            files: Files(TempDir::new(&format!("plugin-files-{seed}"))),
        }
    }

    async fn shown(&self, plugin: &TestPlugin, language: &str) -> PluginFile {
        let path = self.files.with("plugin.pplug", &plugin.pack());
        let file = soon(self.owner.read_plugin(path, language)).await;
        file.expect("a plugin")
    }

    /// Somebody else who may do this in the party.
    async fn member(&self, seed: u8, permissions: u64) -> (Client, SessionHandle) {
        let role = v2::CreateRole {
            name: "Managers".to_owned(),
            permissions,
            ..v2::CreateRole::default()
        };
        let role = soon(self.owner.request(role)).await.expect("a role");
        let code = v2::CreateJoinCode {
            role_ids: vec![role.id],
            ..v2::CreateJoinCode::default()
        };
        let code = soon(self.owner.request(code)).await.expect("a join code");
        let client = Client::new(seed);
        let link = ServerRef::link(&self.server.link(None)).expect("a link");
        let link = link.with_join_code(support::real::secret(&code.code));
        let member = sign_in(&client, link).await;
        (client, member)
    }
}

async fn list(by: &SessionHandle) -> Vec<ListedPlugin> {
    soon(by.list_plugins("de-AT"))
        .await
        .expect("a list")
        .plugins
}

/// The one plugin there is.
async fn only(by: &SessionHandle) -> ListedPlugin {
    let mut plugins = list(by).await;
    assert_eq!(plugins.len(), 1);
    plugins.remove(0)
}

/// The same once its files are counted, which nobody waits for who adds it.
async fn only_counted(by: &SessionHandle) -> ListedPlugin {
    soon(async {
        loop {
            let plugin = only(by).await;
            if plugin.info.folder_size.is_some() {
                return plugin;
            }
        }
    })
    .await
}

fn of(key: &str, value: Value) -> v2::PluginSettingChange {
    v2::PluginSettingChange {
        key: key.to_owned(),
        value: Some(value),
    }
}

fn configure(changes: Vec<v2::PluginSettingChange>) -> v2::ConfigurePlugin {
    v2::ConfigurePlugin {
        plugin_id: MUSIC.to_owned(),
        changes,
    }
}

fn enable(enabled: bool) -> v2::EnablePlugin {
    v2::EnablePlugin {
        plugin_id: MUSIC.to_owned(),
        enabled,
    }
}

fn remove(keep_files: bool) -> v2::RemovePlugin {
    v2::RemovePlugin {
        plugin_id: MUSIC.to_owned(),
        keep_files,
    }
}

async fn until(by: &SessionHandle, state: PluginState) -> ListedPlugin {
    let there = async {
        loop {
            let plugin = only(by).await;
            if plugin.info.state() == state {
                return plugin;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    let there = tokio::time::timeout(RUNS_WITHIN, there).await;
    there.expect("it gets there in time")
}

/// From a file on the device to a plugin that runs, and to none, by the owner,
/// while somebody who manages the party has the page open.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_is_added_set_up_turned_on_and_removed() {
    let party = Party::new(211).await;
    let owner = &party.owner;
    let manages = parties_perm::Permissions::MANAGE_SERVER.bits();
    let (_client, manager) = party.member(212, manages).await;
    assert!(list(&manager).await.is_empty());

    // What the dialog shows, before anything is sent.
    let settings = format!("[activity]\nchannels = [\"text\"]\nopens = \"nothing\"\n{SETTINGS}");
    let plugin = that_obeys("1.0.0", &settings)
        .with_texts(TEXTS)
        .with_file("l10n/de.ftl", b"name = Musik\n".to_vec());
    let file = party.shown(&plugin, "de").await;
    assert_eq!((&file.name[..], &file.version[..]), ("Musik", "1.0.0"));
    assert_eq!((&file.publisher[..], &file.installed), ("The tests", &None));
    assert!(!file.is_update);
    assert!(file.abilities.iter().all(|ability| !ability.approved));
    assert!(list(owner).await.is_empty(), "reading sends nothing");

    let steps = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&steps);
    let on_step = move |step| heard.lock().expect("the steps").push(step);
    soon(owner.add_plugin(&file, on_step)).await.expect("added");
    let steps = steps.lock().expect("the steps").clone();
    assert_eq!(steps.last(), Some(&AddStep::Approving));

    // Both see it, approved and off, in the language each asks for.
    let seen = only_counted(&manager).await;
    assert_eq!(seen, only_counted(owner).await);
    assert_eq!(seen.info.name, "Musik");
    assert_eq!(seen.info.summary, "Plays");
    assert_eq!(
        (seen.info.state(), seen.info.cause()),
        (PluginState::Off, PluginCause::TurnedOff)
    );
    assert!(seen.info.abilities.iter().all(|ability| ability.approved));
    assert_eq!(seen.info.folder_size, Some(0));
    let kinds: Vec<_> = seen.info.channel_kinds().collect();
    assert_eq!(kinds, [ChannelKind::Text]);

    // It is on and waits for its secret.
    soon(manager.request(enable(true))).await.expect("on");
    let waits = only(owner).await;
    assert_eq!(waits.info.state(), PluginState::NeedsSettings);
    let missing: Vec<_> = waits.settings.iter().filter(|one| one.is_missing).collect();
    assert_eq!(missing[0].key, "token");

    // All settings together: one that is wrong keeps the others back.
    let hello = || of("greeting", Value::Text("hello".to_owned()));
    let secret = |value: &str| {
        let value = value.to_owned();
        of("token", Value::Secret(v2::PluginSecret { value }))
    };
    let refused = soon(manager.request(configure(vec![hello(), secret("")]))).await;
    assert!(
        matches!(
            &refused,
            Err(RequestError::RefusedSetting { key, fault: PluginSettingFault::NotALine, .. })
                if key == "token"
        ),
        "{refused:?}"
    );
    assert!(only(owner).await.settings.iter().all(|one| !one.is_set));
    let both = configure(vec![hello(), secret("hush")]);
    soon(manager.request(both)).await.expect("set up");
    let set_up = only(owner).await;
    let values: Vec<_> = set_up
        .settings
        .iter()
        .map(|one| (one.is_set, &one.value[..]))
        .collect();
    assert_eq!(
        values,
        [(true, "hello"), (true, "")],
        "a secret never comes back"
    );

    // The channels, and a word it obeys there.
    let channel = owner.state().channels_of(ChannelKind::Text)[0].id;
    let on = v2::SetPluginChannels {
        plugin_id: MUSIC.to_owned(),
        channel_ids: vec![channel],
    };
    soon(owner.request(on)).await.expect("on there");
    until(owner, PluginState::Running).await;
    let written = tokio::time::timeout(RUNS_WITHIN, obeys(owner, channel, "file std write a 5000"));
    assert_eq!(written.await.expect("in time").expect("it answers"), "ok");
    soon(owner.request(enable(false))).await.expect("off");
    let off = only(&manager).await;
    assert_eq!(off.info.state(), PluginState::Off);
    assert_eq!(off.info.channel_ids, [channel]);
    let size = off.info.folder_size.expect("it was counted");
    assert!(size >= 5000, "{size}");

    // Its files stay, and it goes on from them.
    soon(owner.request(remove(true))).await.expect("removed");
    assert!(list(&manager).await.is_empty());
    soon(adds_again(owner, &file)).await;
    let size = only_counted(owner).await.info.folder_size;
    assert!(size.is_some_and(|size| size >= 5000), "{size:?}");
    // And without them.
    soon(owner.request(remove(false))).await.expect("removed");
    soon(adds_again(owner, &file)).await;
    assert_eq!(only_counted(owner).await.info.folder_size, Some(0));
    party.server.shutdown().await;
}

/// Adds a plugin whose files may still be there from before.
async fn adds_again(owner: &SessionHandle, file: &PluginFile) {
    loop {
        match owner.add_plugin(file, |_| ()).await {
            Err(AddPluginError::StillRemoving) => {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            added => return added.expect("added"),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_that_is_no_plugin_says_what_is_wrong_and_nothing_is_sent() {
    let party = Party::new(213).await;
    let whole = quiet("1.0.0").pack();
    let too_large = vec![0; MAX_PLUGIN_PACKAGE_LEN + 1];
    let newer = quiet("1.0.0").for_api("99.0").pack();
    for (name, contents, expected) in [
        (
            "notes.txt",
            &b"a list of songs"[..],
            PluginPackageFault::NoPackage,
        ),
        (
            "half.pplug",
            &whole[..whole.len() / 2],
            PluginPackageFault::Damaged,
        ),
        ("newer.pplug", &newer, PluginPackageFault::Newer),
        ("film.pplug", &too_large, PluginPackageFault::TooLarge),
    ] {
        let path = party.files.with(name, contents);
        let refused = soon(party.owner.read_plugin(path, "en")).await;
        assert!(
            matches!(&refused, Err(PluginFileError::Refused { fault, .. }) if *fault == expected),
            "{name}: {refused:?}"
        );
    }
    let nowhere = party.files.0.file("nowhere.pplug");
    for path in [nowhere, party.files.0.path().to_path_buf()] {
        let refused = soon(party.owner.read_plugin(path, "en")).await;
        assert!(
            matches!(refused, Err(PluginFileError::Io(_))),
            "{refused:?}"
        );
    }
    party.server.shutdown().await;
}

/// The person is asked about what is new, and approves the version they saw.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_update_says_of_which_version_and_what_is_new() {
    let party = Party::new(214).await;
    let first = party.shown(&quiet("1.0.0"), "en").await;
    soon(party.owner.add_plugin(&first, |_| ()))
        .await
        .expect("added");
    let more = quiet("1.1.0").asking("chat-post = true\nvoice-play = true");
    let second = party.shown(&more, "en").await;
    assert_eq!(second.installed.as_deref(), Some("1.0.0"));
    assert!(second.is_update);
    let abilities = second.abilities.iter();
    let abilities: Vec<_> = abilities.map(|one| (one.kind(), one.approved)).collect();
    assert_eq!(
        abilities,
        [
            (PluginAbilityKind::VoicePlay, false),
            (PluginAbilityKind::ChatPost, true)
        ]
    );
    soon(party.owner.add_plugin(&second, |_| ()))
        .await
        .expect("updated");
    let plugin = only(&party.owner).await;
    assert_eq!(plugin.info.version, "1.1.0");
    assert_eq!(plugin.info.state(), PluginState::Off);
    party.server.shutdown().await;
}

/// The party has its file and nobody approved it: as if it were not there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_nobody_ever_approved_counts_as_new() {
    let party = Party::new(221).await;
    let installed = party.owner.install_plugin(quiet("1.0.0").pack().into());
    soon(installed).await.expect("there is room");
    let file = party.shown(&quiet("1.1.0"), "en").await;
    assert_eq!(file.installed.as_deref(), Some("1.0.0"));
    assert!(!file.is_update);
    assert!(file.abilities.iter().all(|one| !one.approved));
    party.server.shutdown().await;
}

/// There is room for no other plugin, and still for a version of one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_party_with_as_many_plugins_as_it_may_takes_no_other() {
    let party = Party::new(220).await;
    for number in 1..=MAX_PLUGINS {
        let plugin = TestPlugin::new(&format!("org.example.n{number}"), "1.0.0");
        let installed = soon(party.owner.install_plugin(plugin.pack().into())).await;
        installed.expect("there is room");
    }
    let file = party.shown(&quiet("1.0.0"), "en").await;
    let added = soon(party.owner.add_plugin(&file, |_| ())).await;
    assert_eq!(added, Err(AddPluginError::Full));
    let plugins = list(&party.owner).await;
    assert_eq!(plugins.len(), MAX_PLUGINS);
    assert!(plugins.iter().all(|plugin| plugin.info.id != MUSIC));
    let newer = TestPlugin::new("org.example.n1", "1.1.0");
    let file = party.shown(&newer, "en").await;
    let added = soon(party.owner.add_plugin(&file, |_| ())).await;
    assert_eq!(added, Ok(()));
    party.server.shutdown().await;
}

/// Somebody installs something else between the file and the approval.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_is_approved_but_what_was_shown() {
    let party = Party::new(215).await;
    let file = party.shown(&quiet("1.0.0"), "en").await;
    let other = party.owner.clone();
    // Of the same version, asking for the same.
    let another = quiet("1.0.0").with_file("assets/other.png", icon()).pack();
    let on_step = |step| {
        if step == AddStep::Approving {
            let installs = other.install_plugin(another.clone().into());
            let runtime = tokio::runtime::Handle::current();
            let installed = tokio::task::block_in_place(|| runtime.block_on(soon(installs)));
            installed.expect("installed");
        }
    };
    let added = soon(party.owner.add_plugin(&file, on_step)).await;
    assert_eq!(added, Err(AddPluginError::NotWhatWasShown));
    let plugin = only(&party.owner).await;
    assert_eq!(plugin.info.state(), PluginState::NeedsApproval);
    assert!(plugin.info.abilities.iter().all(|one| !one.approved));
    // The page shows what is there now, and that can be approved.
    soon(party.owner.request(plugin.approval()))
        .await
        .expect("approved");
    assert_eq!(only(&party.owner).await.info.state(), PluginState::Off);
    party.server.shutdown().await;
}

fn icon() -> Vec<u8> {
    let mut picture = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    picture.extend([0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0]);
    picture
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_that_became_another_is_not_sent_as_the_one_that_was_shown() {
    let party = Party::new(216).await;
    let file = party.shown(&quiet("1.0.0"), "en").await;
    let more = quiet("1.0.0").asking("chat-read = true").pack();
    let path = party.files.with("plugin.pplug", &more);
    let added = soon(party.owner.add_plugin(&file, |_| ())).await;
    assert_eq!(added, Err(AddPluginError::FileChanged));
    std::fs::remove_file(path).expect("removed");
    let added = soon(party.owner.add_plugin(&file, |_| ())).await;
    assert_eq!(added, Err(AddPluginError::FileChanged));
    assert!(list(&party.owner).await.is_empty());
    party.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn whoever_does_not_own_the_party_is_told_so_before_anything_is_sent() {
    let party = Party::new(217).await;
    let manages = parties_perm::Permissions::MANAGE_SERVER.bits();
    let (_client, manager) = party.member(218, manages).await;
    let file = party.files.with("plugin.pplug", &quiet("1.0.0").pack());
    let file = soon(manager.read_plugin(file, "en"))
        .await
        .expect("a plugin");
    let mut sent = 0;
    let added = soon(manager.add_plugin(&file, |step| {
        if let AddStep::Sending { sent: now, .. } = step {
            sent = now;
        }
    }))
    .await;
    assert!(
        matches!(
            &added,
            Err(AddPluginError::Failed(
                parties_core::TransferError::Refused(RequestError::PermissionDenied { .. })
            ))
        ),
        "{added:?}"
    );
    assert_eq!(sent, 0);
    party.server.shutdown().await;
}

/// The session is over before anything is sent.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_a_connection_the_caller_hears_it_at_once() {
    let party = Party::new(219).await;
    let file = party.shown(&quiet("1.0.0"), "en").await;
    assert!(soon(party.client.engine.disconnect(party.owner.id())).await);
    let added = soon(party.owner.add_plugin(&file, |_| ())).await;
    assert_eq!(added, Err(AddPluginError::Disconnected));
    party.server.shutdown().await;
}

fn listing(enabled: bool) -> Payload {
    let info = v2::PluginInfo {
        id: MUSIC.to_owned(),
        version: "1.0.0".to_owned(),
        enabled,
        ..v2::PluginInfo::default()
    };
    Payload::ListPlugins(page(vec![ListedPlugin {
        info,
        settings: Vec::new(),
    }]))
}

/// The list was made before the change and comes after its answer: nobody gets
/// it. The order is that of the server of the test, and no matter of speed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_list_from_before_a_change_is_asked_for_again() {
    let mut server = TestServer::start(1, snapshot("Night Shift"));
    let client = Client::new(9);
    let session = client.join(&server).await;
    let mut peer = server.peer().await;
    let handle = client.engine.session(session).expect("the session");
    let asks = handle.clone();
    let asking = tokio::spawn(async move { asks.list_plugins("en").await });
    let mut old = peer.bulk().await;
    let (changed, ()) = tokio::join!(handle.request(enable(true)), async {
        let (id, _) = peer
            .expect(|body| matches!(body, Body::EnablePlugin(_)).then_some(()))
            .await;
        peer.ok(id, None).await;
    });
    changed.expect("taken");
    let answer = |id, enabled| bulk::split(id, listing(enabled)).expect("splits");
    old.send(&answer(old.request.request_id, false)).await;
    old.finish();
    let mut new = peer.bulk().await;
    new.send(&answer(new.request.request_id, true)).await;
    new.finish();
    let list = soon(asking).await.expect("no panic").expect("a list");
    assert!(list.plugins[0].info.enabled);

    // The next one has the larger number.
    let (next, ()) = tokio::join!(handle.list_plugins("en"), async {
        let mut stream = peer.bulk().await;
        stream.send(&answer(stream.request.request_id, true)).await;
        stream.finish();
    });
    assert!(next.expect("a list").number > list.number);
}

/// What the server says of a value or of a package comes as a value.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fault_this_version_does_not_know_is_an_invalid_request() {
    let mut server = TestServer::start(1, snapshot("Night Shift"));
    let client = Client::new(9);
    let session = client.join(&server).await;
    let mut peer = server.peer().await;
    let handle = client.engine.session(session).expect("the session");
    let invalid = Status {
        code: StatusCode::Invalid.into(),
        message: "why".to_owned(),
        ..Status::default()
    };
    let of_a_setting = |fault| Status {
        plugin_setting: Some(v2::PluginSettingRefusal {
            key: "greeting".to_owned(),
            fault,
        }),
        ..invalid.clone()
    };
    let of_a_package = |plugin_package| Status {
        plugin_package,
        ..invalid.clone()
    };
    let message = || "why".to_owned();
    let setting = |fault| RequestError::RefusedSetting {
        key: "greeting".to_owned(),
        fault,
        message: message(),
    };
    let too_long = PluginSettingFault::TooLong;
    let fault = PluginPackageFault::Newer;
    let package = RequestError::RefusedPackage {
        fault,
        message: message(),
    };
    for (status, expected) in [
        (of_a_setting(too_long.into()), setting(too_long)),
        (of_a_setting(99), setting(PluginSettingFault::Unspecified)),
        (of_a_package(fault.into()), package),
        (
            of_a_package(99),
            RequestError::Invalid { message: message() },
        ),
    ] {
        let (answer, ()) = tokio::join!(handle.request(enable(true)), async {
            let frame = peer.request().await;
            peer.status(frame.request_id, status).await;
        });
        let error = answer.expect_err("refused");
        assert!(error.is_refusal());
        assert_eq!(error.server_message(), "why");
        assert_eq!(error, expected);
    }
}
