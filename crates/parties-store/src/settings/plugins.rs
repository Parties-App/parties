//! What the user answered about the plugins of parties.

use parties_identity::PublicKey;

use super::access::{Access, Group};
use crate::limits::{MAX_PLUGIN_ID_CHARS, MAX_PUBLISHER_CHARS};
use crate::text::check_name;

/// How many answers are kept. For one more the oldest goes, and is asked for
/// again.
pub const MAX_TRUSTED_PLUGINS: usize = 128;

/// What the user answered about the plugins of parties. No page shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginSettings {
    /// The plugins whose pages may open, the oldest answer first: at most
    /// [`MAX_TRUSTED_PLUGINS`].
    trusted: Vec<TrustedPlugin>,
}

/// A plugin whose page the user opened after they were told who made it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrustedPlugin {
    /// The key of the party. Another party with the same plugin is asked about
    /// on its own, and so is one that took the address of this one.
    pub party: PublicKey,
    /// The id of the plugin.
    pub plugin: String,
    /// Who made it, as they called themselves. Another maker is asked about
    /// again.
    pub publisher: String,
}

impl PluginSettings {
    /// Whether the user said yes to this.
    #[must_use]
    pub fn trusts(&self, plugin: &TrustedPlugin) -> bool {
        self.trusted.contains(plugin)
    }

    /// The user said yes. What they said of the same plugin of another maker no
    /// longer holds.
    pub fn trust(&mut self, plugin: TrustedPlugin) {
        self.trusted
            .retain(|one| (one.party, &one.plugin) != (plugin.party, &plugin.plugin));
        self.trusted.push(plugin);
        let over = self.trusted.len().saturating_sub(MAX_TRUSTED_PLUGINS);
        self.trusted.drain(..over);
    }

    /// The answers, the oldest first.
    #[must_use]
    pub fn trusted(&self) -> &[TrustedPlugin] {
        &self.trusted
    }
}

/// A line for each: the key, the id and the maker with a space between them.
/// What does not fit is not kept.
fn to_text(trusted: &[TrustedPlugin]) -> Option<String> {
    let lines: Vec<String> = trusted
        .iter()
        .filter(|one| is_kept(one))
        .map(|one| format!("{} {} {}", one.party, one.plugin, one.publisher))
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// A line that is none of [`to_text`] is left out.
fn from_text(text: &str) -> Vec<TrustedPlugin> {
    let read = |line: &str| {
        let (party, rest) = line.split_once(' ')?;
        let (plugin, publisher) = rest.split_once(' ')?;
        let one = TrustedPlugin {
            party: party.parse().ok()?,
            plugin: plugin.to_owned(),
            publisher: publisher.to_owned(),
        };
        is_kept(&one).then_some(one)
    };
    let mut trusted: Vec<_> = text.lines().filter_map(read).collect();
    let over = trusted.len().saturating_sub(MAX_TRUSTED_PLUGINS);
    trusted.drain(..over);
    trusted
}

fn is_kept(one: &TrustedPlugin) -> bool {
    !one.plugin.contains(char::is_whitespace)
        && check_name("plugin", &one.plugin, MAX_PLUGIN_ID_CHARS).is_ok()
        && check_name("publisher", &one.publisher, MAX_PUBLISHER_CHARS).is_ok()
}

impl Group for PluginSettings {
    const PREFIX: &'static str = "plugins";

    fn fields(&mut self, access: &mut Access<'_>) {
        access.parsed(
            "trusted",
            &mut self.trusted,
            |trusted| to_text(trusted),
            |text| Some(from_text(text)),
        );
    }
}
