//! The requests about plugins in the matrix, and the ones only the owner
//! makes.

use parties_perm::Permissions;
use parties_proto::v2::{self, StatusCode, client_frame::Body};
use parties_server::gate::RequestKind;
use parties_testkit::TestPlugin;

use super::common::playing::{command, end, player, start};
use super::common::plugins::{announce, facts};
use super::common::{Client, code};
use super::{Fixture, send};

const ID: &str = "org.example.dice";
const GAME: &str = "org.example.game";

fn dice() -> TestPlugin {
    TestPlugin::new(ID, "1.0.0")
        .asking("chat-post = true")
        .with_settings("[[setting]]\nkey = \"greeting\"\nkind = \"text\"\nlabel = \"label\"")
}

/// A plugin that runs in the text channel.
fn game(f: &mut Fixture) {
    let game = player(GAME, "1.0.0", "\"text\"", 1);
    f.h.play(f.owner, &game, &[f.text]);
}

/// One valid request of a kind about plugins, for a server that has one.
pub fn prepare(f: &mut Fixture, kind: RequestKind) -> Body {
    match kind {
        RequestKind::StartActivity => {
            game(f);
            return start(GAME, f.text);
        }
        RequestKind::EndActivity => {
            game(f);
            return end(f.h.start(f.actor, GAME, f.text));
        }
        RequestKind::RunCommand => {
            game(f);
            return command(GAME, f.text, "play");
        }
        RequestKind::InstallIncludedPlugin => {
            f.h.comes_with(&[dice()]);
            return f.h.add_included(&dice());
        }
        _ => {}
    }
    f.h.install(f.owner, &dice());
    let plugin_id = ID.to_owned();
    match kind {
        RequestKind::InstallPlugin => announce(&dice().pack()),
        RequestKind::ApprovePlugin => Body::ApprovePlugin(v2::ApprovePlugin {
            plugin_id,
            version: "1.0.0".to_owned(),
            capabilities: vec!["chat-post".to_owned()],
            sha512: facts(&dice().pack()).sha512.to_vec().into(),
        }),
        RequestKind::ConfigurePlugin => Body::ConfigurePlugin(v2::ConfigurePlugin {
            plugin_id,
            changes: vec![v2::PluginSettingChange {
                key: "greeting".to_owned(),
                value: Some(v2::plugin_setting_change::Value::Text("hello".to_owned())),
            }],
        }),
        RequestKind::SetPluginChannels => Body::SetPluginChannels(v2::SetPluginChannels {
            plugin_id,
            channel_ids: vec![f.text.0, f.voice.0],
        }),
        RequestKind::EnablePlugin => Body::EnablePlugin(v2::EnablePlugin {
            plugin_id,
            enabled: true,
        }),
        RequestKind::RemovePlugin => Body::RemovePlugin(v2::RemovePlugin {
            plugin_id,
            keep_files: false,
        }),
        RequestKind::FetchPluginLog => Body::FetchPluginLog(v2::FetchPluginLog { plugin_id }),
        RequestKind::ListPlugins => Body::ListPlugins(v2::ListPlugins::default()),
        other => panic!("{} is not about plugins", other.name()),
    }
}

/// Who a request is carried out for once the actor has the permissions of
/// the gate: the actor, or the owner alone. Then the actor is refused, with
/// `Administrator` as well.
pub fn who_may(f: &mut Fixture, body: &Body) -> Client {
    let owner_alone = matches!(
        RequestKind::of(body),
        RequestKind::InstallPlugin
            | RequestKind::InstallIncludedPlugin
            | RequestKind::ApprovePlugin
            | RequestKind::RemovePlugin
            | RequestKind::FetchPluginLog
    );
    if !owner_alone {
        return f.actor;
    }
    for held in [Permissions::MANAGE_SERVER, Permissions::ADMINISTRATOR] {
        f.set_permissions(f.granted, held);
        let before = f.h.durable().clone();
        let response = send(&mut f.h, f.actor, body.clone(), "because");
        assert_eq!(code(&response), StatusCode::PermissionDenied);
        let status = response.status.expect("a refusal has a status");
        assert_eq!(status.missing_permissions, 0, "no permission is enough");
        assert_eq!(f.h.durable(), &before);
    }
    f.owner
}
