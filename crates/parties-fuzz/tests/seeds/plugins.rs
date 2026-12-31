//! A small plugin, its parts, single files of it, and archives that lie.

mod drawings;
mod pages;

use parties_plugin_api::Package;
use parties_plugin_api::fuzzing::{archive, component};
use parties_proto::prost::Message as _;
use parties_proto::v2;

use super::{Seeds, png, wav};

const MANIFEST: &str = r#"[plugin]
id = "org.example.dice"
version = "1.0.0"
api = "1.0"
name = "name"
summary = "summary"
publisher = "Example"
[activity]
channels = ["text", "voice"]
opens = "page"
[capabilities]
network = ["*.example.org", "tcp://192.0.2.1:80", "udp://[2001:db8::1]:*"]
chat-post = true
[limits]
memory-mb = 128
[[setting]]
key = "sides"
kind = "number"
label = "sides"
least = 2
most = 20
step = 1
default = 6
[[setting]]
key = "look"
kind = "choice"
label = "sides"
choices = [{ value = "a", label = "name" }, { value = "b", label = "name" }]
[[command]]
name = "roll"
summary = "summary"
"#;

const TEXTS: &str = "\
# Dice
name = Dice
summary = Rolls dice
sides = Sides
    .one = Side
rolled = { $count ->
    [one] { $member } rolled { \"\\u0031\" }
   *[other] { $member } rolled { $count } { sides.one }
}
";

/// Texts that name each other more often than one text may, and one that a
/// formatter without a budget goes through 121 times.
const DEEP_TEXTS: &str = "\
name = Dice
summary = Rolls dice
sides = Sides
e = { \"\" }
d = { e }{ e }{ e }{ e }{ e }{ e }{ e }{ e }{ e }{ e }{ e }
x = { d }{ d }{ d }{ d }{ d }{ d }{ d }{ d }{ d }{ d }{ d }
nested = { { x } }
twice = { nested }{ nested }{ nested }{ nested }
round = { round } { -term }
-term = { $a ->
    [1.0000000000000000000000] { round }
   *[one] { 1.0000000000000000000000 }
}
";

pub fn all() -> [(&'static str, Seeds); 4] {
    let whole = packed(&files());
    let package = Package::read(&whole).expect("a plugin");
    let parts = package.parts();
    let part = |part: &Option<parties_plugin_api::Part>| {
        part.as_ref()
            .map(|part| part.bytes().to_vec())
            .expect("a part")
    };
    let mut packages = vec![whole.clone()];
    packages.extend(lies(&whole));
    packages.push(with("plugin.toml", deep(78)));
    packages.push([b"plugin.toml\0", deep(20).as_slice()].concat());
    packages.push([b"l10n/en.ftl\0", DEEP_TEXTS.as_bytes()].concat());
    packages.extend(
        files()
            .iter()
            .map(|(name, contents)| [name.as_bytes(), &[0], contents].concat()),
    );
    let zeros = vec![0; 1 << 20];
    let mut parts = vec![
        parts.face.bytes().to_vec(),
        part(&parts.assets),
        part(&parts.code),
        whole,
    ];
    parts.extend(bombs(&archive(&[("assets/a.png", &zeros)])));
    parts.push(deep_face());
    let deep = Package::read(&with("l10n/en.ftl", DEEP_TEXTS.into())).expect("a plugin");
    parts.push(deep.parts().face.bytes().to_vec());
    [
        ("plugin_package", packages),
        ("plugin_part", parts),
        ("plugin_page", pages::all()),
        ("plugin_drawing", drawings::all()),
    ]
}

fn files() -> [(&'static str, Vec<u8>); 9] {
    // Of a picture only the header is looked at.
    let mut icon = png(256, 256);
    icon.truncate(33);
    let time = "parties:plugin/time@1.0.0";
    [
        ("plugin.toml", MANIFEST.into()),
        ("server.wasm", component(time, &["run"])),
        ("client.wasm", component(time, &["update", "page"])),
        ("icon.png", icon),
        (
            "assets/die.webp",
            b"RIFF\x16\0\0\0WEBPVP8X\x0A\0\0\0\0\0\0\0\x3F\0\0\x3F\0\0".to_vec(),
        ),
        ("assets/roll.wav", wav()),
        ("l10n/en.ftl", TEXTS.into()),
        ("l10n/ru.ftl", "name = Кости\n".into()),
        ("LICENSES.txt", b"MIT\n".to_vec()),
    ]
}

/// 78 brackets in each other, each behind a key with so many dots. The parser
/// of TOML limits both and not the two together, and would fill its stack.
fn deep(dots: usize) -> Vec<u8> {
    let open = format!("{{{}b=", "b.".repeat(dots)).repeat(78);
    format!("a={open}1{}", "}".repeat(78)).into()
}

/// The plugin with something else in one of its files.
fn with(name: &str, contents: Vec<u8>) -> Vec<u8> {
    let mut files = files().to_vec();
    let file = files.iter_mut().find(|(file, _)| *file == name);
    file.expect("a file of the plugin").1 = contents;
    packed(&files)
}

/// What a client fetches, with the same in its manifest.
fn deep_face() -> Vec<u8> {
    let of_a_face = |name: &str| name == "icon.png" || name.starts_with("l10n/");
    let mut files: Vec<_> = files().into_iter().collect();
    files.retain(|(name, _)| of_a_face(name));
    files.insert(0, ("face.toml", deep(78)));
    packed(&files)
}

fn packed(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, file)| (*name, &file[..]))
        .collect();
    archive(&files)
}

/// Archives that ask for more than they hold or give two answers.
fn lies(whole: &[u8]) -> Seeds {
    // The plugin with a bomb: 1 MiB of zeros where a picture may be.
    let zeros = vec![0; 1 << 20];
    let mut files = files().to_vec();
    files.push(("assets/a.png", zeros));
    let mut lies = bombs(&packed(&files));
    let twice = archive(&[("icon.png", b"a"), ("icon.png", b"b")]);
    let outside = archive(&[("../plugin.toml", b"a")]);
    // The directory alone names another file.
    let mut disagrees = whole.to_vec();
    let last = whole
        .windows(12)
        .rposition(|bytes| bytes == b"LICENSES.txt")
        .expect("its name");
    disagrees[last] = b'l';
    // A folder that is a file as well.
    let both = archive(&[("assets/a.png", b"a"), ("assets/a.png/b.png", b"b")]);
    lies.extend([twice, outside, disagrees, both]);
    lies
}

/// An archive with 1 MiB of zeros in it; the same, which says of them that
/// they are 1 KiB; and one that says they are 60 MiB.
fn bombs(archive: &[u8]) -> Seeds {
    let says = |said: u32| replaced(archive, &(1_u32 << 20).to_le_bytes(), &said.to_le_bytes());
    vec![archive.to_vec(), says(1024), says(60 << 20)]
}

fn replaced(bytes: &[u8], from: &[u8; 4], to: &[u8; 4]) -> Vec<u8> {
    let mut bytes = bytes.to_vec();
    while let Some(at) = bytes.windows(4).position(|window| window == from) {
        bytes[at..at + 4].copy_from_slice(to);
    }
    bytes
}

/// What a server says of plugins, beside what the strategy for frames has.
pub fn said() -> Seeds {
    [logs(), texts()].concat()
}

/// A command as a server takes it, and one with too much behind it.
pub fn sent() -> Seeds {
    let frames = [10, 1001].map(|len| {
        let command = v2::RunCommand {
            plugin_id: "org.example.dice".to_owned(),
            channel_id: 7,
            name: "roll".to_owned(),
            arguments: "x".repeat(len),
        };
        v2::ClientFrame {
            request_id: 1,
            reason: String::new(),
            body: Some(v2::client_frame::Body::RunCommand(command)),
        }
    });
    frames.map(|frame| frame.encode_to_vec()).to_vec()
}

/// The line of an activity and an answer to a command, each once as a reader
/// takes it and once with too long a text; the strategy for frames has only
/// the former.
fn texts() -> Seeds {
    let text = |len: usize| {
        let kind = v2::plugin_text::Kind::Plain("x".repeat(len));
        Some(v2::PluginText { kind: Some(kind) })
    };
    let line = |len: usize, end_ms: u64| {
        let updated = v2::ActivityUpdated {
            activity_id: 7,
            status: Some(v2::ActivityStatus {
                text: text(len),
                progress: Some(v2::PluginTimed {
                    start_ms: 1000,
                    end_ms,
                    paused_at_ms: Some(1500),
                }),
            }),
            party_time_ms: 1_700_000_000_000,
        };
        v2::server_frame::Kind::Event(v2::Event {
            seq: 1,
            body: Some(v2::event::Body::ActivityUpdated(updated)),
        })
    };
    // The last one ends before it began.
    let mut frames = vec![line(10, 2000), line(1001, 2000), line(10, 999)];
    for len in [10, 1001] {
        let answer = v2::RunCommandResult {
            outcome: v2::PluginCommandOutcome::Answered.into(),
            text: text(len),
        };
        frames.push(v2::server_frame::Kind::Response(v2::Response {
            request_id: 1,
            status: None,
            payload: Some(v2::response::Payload::RunCommand(answer)),
        }));
    }
    let frames = frames.into_iter();
    let frames = frames.map(|kind| v2::ServerFrame { kind: Some(kind) }.encode_to_vec());
    frames.collect()
}

/// Answers with the log of a plugin, which the strategy for frames has not: one
/// a reader takes, and one with a line that is too long.
fn logs() -> Seeds {
    let texts = ["a track is ready".to_owned(), "x".repeat(1025)];
    let frames = texts.map(|text| {
        let line = v2::PluginLogLine {
            at_ms: 1_700_000_000_000,
            source: v2::PluginLogSource::Output.into(),
            text,
        };
        let log = v2::FetchPluginLogResult { lines: vec![line] };
        let answer = v2::Response {
            request_id: 1,
            status: None,
            payload: Some(v2::response::Payload::FetchPluginLog(log)),
        };
        let kind = Some(v2::server_frame::Kind::Response(answer));
        v2::ServerFrame { kind }.encode_to_vec()
    });
    frames.into()
}
