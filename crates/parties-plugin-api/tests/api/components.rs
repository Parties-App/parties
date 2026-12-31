//! What the two components of a plugin may import and have to export.

use parties_plugin_api::limits::{
    MAX_COMPONENT_DEPTH, MAX_PART_FUNCTION_LEN, MAX_PART_FUNCTIONS, MAX_PART_MODULES,
};
use parties_plugin_api::manifest::Capability;
use parties_plugin_api::{ApiVersion, ComponentError, CostError, PackageError};

use crate::made::{Plugin, RUN, UPDATE_AND_PAGE, WHOLE_CLIENT, component, wasi, whole_world};

/// Every capability there is.
const EVERYTHING: &str =
    "voice-play = true\nvoice-listen = true\nchat-post = true\nchat-read = true";

fn server(world: &str, packages: &[&str]) -> Plugin {
    Plugin::music().with(
        "server.wasm",
        component(&format!("{world} {RUN}"), packages),
    )
}

fn client(world: &str, packages: &[&str]) -> Plugin {
    let world = format!("{world} {UPDATE_AND_PAGE}");
    Plugin::music().with("client.wasm", component(&world, packages))
}

/// What is wrong with a component, and which file it is.
fn fault(plugin: &Plugin) -> (&'static str, ComponentError) {
    match plugin.refused() {
        PackageError::Component { file, error } => (file, error),
        other => panic!("{other}"),
    }
}

fn import(name: &str) -> ComponentError {
    ComponentError::Import(name.to_owned())
}

#[test]
fn both_worlds_of_the_interface_are_allowed_whole() {
    let plugin = Plugin::music()
        .manifest("voice-play = true", EVERYTHING)
        .with("server.wasm", whole_world("server-part"))
        .with("client.wasm", whole_world(WHOLE_CLIENT));
    plugin.read().expect("everything the interface has");
}

#[test]
fn the_interface_has_the_version_this_crate_knows() {
    let types = include_str!("../../wit/types.wit");
    let line = format!("package parties:plugin@{}.0;", ApiVersion::CURRENT);
    assert!(types.contains(&line), "{line}");
}

#[test]
fn a_client_part_is_given_its_own_interface_and_nothing_else() {
    let cli = wasi("cli@0.2.6", "environment");
    let name = "wasi:cli/environment@0.2.6";
    let plugin = client(&format!("import {name};"), &[&cli]);
    assert_eq!(fault(&plugin), ("client.wasm", import(name)));

    let plugin = client("import parties:plugin/party@1.0.0;", &[]);
    assert_eq!(
        fault(&plugin),
        ("client.wasm", import("parties:plugin/party@1.0.0"))
    );

    // One of another maker, a function of its own, and one without a version.
    let other = "package other:plugin@1.0.0;\ninterface ui { go: func(); }";
    let plugin = client("import other:plugin/ui@1.0.0;", &[other]);
    assert_eq!(
        fault(&plugin),
        ("client.wasm", import("other:plugin/ui@1.0.0"))
    );
    assert_eq!(
        fault(&client("import go: func();", &[])),
        ("client.wasm", import("go"))
    );
    let bare = "package wasi:cli;\ninterface environment { go: func(); }";
    let plugin = client("import wasi:cli/environment;", &[bare]);
    assert_eq!(
        fault(&plugin),
        ("client.wasm", import("wasi:cli/environment"))
    );
}

#[test]
fn a_server_part_needs_the_capability_of_what_it_imports() {
    for (interface, capability, asked) in [
        ("audio", Capability::VoicePlay, "voice-play = true"),
        ("voice", Capability::VoiceListen, "voice-listen = true"),
        ("chat", Capability::ChatPost, "chat-post = true"),
    ] {
        let name = format!("parties:plugin/{interface}@1.0.0");
        let plugin = server(&format!("import {name};"), &[]);
        let without = plugin.clone().manifest("voice-play = true", "");
        let error = ComponentError::Capability {
            import: name,
            capability,
        };
        assert_eq!(fault(&without), ("server.wasm", error));
        plugin
            .manifest("voice-play = true", asked)
            .read()
            .expect(asked);
    }
    let name = "parties:plugin/commands@1.0.0";
    let plugin = server(&format!("import {name};"), &[]);
    plugin.read().expect("a command");
    let from = "[[command]]\nname = \"play\"\nsummary = \"command-play\"\narguments = \"command-play-arguments\"\n";
    let error = ComponentError::Capability {
        import: name.to_owned(),
        capability: Capability::Commands,
    };
    assert_eq!(fault(&plugin.manifest(from, "")), ("server.wasm", error));
}

