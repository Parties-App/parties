//! A package that is taken can be listed, approved and set up: nothing of what
//! it may say is refused at one of those later.

use parties_perm::Timestamp;
use parties_proto::plugins::{ListedPlugin, check_approve, listed, page};
use parties_testkit::TestPlugin;
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;
use proptest::strategy::ValueTree as _;
use proptest::test_runner::TestRunner;
use sha2::{Digest, Sha512};

use super::*;

/// What a server that installed this package says of it, checked as a client
/// checks it. `None` when it is no package.
fn told(plugin: &TestPlugin) -> Option<(PluginFacts, ListedPlugin)> {
    let bytes = plugin.pack();
    let package = Package::read(&bytes).ok()?;
    let facts = PluginFacts::of(&package, Sha512::digest(&bytes).into());
    let installed = InstalledPlugin {
        number: PluginNumber(1),
        id: facts.id.clone(),
        version: facts.version.clone(),
        sha512: facts.sha512,
        enabled: true,
        off_because: None,
        approved: BTreeSet::new(),
        was_approved: false,
        channels: BTreeSet::new(),
        settings: BTreeMap::new(),
    };
    let viewer = Viewer {
        language: "pt-BR",
        sees: |_| true,
        now: Timestamp(0),
    };
    let sent = installed.listed(PackageState::Read(&facts), None, None, &viewer);
    let read = listed(page(vec![sent.clone()])).expect("a list").plugins;
    assert_eq!(
        read,
        std::slice::from_ref(&sent),
        "a client reads all of it"
    );
    assert_eq!(check_approve(&sent.approval()), Ok(()));
    for setting in &facts.settings {
        if let Some(value) = setting.kind.default_value() {
            let kept = setting.kind.read(&value);
            assert_eq!(kept.as_ref(), Ok(&value), "{setting:?}");
            assert!(facts.still_holds(&setting.key, &SettingValue::Plain(value)));
        }
    }
    Some((facts, sent))
}

/// What whoever sets it up has to know comes in their language where the plugin
/// has it, and what it does not say is empty.
#[test]
fn a_notice_and_the_hints_of_settings_are_told() {
    let setting = |key: &str, hint: &str| {
        format!("[[setting]]\nkey = \"{key}\"\nkind = \"toggle\"\nlabel = \"label\"\n{hint}\n")
    };
    let settings = [setting("a", "hint = \"where\""), setting("b", "")].concat();
    let texts = "name = Music\nsummary = Plays\nlabel = A setting\n\
                 terms = The service has terms\nwhere = On its page\n";
    let plugin = TestPlugin::new("org.example.music", "1.0.0")
        .with_settings(&settings)
        .with_texts(texts)
        .with_file(
            "l10n/pt.ftl",
            b"terms = Os termos\nwhere = Na pagina\n".to_vec(),
        );
    let (_, without) = told(&plugin).expect("a package");
    assert_eq!(without.info.notice, "");
    let (_, sent) = told(&plugin.with_notice("terms")).expect("a package");
    assert_eq!(sent.info.notice, "Os termos");
    let hints: Vec<_> = sent.settings.iter().map(|setting| &setting.hint).collect();
    assert_eq!(hints, ["Na pagina", ""]);
    assert_eq!(sent.settings[0].label, "A setting");
}

/// Everything as long and as often as the manifest lets it be.
#[test]
fn the_largest_manifest_is_listed_and_approved() {
    let label = "a".repeat(63);
    let long = [label.as_str(); 4].join(".");
    let network: Vec<_> = (10..42)
        .map(|port| format!("tcp://{}:655{}", &long[..253], port - 7))
        .collect();
    let id = format!("org.{label}")[..64].to_owned();
    let version = format!("1.0.0-{}", "a".repeat(58));
    let settings: String = (0..32)
        .map(|n| {
            let key = format!("{n:0>32}");
            // Three bytes a letter: what still fits the manifest.
            let default = "\u{20ac}".repeat(if n < 10 { 1024 } else { 1 });
            format!(
                "[[setting]]\nkey = \"{key}\"\nkind = \"text\"\nlabel = \"label\"\nhint = \"most\"\ndefault = \"{default}\"\n"
            )
        })
        .collect();
    // Four bytes a letter, the most a line of a plugin may have.
    let most = "\u{1f0a1}".repeat(200);
    let plugin = TestPlugin::new(&id, &version)
        .asking(&format!(
            "network = {network:?}\nvoice-play = true\nvoice-listen = true\nchat-post = true\nchat-read = true"
        ))
        .with_settings(&settings)
        .with_notice("most")
        .with_texts(&format!(
            "name = Music\nsummary = Plays\nlabel = A setting\nmost = {most}\n"
        ));
    let (facts, sent) = told(&plugin).expect("a package");
    assert_eq!(facts.asked().len(), 36);
    assert_eq!(sent.info.abilities.len(), 36);
    assert_eq!(sent.settings.len(), 32);
}

