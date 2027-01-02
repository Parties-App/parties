//! What stands on a page, in English.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;

use parties_plugin::MemberId;
use parties_plugin::client::build::Picture;
use parties_plugin::client::{Any, ClientPart};
use parties_plugin::testing::TestPage;
use parties_plugin::text::{ArgumentValue, Text};
use parties_plugin_api::{TextValue, Texts, fuzzing};

const SOURCE: &str = include_str!("../../../package/l10n/en.ftl");

static ENGLISH: LazyLock<(Texts, Vec<String>)> =
    LazyLock::new(|| fuzzing::texts(SOURCE.as_bytes()).expect("texts a client takes"));

/// What somebody is called.
pub fn called(member: MemberId) -> String {
    const NAMES: [&str; 12] = [
        "Nobody", "Ada", "Ben", "Cleo", "Dario", "Ella", "Frost", "Gil", "Hana", "Igor", "Juno",
        "Kim",
    ];
    let name = usize::try_from(member).ok().and_then(|at| NAMES.get(at));
    name.map_or_else(|| format!("Guest {member}"), |name| (*name).to_owned())
}

/// A text as the client writes it.
///
/// # Panics
///
/// When the package has no such message, or it lacks an argument.
pub fn say(text: &Text) -> String {
    let message = match text {
        Text::Plain(text) => return text.clone(),
        Text::Message(message) => message,
    };
    let arguments = message.arguments.iter().map(|argument| {
        let value = match &argument.value {
            ArgumentValue::Text(text) => TextValue::Text(Cow::Borrowed(text)),
            ArgumentValue::Number(number) => TextValue::Number(*number),
            ArgumentValue::Member(member) => TextValue::Written(called(*member).into()),
            ArgumentValue::Moment(_) => TextValue::Written("20:14".into()),
        };
        (argument.name.as_str(), value)
    });
    let arguments: Vec<_> = arguments.collect();
    let said = ENGLISH.0.say("en", &message.id, &arguments);
    let said = said.unwrap_or_else(|| panic!("no text {}", message.id));
    assert!(!said.contains('{'), "{}: {said}", message.id);
    said
}

/// One thing of a page, in the order of the page.
#[derive(Clone, Debug)]
pub struct Thing {
    pub key: String,
    /// What is seen of it: its text, or the label of a button.
    pub words: Option<String>,
    /// What is read of it: none where nothing is, and where the group it is in
    /// is read in its place.
    pub read: Option<String>,
    pub can_be_used: bool,
}

/// All of a page, with every text checked and every picture looked for.
pub fn things<C: ClientPart>(page: &TestPage<C>) -> Vec<Thing> {
    let nodes = page.nodes();
    let mut things = Vec::with_capacity(nodes.len());
    let mut open = vec![(0_usize, false)];
    while let Some((at, is_in_group)) = open.pop() {
        let Some(node) = nodes.get(at) else { continue };
        let name = node.name.as_ref().map(say);
        let (words, can_be_used) = words(&node.element);
        let label = words.clone().filter(|words| !words.is_empty());
        let own = match (&name, &node.element) {
            (Some(name), _) => Some(name.clone()).filter(|name| !name.is_empty()),
            (None, Any::Avatar(member)) => Some(called(*member)),
            (None, _) => label,
        };
        let holds = !node.children.is_empty();
        let is_group = holds && name.is_some();
        let is_read = can_be_used || (!is_in_group && (!holds || is_group));
        things.push(Thing {
            key: node.key.clone(),
            words,
            read: own.filter(|_| is_read),
            can_be_used,
        });
        let children = node.children.iter().rev();
        open.extend(children.map(|child| (*child as usize, is_in_group || is_group)));
    }
    things
}

fn words(element: &Any) -> (Option<String>, bool) {
    match element {
        Any::Text(label) => (Some(say(&label.text)), false),
        Any::Button(button) => {
            assert!(button.icon.as_deref().is_none_or(is_symbol));
            (Some(say(&button.label)), button.enabled)
        }
        Any::Slider(slider) => (Some(say(&slider.label)), slider.enabled),
        Any::Progress(progress) => (Some(say(&progress.label)), false),
        Any::Image(Picture::Packed(name)) => {
            assert!(PICTURES.contains(name), "no picture {name}");
            (None, false)
        }
        Any::Icon(name) => {
            assert!(is_symbol(name), "no symbol {name}");
            (None, false)
        }
        Any::Image(Picture::Given(_)) | Any::TextField(_) | Any::Toggle(_) | Any::Link(_) => {
            panic!("the page of the poker has none: {element:?}")
        }
        _ => (None, false),
    }
}

/// The symbols of the client this page uses (document 21, section 5.2).
fn is_symbol(name: &str) -> bool {
    ["plus", "close"].contains(&name)
}

/// The pictures of the package, by the names a page gives them.
static PICTURES: LazyLock<BTreeSet<String>> = LazyLock::new(|| {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("package/assets");
    let mut all = BTreeSet::new();
    for folder in ["", "cards/"] {
        let files = std::fs::read_dir(assets.join(folder)).expect("the pictures");
        let names = files.map(|file| file.expect("a file").file_name());
        all.extend(names.map(|name| format!("{folder}{}", name.to_string_lossy())));
    }
    all
});

/// What is read of a page, one thing after the other.
pub fn read_out<C: ClientPart>(page: &TestPage<C>) -> Vec<String> {
    things(page)
        .into_iter()
        .filter_map(|thing| thing.read)
        .collect()
}

/// The names of all texts of the package.
pub fn all_texts() -> &'static [String] {
    &ENGLISH.1
}