#[test]
fn a_server_part_is_given_wasi_as_far_as_the_document_says() {
    for package in ["cli", "clocks", "filesystem", "http", "random", "sockets"] {
        for version in ["0.2.0", "0.2.9", "0.3.0", "0.3.1"] {
            let named = format!("{package}@{version}");
            let world = format!("import wasi:{package}/it@{version};");
            server(&world, &[&wasi(&named, "it")]).read().expect(&named);
        }
    }
    server("import wasi:io/it@0.2.0;", &[&wasi("io@0.2.0", "it")])
        .read()
        .expect("io");
    let version = |name: &str| ComponentError::Version(name.to_owned());
    for (package, name, error) in [
        ("io@0.3.0", "wasi:io/it@0.3.0", import("wasi:io/it@0.3.0")),
        ("nn@0.2.0", "wasi:nn/it@0.2.0", import("wasi:nn/it@0.2.0")),
        (
            "cli@0.4.0",
            "wasi:cli/it@0.4.0",
            version("wasi:cli/it@0.4.0"),
        ),
        (
            "cli@1.2.0",
            "wasi:cli/it@1.2.0",
            version("wasi:cli/it@1.2.0"),
        ),
        (
            "cli@0.3.0-rc",
            "wasi:cli/it@0.3.0-rc",
            version("wasi:cli/it@0.3.0-rc"),
        ),
    ] {
        let plugin = server(&format!("import {name};"), &[&wasi(package, "it")]);
        assert_eq!(fault(&plugin), ("server.wasm", error));
    }
}

#[test]
fn a_server_part_is_not_given_the_page() {
    let plugin = server("import parties:plugin/client@1.0.0;", &[]);
    assert_eq!(
        fault(&plugin),
        ("server.wasm", import("parties:plugin/client@1.0.0"))
    );
}

/// The bytes of a component with a version replaced by one of the same length.
fn of_version(component: &[u8], version: &str) -> Vec<u8> {
    let text: String = component.iter().map(|byte| char::from(*byte)).collect();
    text.replace("@1.0.0", version)
        .chars()
        .map(|c| c as u8)
        .collect()
}

#[test]
fn an_interface_of_an_unknown_version_is_refused() {
    let made = component(&format!("import parties:plugin/time@1.0.0; {RUN}"), &[]);
    let plugin = |version| Plugin::music().with("server.wasm", of_version(&made, version));
    // The last number changes nothing a plugin could notice.
    plugin("@1.0.7").read().expect("a corrected version");
    for version in ["@1.1.0", "@2.0.0", "@0.9.0"] {
        let (file, error) = fault(&plugin(version));
        assert_eq!(file, "server.wasm");
        let ComponentError::Version(name) = error else {
            panic!("{error}")
        };
        assert!(name.ends_with(version), "{name}");
    }
}

#[test]
fn a_component_has_the_functions_its_side_is_called_by() {
    let time = "import parties:plugin/time@1.0.0;";
    for (file, world, missing) in [
        ("server.wasm", time.to_owned(), "run"),
        (
            "server.wasm",
            "export run: interface { go: func(); }".to_owned(),
            "run",
        ),
        ("client.wasm", "export page: func();".to_owned(), "update"),
        (
            "client.wasm",
            "export update: func() -> bool;".to_owned(),
            "page",
        ),
    ] {
        let plugin = Plugin::music().with(file, component(&world, &[]));
        assert_eq!(fault(&plugin), (file, ComponentError::Export(missing)));
    }
}

#[test]
fn what_is_no_component_is_refused() {
    let module = b"\0asm\x01\0\0\0".to_vec();
    for file in ["server.wasm", "client.wasm"] {
        let plugin = |contents: Vec<u8>| Plugin::music().with(file, contents);
        assert_eq!(
            fault(&plugin(module.clone())),
            (file, ComponentError::NotAComponent)
        );
        let whole = Plugin::music().files[file].clone();
        for broken in [
            Vec::new(),
            b"MZ".to_vec(),
            whole[..whole.len() - 1].to_vec(),
        ] {
            let (_, error) = fault(&plugin(broken));
            assert!(matches!(error, ComponentError::Broken(_)), "{error}");
        }
    }
}