/// Places that are often the same but for how they are written.
fn place() -> impl Strategy<Value = String> {
    let name = || select(vec!["*", "a.example", "A.Example.", "*.a.example"]);
    let address = select(vec!["192.0.2.1", "[2001:db8::1]", "[2001:DB8:0::1]"]);
    let host = prop_oneof![name(), address];
    let port = select(vec!["1", "01", "*", "65535"]);
    let socket = (select(vec!["tcp", "udp"]), host, port)
        .prop_map(|(scheme, host, port)| format!("{scheme}://{host}:{port}"));
    prop_oneof![name().prop_map(str::to_owned), socket]
}

/// A number as TOML writes one.
fn number() -> impl Strategy<Value = f64> {
    let named = select(vec![
        0.0,
        -0.0,
        0.1,
        0.3,
        1.0,
        5e-324,
        1e7,
        f64::MAX,
        f64::MIN,
    ]);
    prop_oneof![
        named,
        any::<f64>().prop_filter("a number", |n| n.is_finite())
    ]
}

/// The lines of a setting behind its key and label.
fn kind() -> impl Strategy<Value = String> {
    let text = ("[\u{958}\u{df}a \u{308}\u{1f3b5}]{0,6}", 1_u32..8)
        .prop_map(|(default, most)| format!("\"text\"\ndefault = \"{default}\"\nmost = {most}"));
    let range = (number(), number(), number(), 0_u32..5).prop_map(|(a, b, step, steps)| {
        let (least, step) = (a.min(b), step.abs());
        let default = least + step * f64::from(steps);
        let most = a.max(b);
        format!(
            "\"number\"\nleast = {least:?}\nmost = {most:?}\nstep = {step:?}\ndefault = {default:?}"
        )
    });
    let choice = "[a-z0-9-]{1,33}".prop_map(|value| {
        let choice = |value: &str| format!("{{ value = \"{value}\", label = \"label\" }}");
        let choices = [choice(&value), choice("other")].join(", ");
        format!("\"choice\"\nchoices = [{choices}]\ndefault = \"{value}\"")
    });
    let others = select(vec![
        "\"secret\"\nmost = 1",
        "\"toggle\"\ndefault = false",
        "\"roles\"",
    ]);
    prop_oneof![text, range, choice, others.prop_map(str::to_owned)]
}

/// Makes `tries` packages, the same ones each time, and says how many of them
/// were packages at all.
fn taken<S: Strategy>(tries: usize, made: S, plugin: impl Fn(S::Value) -> TestPlugin) -> usize {
    let mut runner = TestRunner::deterministic();
    let packages = (0..tries).filter(|_| {
        let tree = made.new_tree(&mut runner).expect("a value");
        told(&plugin(tree.current())).is_some()
    });
    packages.count()
}

/// A package is refused as a whole or is good for everything after. The
/// places are few, so that they often repeat.
#[test]
fn a_package_that_is_taken_is_good_for_all_that_comes_after() {
    let taken_places = taken(1500, vec(place(), 0..5), |places| {
        TestPlugin::new("org.example.any", "1.0.0").asking(&format!("network = {places:?}"))
    });
    let settings = vec(("[a-c-]{1,2}", kind()), 1..3);
    let taken_settings = taken(1500, settings, |settings| {
        let settings: String = settings
            .iter()
            .map(|(key, kind)| {
                format!("[[setting]]\nkey = \"{key}\"\nlabel = \"label\"\nkind = {kind}\n")
            })
            .collect();
        TestPlugin::new("org.example.any", "1.0.0").with_settings(&settings)
    });
    for taken in [taken_places, taken_settings] {
        assert!((150..1500).contains(&taken), "{taken} of 1500");
    }
}
