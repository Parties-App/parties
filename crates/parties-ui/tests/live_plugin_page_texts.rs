//! The messages of a page as the client tells them: from the files of the
//! plugin, in the language of the user, with the names of the members and the
//! moments in the user's own time. One test: the zone is one for the process.

#![cfg(feature = "live")]

use std::{collections::HashMap, sync::Arc};

use parties_core::PluginFace;
use parties_plugin_api::{Face, Package};
use parties_proto::v2::{
    PluginArgument, PluginMessage, PluginMoment, PluginMomentPart, PluginText,
    plugin_argument::Value, plugin_text::Kind,
};
use parties_testkit::TestPlugin;
use parties_ui::{
    components::plugin_page::PageTexts,
    live::{project::PluginTexts, text::set_local_offset},
};

const ENGLISH: &str =
    "name = Music\nsummary = Plays music\nadded = Added by { $who } at { $when }\n";
const PORTUGUESE: &str =
    "name = Música\nsummary = Toca música\nadded = { $who } adicionou às { $when }\n";

fn face() -> Arc<PluginFace> {
    let package = TestPlugin::new("org.example.music", "1.0.0")
        .with_texts(ENGLISH)
        .with_file("l10n/pt.ftl", PORTUGUESE.into())
        .pack();
    let package = Package::read(&package).expect("a package");
    let part = &package.parts().face;
    let face = Face::read(part.bytes()).expect("a face");
    Arc::new(PluginFace::new(face, *part.sha512()))
}

fn argument(name: &str, value: Value) -> PluginArgument {
    PluginArgument {
        name: name.to_owned(),
        value: Some(value),
    }
}

/// `who` added a track half an hour after 1970 began.
fn added(who: u64) -> PluginText {
    let moment = PluginMoment {
        at_ms: 30 * 60_000,
        part: PluginMomentPart::Time.into(),
    };
    let message = PluginMessage {
        id: "added".to_owned(),
        arguments: vec![
            argument("who", Value::MemberId(who)),
            argument("when", Value::Moment(moment)),
        ],
    };
    PluginText {
        kind: Some(Kind::Message(message)),
    }
}

#[test]
fn a_message_is_told_in_the_language_the_names_and_the_time_of_the_user() {
    set_local_offset(Some(Arc::new(|_| 2 * 60 * 60)));
    let mut texts = PluginTexts {
        face: face(),
        language: "en".to_owned(),
        members: HashMap::from([(7, "Nora".to_owned())]),
    };
    let told = |texts: &PluginTexts, text: &PluginText| {
        let mut told = String::new();
        texts.tell(text, &mut told).map(|_| told)
    };
    assert_eq!(
        told(&texts, &added(7)).as_deref(),
        Some("Added by Nora at 02:30")
    );
    // Somebody whose name did not come yet.
    assert_eq!(
        told(&texts, &added(8)).as_deref(),
        Some("Added by  at 02:30")
    );
    texts.language = "pt-BR".to_owned();
    assert_eq!(
        told(&texts, &added(7)).as_deref(),
        Some("Nora adicionou às 02:30")
    );
    let unknown = PluginText {
        kind: Some(Kind::Message(PluginMessage {
            id: "no-such-message".to_owned(),
            arguments: Vec::new(),
        })),
    };
    assert_eq!(told(&texts, &unknown), None);
}
