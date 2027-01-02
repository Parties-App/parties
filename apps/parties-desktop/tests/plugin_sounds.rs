//! What the page of a plugin is heard with: from the server, which starts its
//! activity, by way of the real core and the shell to the output of the cues, which
//! is a fake here.

mod support;

#[path = "../../../crates/parties-plugin-host/tests/common/guest.rs"]
mod guest;

use core::time::Duration;
use std::sync::Arc;

use parties_audio::sounds::{Cue, MAX_PLUGIN_SOUND_PEAK};
use parties_core::{
    Connect, Engine, EngineConfig, HeadlessPlatform, PlatformServices, ServerRef, SessionHandle,
};
use parties_desktop::services::fake::Fakes;
use parties_desktop::shell::Shell;
use parties_identity::{Host, JoinLink, PhraseV2};
use parties_proto::v2;
use parties_store::{IdentitySecret, MemoryKeystore, NewKey, Store, Timestamp};
use parties_testkit::TestPlugin;
use parties_transport::handshake::client::ClientInfo;
use parties_ui::Command;
use parties_ui::commands::ActivityCommand;
use parties_ui::model::{PageStands, Presence, View};
use support::{TestServer, join_party, make_identity, setup, shows, soon, start, until};
use wit_component::ComponentEncoder;

const PLUGIN: &str = "org.example.poker";
/// A sound that is asked for is there long before that.
const SETTLES: Duration = Duration::from_millis(400);

/// A file of one sample, as loud as there can be.
fn wav() -> Vec<u8> {
    let mut file = b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    file.extend(48_000_u32.to_le_bytes());
    file.extend(96_000_u32.to_le_bytes());
    file.extend(b"\x02\0\x10\0data\x02\0\0\0\0\x80");
    file
}

/// `plugins/escape` on the server and `plugins/sketch` in the window, with a sound.
fn plugin() -> TestPlugin {
    let module = guest::building::build("sketch", "wasm32-unknown-unknown");
    let page = ComponentEncoder::default()
        .module(&module)
        .and_then(|encoder| encoder.validate(true).encode())
        .expect("a component");
    TestPlugin::new(PLUGIN, "1.0.0")
        .made_by("Example Games")
        .asking("voice-play = true\nvoice-listen = true\nchat-post = true")
        .with_settings(concat!(
            "[activity]\nchannels = [\"voice\"]\nopens = \"page\"\n",
            "[[command]]\nname = \"obey\"\nsummary = \"label\"\n"
        ))
        .with_texts("name = Poker\nsummary = Cards.\nlabel = Obey\n")
        .with_server(guest::escape())
        .with_file("client.wasm", page)
        .with_file("assets/deal.wav", wav())
}

/// The owner of the party, without a window.
struct Owner {
    session: SessionHandle,
    /// The session ends with it.
    _engine: Engine,
    room: u64,
    text: u64,
}

impl Owner {
    async fn of(server: &TestServer) -> Self {
        let mut store = Store::open_in_memory().expect("a database");
        let keystore = Arc::<MemoryKeystore>::default();
        let phrase = PhraseV2::from_entropy(&[7; 16]).expect("a phrase");
        let secret = IdentitySecret::from_phrase(phrase);
        let key = NewKey::Device {
            secret: &secret,
            label: "This device",
        };
        let now = Timestamp::from_unix_millis(1_760_000_000_000);
        store.add_key(&*keystore, key, now).expect("an identity");
        let info = ClientInfo {
            name: "parties-desktop tests".to_owned(),
            version: "0".to_owned(),
            platform: "test".to_owned(),
        };
        let platform: Arc<dyn PlatformServices> = Arc::new(HeadlessPlatform::new(keystore, info));
        let engine =
            Engine::with_config(platform, store, EngineConfig::default()).expect("in a runtime");
        let claim = JoinLink::new(
            Host::parse("127.0.0.1").expect("a host"),
            server.address.port(),
            Some(server.claim.clone()),
            server.key.public_key(),
        );
        let party = ServerRef::link(&claim.expect("a join code")).expect("a join code");
        let connected = soon(engine.connect(party.with_display_name("Olena"))).await;
        let Connect::Connected(session) = connected.expect("the server admits her") else {
            panic!("a join code vouches for the key");
        };
        let session = engine.session(session).expect("she is there");
        let state = session.state();
        let of = |kind: v2::ChannelKind| {
            let mut channels = state.channels.values();
            let channel = channels.find(|channel| channel.kind() == kind);
            channel.expect("a new party has one").id
        };
        Self {
            room: of(v2::ChannelKind::Voice),
            text: of(v2::ChannelKind::Text),
            session,
            _engine: engine,
        }
    }