/// A number as WebAssembly writes it.
fn leb(mut value: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    while value >= 0x80 {
        bytes.push(value as u8 | 0x80);
        value >>= 7;
    }
    bytes.push(value as u8);
    bytes
}

/// A section of a module or a component.
fn section(id: u8, contents: &[u8]) -> Vec<u8> {
    [&[id][..], &leb(contents.len()), contents].concat()
}

/// A client part with another module in it, of so many functions with bodies
/// of so many bytes.
fn with_functions(count: usize, len: usize) -> Plugin {
    let body = [&[0][..], &vec![1; len - 2], &[0x0B]].concat();
    let code = [leb(count), [leb(len), body].concat().repeat(count)].concat();
    let kinds = [leb(count), vec![0; count]].concat();
    let module = [
        b"\0asm\x01\0\0\0".to_vec(),
        section(1, &[1, 0x60, 0, 0]),
        section(3, &kinds),
        section(10, &code),
    ]
    .concat();
    let made = component(UPDATE_AND_PAGE, &[]);
    Plugin::music().with("client.wasm", [made, section(1, &module)].concat())
}

#[test]
fn a_client_part_is_small_enough_to_be_compiled() {
    with_functions(1, MAX_PART_FUNCTION_LEN)
        .read()
        .expect("the largest function");
    let costs = |error| ("client.wasm", ComponentError::Cost(error));
    let large = MAX_PART_FUNCTION_LEN + 1;
    assert_eq!(
        fault(&with_functions(1, large)),
        costs(CostError::FunctionLen(large))
    );
    // The component around them has a few of its own.
    let most = MAX_PART_FUNCTIONS;
    with_functions(most - 100, 2)
        .read()
        .expect("nearly as many functions as allowed");
    assert_eq!(fault(&with_functions(most, 2)), costs(CostError::Functions));
}

/// How many modules and components lie in a component itself.
fn inside(component: &[u8]) -> usize {
    let mut rest = &component[8..];
    let mut inside = 0;
    while let Some((id, behind)) = rest.split_first() {
        inside += usize::from(matches!(id, 1 | 4));
        let digits = behind.iter().take_while(|byte| **byte >= 0x80).count() + 1;
        let len = behind[..digits]
            .iter()
            .rfold(0, |len, byte| len << 7 | usize::from(byte & 0x7F));
        rest = &behind[digits + len..];
    }
    inside
}

const MODULE: &[u8] = b"\0asm\x01\0\0\0";
const COMPONENT: &[u8] = b"\0asm\x0d\0\x01\0";

/// So many components in each other.
fn nested(depth: usize) -> Vec<u8> {
    (1..depth).fold(COMPONENT.to_vec(), |inner, _| {
        [COMPONENT, &section(4, &inner)].concat()
    })
}

#[test]
fn a_client_part_has_few_modules() {
    let made = component(UPDATE_AND_PAGE, &[]);
    let own = inside(&made);
    let with = |more: usize| {
        let modules = section(1, MODULE).repeat(more);
        Plugin::music().with("client.wasm", [made.clone(), modules].concat())
    };
    let most = MAX_PART_MODULES - own;
    with(most).read().expect("as many as allowed");
    let error = fault(&with(most + 1));
    let costs = ComponentError::Cost(CostError::Modules);
    assert_eq!(error, ("client.wasm", costs));
}

#[test]
fn a_client_part_is_weighed_like_a_server_part() {
    // Components with code in them, which only the common sieve refuses.
    let made = component(UPDATE_AND_PAGE, &[]);
    let inner = section(4, &[COMPONENT, &section(1, MODULE)].concat());
    let plugin = Plugin::music().with("client.wasm", [made, inner].concat());
    let costs = ComponentError::Cost(CostError::Composed);
    assert_eq!(fault(&plugin), ("client.wasm", costs));
}

#[test]
fn components_do_not_lie_too_deep() {
    let made = component(RUN, &[]);
    let with = |depth: usize| {
        let component = [made.clone(), section(4, &nested(depth))].concat();
        Plugin::music().with("server.wasm", component)
    };
    let error = fault(&with(MAX_COMPONENT_DEPTH + 1));
    assert_eq!(error, ("server.wasm", ComponentError::TooDeep));
    // A server part may only have one that names an interface.
    with(1).read().expect("one inside");
    let composed = ComponentError::Cost(CostError::Composed);
    assert_eq!(fault(&with(2)), ("server.wasm", composed));
}
