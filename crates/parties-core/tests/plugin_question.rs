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

    let fourth = party.shown(&quiet("1.1.0"), "en").await;
    let remove = v2::RemovePlugin {
        plugin_id: info.id.clone(),
        keep_files: false,
    };
    soon(owner.request(remove)).await.expect("removed");
    adds(&fourth).await;
    party.server.shutdown().await;
}