    /// The plugin is there and works in both channels.
    async fn adds(&self, plugin: &TestPlugin) {
        let installed = soon(self.session.install_plugin(plugin.pack().into())).await;
        installed.expect("installed");
        let listed = soon(self.session.list_plugins("en")).await.expect("a list");
        let approve = listed.plugins[0].approval();
        soon(self.session.request(approve)).await.expect("approved");
        let plugin_id = PLUGIN.to_owned();
        let channels = v2::SetPluginChannels {
            plugin_id: plugin_id.clone(),
            channel_ids: vec![self.room, self.text],
        };
        soon(self.session.request(channels))
            .await
            .expect("on there");
        let enabled = true;
        let on = v2::EnablePlugin { plugin_id, enabled };
        soon(self.session.request(on)).await.expect("turned on");
    }

    /// Has every page of the activity play the sound.
    async fn cues(&self, activity: u64) {
        let run = v2::RunCommand {
            plugin_id: PLUGIN.to_owned(),
            channel_id: self.text,
            name: "obey".to_owned(),
            arguments: format!("party send-all {activity} cue 1 deal.wav"),
        };
        soon(self.session.request(run)).await.expect("it answers");
    }
}

/// Mila opens the activity she starts. Gives its id.
async fn opens(shell: &Shell, owner: &Owner) -> u64 {
    let model = shell.model();
    let room = model.snapshot().voice_rooms[0].id;
    assert_eq!(room.0, owner.room);
    model.dispatch(Command::JoinRoom(room));
    model.dispatch(Command::ShowRoom);
    shows(&model, "what the room offers", |state| {
        state.activities.offered
    })
    .await;
    let View::Party(party) = model.snapshot().switcher.view else {
        panic!("the party is in front");
    };
    let plugin = PLUGIN.to_owned();
    let start = ActivityCommand::Start {
        party,
        room,
        plugin,
    };
    model.dispatch(Command::Activities(start));
    shows(&model, "the question", |state| state.prompt.is_some()).await;
    model.dispatch(Command::AcceptPrompt);
    let state = shows(&model, "the page", |state| {
        let page = state.activities.page.as_ref();
        page.is_some_and(|page| page.stands == PageStands::Open)
    })
    .await;
    state.activities.page.expect("it was there").activity.id
}

/// A sound of a page has the volume of the sounds of the client, and is silent
/// with them. Somebody who is deafened hears it as they hear those. Once the page is
/// closed the output is told that nobody wants it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_sounds_of_a_page_go_the_way_of_the_cues() {
    let folders = [(); 2].map(|()| tempfile::tempdir().expect("a directory"));
    let [data, servers] = &folders;
    let server = TestServer::start(servers.path());
    let owner = Owner::of(&server).await;
    owner.adds(&plugin()).await;
    let code = soon(owner.session.request(v2::CreateJoinCode::default())).await;

    let fakes = Fakes::default();
    let shell = start(setup(data.path(), false), &fakes).await;
    make_identity(&shell).await;
    join_party(&shell, code.expect("a join code").code).await;
    let activity = opens(&shell, &owner).await;
    let model = shell.model();
    let heard = || fakes.cues.of_plugins();

    owner.cues(activity).await;
    until("the sound", || heard().len() == 1).await;
    let (sound, volume, is_wanted) = heard().remove(0);
    assert_eq!((volume, is_wanted), (1.0, true));
    assert_eq!(sound.samples(), [-MAX_PLUGIN_SOUND_PEAK]);

    // At the volume as it is then, and through the ears of who is deafened.
    model.sound_volume_signal().set(40);
    model.dispatch(Command::ToggleDeafen);
    until("the sound of it", || {
        fakes.cues.cues().contains(&Cue::Deafen)
    })
    .await;
    owner.cues(activity).await;
    until("the next", || heard().len() == 2).await;
    assert_eq!(heard()[1].1, 0.4);

    model.dispatch(Command::SetPresence(Presence::DoNotDisturb));
    shows(&model, "do not disturb", |state| state.app.do_not_disturb).await;
    owner.cues(activity).await;
    tokio::time::sleep(SETTLES).await;
    assert_eq!(heard().len(), 2);
    model.dispatch(Command::SetPresence(Presence::Online));
    shows(&model, "online", |state| !state.app.do_not_disturb).await;
    owner.cues(activity).await;
    until("the last", || heard().len() == 3).await;

    let page = model.snapshot().activities.page.expect("it is open");
    model.dispatch(Command::Activities(ActivityCommand::Close(page.number)));
    until("nobody wants it", || {
        heard().iter().all(|(.., wanted)| !wanted)
    })
    .await;
    soon(shell.stop()).await;
    server.shutdown().await;
}
