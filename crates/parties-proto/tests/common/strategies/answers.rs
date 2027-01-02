//! Strategies for the answers to requests.

use parties_proto::v2::{
    MessageResult, PluginSettingRefusal, PublishTrackResult, Response, RoleResult, Status, response,
};
use proptest::option;
use proptest::prelude::*;

use super::{
    bulk_page, enumeration, former_members, mask, message, plugin_result, role, text, track,
};

fn status() -> BoxedStrategy<Status> {
    let refusal = (text(32), enumeration());
    let refusal = refusal.prop_map(|(key, fault)| PluginSettingRefusal { key, fault });
    (
        (enumeration(), text(60), any::<u32>(), mask(), enumeration()),
        (option::of(refusal), enumeration(), enumeration()),
    )
        .prop_map(
            |(
                (code, message, retry_after_ms, missing_permissions, rule),
                (plugin_setting, plugin_package, plugin_conflict),
            )| Status {
                code,
                message,
                retry_after_ms,
                missing_permissions,
                rule,
                plugin_setting,
                plugin_package,
                plugin_conflict,
            },
        )
        .boxed()
}

/// An answer of any area.
pub fn response() -> BoxedStrategy<Response> {
    let payload = prop_oneof![
        option::of(track())
            .prop_map(|track| { response::Payload::PublishTrack(PublishTrackResult { track }) }),
        option::of(role()).prop_map(|role| response::Payload::UpdateRole(RoleResult { role })),
        (option::of(message()), former_members()).prop_map(|(message, former_members)| {
            response::Payload::SendMessage(MessageResult {
                message,
                former_members,
            })
        }),
        plugin_result(),
        bulk_page(),
    ];
    (any::<u32>(), option::of(status()), option::of(payload))
        .prop_map(|(request_id, status, payload)| Response {
            request_id,
            status,
            payload,
        })
        .boxed()
}
