//! Packages of plugins for tests: small ones that a server takes, and with a
//! line changed ones that it does not.
//!
//! Their components have the names a plugin has to have and no code behind
//! them: for a server that reads packages, not for one that runs them.

use parties_plugin_api::Package;
use parties_plugin_api::fuzzing::{archive, component};

const TEXTS: &str = "\
name = A plugin of the tests
summary = It does nothing
label = A setting
";

/// A plugin of a test.
#[derive(Clone, Debug)]
pub struct TestPlugin {
    id: String,
    version: String,
    /// The version of the interface it is made for.
    api: String,
    /// Who made it, as its manifest says.
    publisher: String,
    /// The line of its notice, if it has one.
    notice: String,
    capabilities: String,
    settings: String,
    files: Vec<(String, Vec<u8>)>,
}

impl TestPlugin {
    /// A plugin that asks for nothing and has no settings.
    #[must_use]
    pub fn new(id: &str, version: &str) -> Self {
        let server = component("parties:plugin/time@1.0.0", &["run"]);
        let files = [
            ("server.wasm", server),
            ("icon.png", icon()),
            ("l10n/en.ftl", TEXTS.into()),
            ("LICENSES.txt", b"None.\n".to_vec()),
        ];
        Self {
            id: id.to_owned(),
            version: version.to_owned(),
            api: "1.0".to_owned(),
            publisher: "The tests".to_owned(),
            notice: String::new(),
            capabilities: String::new(),
            settings: String::new(),
            files: files.map(|(name, file)| (name.to_owned(), file)).into(),
        }
    }

    /// Made for another version of the interface.
    #[must_use]
    pub fn for_api(mut self, version: &str) -> Self {
        version.clone_into(&mut self.api);
        self
    }

    /// Made by somebody else.
    #[must_use]
    pub fn made_by(mut self, publisher: &str) -> Self {
        publisher.clone_into(&mut self.publisher);
        self
    }

    /// The key of its notice.
    #[must_use]
    pub fn with_notice(mut self, key: &str) -> Self {
        self.notice = format!("notice = \"{key}\"\n");
        self
    }

    /// The lines under `[capabilities]` of its manifest.
    #[must_use]
    pub fn asking(mut self, capabilities: &str) -> Self {
        capabilities.clone_into(&mut self.capabilities);
        self
    }

    /// The settings of its manifest, each with its `[[setting]]`. The key
    /// `label` is a text a label may name.
    #[must_use]
    pub fn with_settings(mut self, settings: &str) -> Self {
        settings.clone_into(&mut self.settings);
        self
    }

    /// Other English texts, with all it names.
    #[must_use]
    pub fn with_texts(mut self, texts: &str) -> Self {
        let mut files = self.files.iter_mut();
        let english = files.find(|(name, _)| name == "l10n/en.ftl");
        english.expect("every package has them").1 = texts.into();
        self
    }

    /// Another server part than the one that does nothing.
    #[must_use]
    pub fn with_server(mut self, component: &[u8]) -> Self {
        let mut files = self.files.iter_mut();
        let server = files.find(|(name, _)| name == "server.wasm");
        component.clone_into(&mut server.expect("every package has one").1);
        self
    }

    /// A file more in the package, whatever it is.
    #[must_use]
    pub fn with_file(mut self, name: &str, contents: Vec<u8>) -> Self {
        self.files.push((name.to_owned(), contents));
        self
    }

    /// So many bytes more in its server part, and as many in a picture,
    /// none of which a package makes smaller.
    #[must_use]
    pub fn with_weight(mut self, len: usize) -> Self {
        // A section of a kind of its own, whose name has no letter.
        let section = [vec![0], noise(len, 0)].concat();
        let server = self
            .files
            .iter_mut()
            .find(|(name, _)| name == "server.wasm");
        if let Some((_, server)) = server {
            server.push(0);
            server.extend(leb128(section.len()));
            server.extend(section);
        }
        self.with_picture("noise.png", len, 0)
    }

    /// A picture that takes this many bytes more than its header, which no
    /// package makes smaller. Another seed makes another picture.
    #[must_use]
    pub fn with_picture(self, name: &str, len: usize, seed: u64) -> Self {
        let picture = [icon(), noise(len, seed)].concat();
        self.with_file(&format!("assets/{name}"), picture)
    }

    /// A client part that does nothing, and activities whose page it is: after
    /// the settings, which have none.
    #[must_use]
    pub fn with_client(self) -> Self {
        let client = component("parties:plugin/time@1.0.0", &["update", "page"]);
        self.with_page(client)
    }

    /// The same with this client part, one that does something.
    #[must_use]
    pub fn with_page(mut self, component: Vec<u8>) -> Self {
        let activity = "\n[activity]\nchannels = [\"text\"]\nopens = \"page\"\n";
        self.settings.push_str(activity);
        self.with_file("client.wasm", component)
    }

    /// The package.
    #[must_use]
    pub fn pack(&self) -> Vec<u8> {
        let manifest = self.manifest();
        let mut files = vec![("plugin.toml", manifest.as_bytes())];
        files.extend(self.files.iter().map(|(name, file)| (&name[..], &file[..])));
        archive(&files)
    }

    /// Its face, as a server hands it to the clients, and the SHA-512 of it.
    ///
    /// # Panics
    ///
    /// When it was made into something that is no plugin.
    #[must_use]
    pub fn face(&self) -> (Vec<u8>, [u8; 64]) {
        let package = Package::read(&self.pack()).expect("a package");
        let face = &package.parts().face;
        (face.bytes().to_vec(), *face.sha512())
    }

    fn manifest(&self) -> String {
        let Self {
            id,
            version,
            api,
            publisher,
            notice,
            capabilities,
            settings,
            ..
        } = self;
        format!(
            "[plugin]\nid = \"{id}\"\nversion = \"{version}\"\napi = \"{api}\"\nname = \"name\"\n\
             summary = \"summary\"\npublisher = \"{publisher}\"\n{notice}[capabilities]\n{capabilities}\n{settings}\n"
        )
    }
}

/// Bytes without a pattern, the same every time for a seed.
fn noise(len: usize, seed: u64) -> Vec<u8> {
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15 ^ (seed << 1);
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state.to_le_bytes()
    };
    (0..len.div_ceil(8)).flat_map(|_| next()).collect()
}

/// A length as WebAssembly writes one.
fn leb128(mut len: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    loop {
        let low = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            bytes.push(low);
            return bytes;
        }
        bytes.push(low | 0x80);
    }
}

/// The header of a picture, which is all a package is asked for.
fn icon() -> Vec<u8> {
    let side = 256_u32.to_be_bytes();
    [
        &b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"[..],
        &side,
        &side,
        &[8, 6, 0, 0, 0, 0, 0, 0, 0],
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_of_a_test_is_a_plugin() {
        let plugin = TestPlugin::new("org.example.dice", "1.2.3")
            .asking("chat-post = true")
            .with_settings("[[setting]]\nkey = \"token\"\nkind = \"secret\"\nlabel = \"label\"");
        let package = Package::read(&plugin.pack()).expect("a package");
        let about = &package.manifest().face.plugin;
        assert_eq!(about.id.as_str(), "org.example.dice");
        assert_eq!(about.version.to_string(), "1.2.3");
        assert_eq!(package.manifest().settings.len(), 1);
        let heavy = plugin.clone().with_weight(1 << 20).pack();
        assert!(heavy.len() > 2 << 20);
        Package::read(&heavy).expect("a package");
        let broken = plugin.with_file("setup.exe", Vec::new());
        assert!(Package::read(&broken.pack()).is_err());
    }
}
