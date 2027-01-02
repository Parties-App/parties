//! What a person is asked about the file of a plugin: whether it is new, what
//! it takes the place of, and when the question does not hold any more.

#[path = "support/playing.rs"]
mod playing;
#[path = "support/plugin_owner.rs"]
mod plugin_owner;
mod support;

use parties_core::{AddPluginError, PluginFile, SessionHandle};
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{self, PluginAbilityKind, PluginState};
use parties_testkit::TestPlugin;
use plugin_owner::{Party, quiet};
use support::soon;

async fn list(by: &SessionHandle) -> Vec<ListedPlugin> {
    soon(by.list_plugins("en")).await.expect("a list").plugins
}

fn version_before(file: &PluginFile) -> Option<&str> {
    file.installed.as_ref().map(|one| &one.version[..])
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
    assert_eq!(version_before(&second), Some("1.0.0"));
    assert!(second.is_update());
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
    let plugin = &list(&party.owner).await[0];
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
    assert_eq!(version_before(&file), Some("1.0.0"));
    assert!(!file.is_update());
    assert!(file.abilities.iter().all(|one| !one.approved));
    party.server.shutdown().await;
}

/// The answer holds for what the party had as the file was read: another
/// package, its approval, and its removal each need another question.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_is_sent_when_the_party_has_something_else_than_the_question_said() {
    let party = Party::new(222).await;
    let owner = &party.owner;
    let adds = async |file: &PluginFile| {
        let before = list(owner).await;
        let end = soon(owner.add_plugin(file, |_| ())).await;
        assert_eq!(end, Err(AddPluginError::PartyChanged));
        let after = list(owner).await;
        let packages = |plugins: Vec<ListedPlugin>| -> Vec<_> {
            plugins.into_iter().map(|one| one.info.sha512).collect()
        };
        assert_eq!(packages(after), packages(before));
    };
    let new = party.shown(&quiet("1.1.0"), "en").await;
    // Nobody approved it yet, so it is new all the same.
    let installed = owner.install_plugin(quiet("1.0.0").pack().into());
    soon(installed).await.expect("there is room");
    adds(&new).await;
    let second = party.shown(&quiet("1.1.0"), "en").await;
    assert!(!second.is_update());

    let approval = list(owner).await[0].approval();
    soon(owner.request(approval)).await.expect("approved");
    adds(&second).await;
    let third = party.shown(&quiet("1.1.0"), "en").await;
    assert!(third.is_update());

    // The same version, asking for the same, and another package.
    let other = quiet("1.0.0").with_file("l10n/fr.ftl", b"name = Musique\n".to_vec());
    let installed = soon(owner.install_plugin(other.pack().into())).await;
    installed.expect("installed");
    let info = &list(owner).await[0].info;
    assert_eq!((&info.version[..], info.is_update), ("1.0.0", true));
    adds(&third).await;

    // It asks for more, and nothing changes but that this is approved.
    let more = quiet("1.0.1").asking("chat-post = true\nvoice-play = true");
    let installed = soon(owner.install_plugin(more.pack().into())).await;
    installed.expect("installed");
    let before = party.shown(&quiet("1.1.0"), "en").await;
    let approval = list(owner).await[0].approval();
    soon(owner.request(approval)).await.expect("approved");
    let after = party.shown(&quiet("1.1.0"), "en").await;
    let but_approved = |file: &PluginFile| {
        let installed = file.installed.clone().expect("there is one");
        (installed.version, installed.sha512, installed.was_approved)
    };
    assert_eq!(but_approved(&before), but_approved(&after));
    adds(&before).await;

    let fourth = party.shown(&quiet("1.1.0"), "en").await;
    let remove = v2::RemovePlugin {
        plugin_id: info.id.clone(),
        keep_files: false,
    };
    soon(owner.request(remove)).await.expect("removed");
    adds(&fourth).await;
    party.server.shutdown().await;
}

/// The very package arrived, by somebody else or before the answer was lost.
/// The person has said yes to all there is of it: it is not sent again, and
/// nobody is asked.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_package_that_is_there_already_is_not_sent_again() {
    let party = Party::new(224).await;
    let owner = &party.owner;
    let now = async |id: &str| {
        let all = list(owner).await.into_iter();
        let mut all = all.filter(|one| one.info.id == id);
        all.next().expect("it is there")
    };
    for (id, is_approved) in [("org.example.one", false), ("org.example.two", true)] {
        let package = TestPlugin::new(id, "1.0.0").asking("chat-post = true");
        let file = party.shown(&package, "en").await;
        assert_eq!(version_before(&file), None);
        // Nothing can be sent of it any more.
        std::fs::remove_file(file.path.as_ref().expect("a file")).expect("it was there");
        installs(owner, &package).await;
        if is_approved {
            let approval = now(id).await.approval();
            soon(owner.request(approval)).await.expect("approved");
        }
        let end = soon(owner.add_plugin(&file, |_| ())).await;
        assert_eq!(end, Ok(()));
        let info = now(id).await.info;
        assert!(info.is_update && info.abilities.iter().all(|one| one.approved));
        assert_eq!(info.state(), PluginState::Off);
    }

    let asks = |id, version, what| TestPlugin::new(id, version).asking(what);

    // They were shown one thing as new, and now nothing of it is approved: the
    // version between the two asked for nothing.
    let id = "org.example.three";
    let first = asks(id, "1.0.0", "chat-post = true");
    let first = party.shown(&first, "en").await;
    let added = soon(owner.add_plugin(&first, |_| ())).await;
    added.expect("added");
    let more = asks(id, "1.2.0", "chat-post = true\nvoice-play = true");
    let update = party.shown(&more, "en").await;
    installs(owner, &TestPlugin::new(id, "1.1.0")).await;
    installs(owner, &more).await;
    let end = soon(owner.add_plugin(&update, |_| ())).await;
    assert_eq!(end, Err(AddPluginError::PartyChanged));
    let info = now(id).await.info;
    assert!(info.abilities.iter().all(|one| !one.approved));

    // They were shown two things as new, and one of them is approved by now.
    let id = "org.example.four";
    let both = asks(id, "1.1.0", "chat-post = true\nvoice-play = true");
    let new = party.shown(&both, "en").await;
    installs(owner, &asks(id, "1.0.0", "chat-post = true")).await;
    let approval = now(id).await.approval();
    soon(owner.request(approval)).await.expect("approved");
    installs(owner, &both).await;
    let end = soon(owner.add_plugin(&new, |_| ())).await;
    assert_eq!(end, Ok(()));
    let info = now(id).await.info;
    assert!(info.abilities.iter().all(|one| one.approved));
    party.server.shutdown().await;
}

/// The party gets a package, and nobody approves it.
async fn installs(owner: &SessionHandle, package: &TestPlugin) {
    let installed = owner.install_plugin(package.pack().into());
    soon(installed).await.expect("there is room");
}
