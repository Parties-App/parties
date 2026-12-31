//! A plugin that breaks no rule, and what it is made of. A test changes one
//! thing in it.

mod component;
mod zip;

use std::collections::BTreeMap;
use std::sync::LazyLock;

use parties_plugin_api::{Package, PackageError};

pub use component::{RUN, UPDATE_AND_PAGE, WHOLE_CLIENT, component, wasi, whole_world};
pub use zip::{File, archive};

/// The manifest of docs/architecture/21-plugins.md, section 3.
pub const MANIFEST: &str = r#"[plugin]
id = "app.parties.music"
version = "1.0.0"
api = "1.0"
name = "plugin-name"
summary = "plugin-summary"
publisher = "Parties"
notice = "plugin-notice"

[activity]
channels = ["voice"]
per-channel = 1
opens = "page"

[capabilities]
network = ["api.soundcloud.com", "*.soundcloud.com", "*.sndcdn.com"]
voice-play = true

[limits]
memory-mb = 128
disk-mb = 64
processor-percent = 100
connections = 64

[[setting]]
key = "client-secret"
kind = "secret"
label = "setting-client-secret"
hint = "setting-client-secret-hint"
required = true

[[setting]]
key = "start"
kind = "choice"
label = "setting-start"
choices = [{ value = "queue", label = "start-queue" }, { value = "stopped", label = "start-stopped" }]
default = "queue"

[[command]]
name = "play"
summary = "command-play"
arguments = "command-play-arguments"
"#;

const ENGLISH: &str = "\
# What the owner reads before installing it
plugin-name = Music
plugin-summary = Plays music in a room
plugin-notice = The service has terms of its own
setting-client-secret = Secret of the application
setting-client-secret-hint = The service gives it to those who ask
setting-start = When somebody opens it
start-queue = Go on with the queue
start-stopped = Wait
command-play = Plays a track
command-play-arguments = link or words
queued = { $count ->
    [one] { $member } added a track
   *[other] { $member } added { $count } tracks
}
";

static SERVER: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let world = format!(
        "import wasi:http/client@0.3.0; import wasi:cli/stdout@0.2.6;
         import parties:plugin/audio@1.0.0; import parties:plugin/commands@1.0.0; {RUN}"
    );
    component(
        &world,
        &[&wasi("http@0.3.0", "client"), &wasi("cli@0.2.6", "stdout")],
    )
});
static CLIENT: LazyLock<Vec<u8>> = LazyLock::new(|| whole_world(WHOLE_CLIENT));

/// The files of a plugin.
#[derive(Clone)]
pub struct Plugin {
    pub files: BTreeMap<String, Vec<u8>>,
}

impl Plugin {
    /// One with something in every place of a package.
    pub fn music() -> Self {
        let files: [(&str, Vec<u8>); 10] = [
            ("plugin.toml", MANIFEST.into()),
            ("server.wasm", SERVER.clone()),
            ("client.wasm", CLIENT.clone()),
            ("icon.png", png(256, 256)),
            ("assets/cover.png", png(4096, 1)),
            ("assets/buttons/skip.webp", webp(64, 64)),
            ("assets/start.wav", wav(3 * 48_000)),
            ("l10n/en.ftl", ENGLISH.into()),
            ("l10n/pt-BR.ftl", "plugin-name = Música\n".into()),
            ("LICENSES.txt", "MIT, Copyright (c) 2026 Parties\n".into()),
        ];
        let files = files
            .into_iter()
            .map(|(name, contents)| (name.to_owned(), contents));
        Self {
            files: files.collect(),
        }
    }

    pub fn with(mut self, name: &str, contents: impl Into<Vec<u8>>) -> Self {
        self.files.insert(name.to_owned(), contents.into());
        self
    }

    pub fn without(mut self, name: &str) -> Self {
        self.files.remove(name).expect(name);
        self
    }

    /// The same with one place of the manifest written otherwise.
    pub fn manifest(self, from: &str, to: &str) -> Self {
        let manifest = replaced(MANIFEST, from, to);
        self.with("plugin.toml", manifest)
    }

    /// The same with one place of the English texts written otherwise.
    pub fn english(self, from: &str, to: &str) -> Self {
        self.with("l10n/en.ftl", replaced(ENGLISH, from, to))
    }

    /// Its files, each packed the way that is shorter.
    pub fn packed(&self) -> Vec<File> {
        self.files
            .iter()
            .map(|(name, contents)| File::deflated(name, contents))
            .collect()
    }

    pub fn archive(&self) -> Vec<u8> {
        archive(&self.packed())
    }

    pub fn read(&self) -> Result<Package, PackageError> {
        Package::read(&self.archive())
    }

    /// What is wrong with it.
    pub fn refused(&self) -> PackageError {
        self.read().expect_err("a plugin that breaks a rule")
    }
}

/// `text` with `from`, which is in it once, replaced.
pub fn replaced(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from}");
    text.replace(from, to)
}

/// The English texts without the name and the summary of the plugin.
pub fn english_without_names() -> String {
    let rest = replaced(ENGLISH, "plugin-name = Music\n", "");
    replaced(&rest, "plugin-summary = Plays music in a room\n", "")
}

/// A file of texts of this many bytes, each of its messages short.
pub fn long_texts(len: usize) -> String {
    let message = |index| format!("message-{index} = {}\n", "a".repeat(1000));
    let mut texts: String = (0..len / 1024).map(message).collect();
    texts.extend(core::iter::repeat_n('\n', len - texts.len()));
    texts
}

/// The header of a PNG, which is all that is looked at.
pub fn png(width: u32, height: u32) -> Vec<u8> {
    let mut file = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    file.extend_from_slice(&width.to_be_bytes());
    file.extend_from_slice(&height.to_be_bytes());
    file.extend_from_slice(&[8, 6, 0, 0, 0]);
    file
}

/// The header of a WebP in the extended format.
pub fn webp(width: u32, height: u32) -> Vec<u8> {
    let mut file = b"RIFF\x16\0\0\0WEBPVP8X\x0A\0\0\0\0\0\0\0".to_vec();
    file.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
    file.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
    file
}

/// Silence of so many samples.
pub fn wav(samples: u32) -> Vec<u8> {
    let mut file = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    file.extend_from_slice(&48_000_u32.to_le_bytes());
    file.extend_from_slice(&96_000_u32.to_le_bytes());
    file.extend_from_slice(&[2, 0, 16, 0]);
    file.extend_from_slice(b"data");
    file.extend_from_slice(&(samples * 2).to_le_bytes());
    file.resize(file.len() + samples as usize * 2, 0);
    file
}
