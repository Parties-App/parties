//! The face of a plugin: what the client shows of it without opening a page.

use core::fmt::{self, Write};

use parties_plugin_api::manifest::ChannelKind;
use parties_plugin_api::{Face, Spent, TextValue};
use parties_proto::bytes::Bytes;
use parties_proto::limits::{MAX_ACTIVITY_STATUS_CHARS, MAX_PLUGIN_ANSWER_CHARS};
use parties_proto::text::is_forbidden_in_names;
use parties_proto::v2::plugin_argument::Value;
use parties_proto::v2::plugin_text::Kind;
use parties_proto::v2::{PluginArgument, PluginMoment, PluginText};

/// The icon and the texts of a plugin that runs.
///
/// A text is asked for in a language, a tag such as `pt-BR`: it is in that
/// language, or in `pt`, or in English, whichever of them has it. Each call puts
/// it together anew, within the budget such a text has
/// ([`parties_plugin_api::Texts`]).
#[derive(Clone, PartialEq)]
pub struct PluginFace {
    face: Face,
    icon: Bytes,
    sha512: [u8; 64],
}

impl fmt::Debug for PluginFace {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "PluginFace({})", self.face.manifest.plugin.id)
    }
}

/// A command of a plugin, in the language it was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandText {
    /// The name, without the slash. It is the same in every language.
    pub name: String,
    /// What it does.
    pub summary: String,
    /// What may follow the name; `None` for a command alone.
    pub arguments: Option<String>,
}

impl PluginFace {
    /// The part `face` as the server names it: by its hash.
    #[must_use]
    pub fn new(mut face: Face, sha512: [u8; 64]) -> Self {
        let icon = Bytes::from(core::mem::take(&mut face.icon));
        Self { face, icon, sha512 }
    }

    /// The hash the server names it by.
    #[must_use]
    pub const fn sha512(&self) -> &[u8; 64] {
        &self.sha512
    }

    /// The icon, a PNG. Decoding it is the caller's.
    #[must_use]
    pub const fn icon(&self) -> &Bytes {
        &self.icon
    }

    /// How many bytes of memory it takes, but for its manifest.
    pub(crate) fn held_bytes(&self) -> usize {
        self.icon.len() + self.face.texts.held_bytes()
    }

    /// Who made it, as they call themselves.
    #[must_use]
    pub fn publisher(&self) -> &str {
        &self.face.manifest.plugin.publisher
    }

    /// Its name.
    #[must_use]
    pub fn name(&self, language: &str) -> String {
        self.named(language, &self.face.manifest.plugin.name)
    }

    /// What it does, in a line.
    #[must_use]
    pub fn summary(&self, language: &str) -> String {
        self.named(language, &self.face.manifest.plugin.summary)
    }

    /// What whoever sets it up has to know, in a line. Few have one.
    #[must_use]
    pub fn notice(&self, language: &str) -> Option<String> {
        let notice = self.face.manifest.plugin.notice.as_ref();
        notice.map(|key| self.named(language, key))
    }

    /// How many of its activities can run at a time in a voice channel; 0
    /// when it has none there.
    #[must_use]
    pub fn activities_in_voice(&self) -> usize {
        let rules = self.face.manifest.activity.as_ref();
        let in_voice = rules.filter(|rules| rules.channels.contains(&ChannelKind::Voice));
        in_voice.map_or(0, |rules| {
            usize::try_from(rules.per_channel).unwrap_or(usize::MAX)
        })
    }

    /// The commands it takes, in the order it names them.
    #[must_use]
    pub fn commands(&self, language: &str) -> Vec<CommandText> {
        let commands = self.face.manifest.commands.iter();
        let texts = commands.map(|command| CommandText {
            name: command.name.clone(),
            summary: self.named(language, &command.summary),
            arguments: (command.arguments.as_ref()).map(|key| self.named(language, key)),
        });
        texts.collect()
    }

    /// The line of an activity: one line of at most
    /// [`MAX_ACTIVITY_STATUS_CHARS`] characters, without those that draw nothing
    /// or turn the direction, for it stands beside words of the client.
    /// `member` says what to call a member, whether or not they are still there.
    /// The name is shown and chooses nothing: a member may be called like one of
    /// the choices of a selection.
    /// `moment` writes a moment of the time of the party as the client writes
    /// those of its messages: in its own language, in the time zone of its user.
    /// Nothing here knows that zone or guesses one.
    ///
    /// `None` for a message the plugin has in no language.
    #[must_use]
    pub fn line(
        &self,
        language: &str,
        text: &PluginText,
        member: impl Fn(u64) -> String,
        moment: impl Fn(&PluginMoment) -> String,
    ) -> Option<String> {
        let mut line = Cut::new(MAX_ACTIVITY_STATUS_CHARS, true);
        self.tell(language, text, member, moment, &mut line)?;
        Some(line.text)
    }

    /// What a plugin answers to a command: at most [`MAX_PLUGIN_ANSWER_CHARS`]
    /// characters, on as many lines as it likes. For the rest it is
    /// [`Self::line`].
    #[must_use]
    pub fn answer(
        &self,
        language: &str,
        text: &PluginText,
        member: impl Fn(u64) -> String,
        moment: impl Fn(&PluginMoment) -> String,
    ) -> Option<String> {
        let mut answer = Cut::new(MAX_PLUGIN_ANSWER_CHARS, false);
        self.tell(language, text, member, moment, &mut answer)?;
        Some(answer.text)
    }

    /// Writes a text of a page to `to`, as it is: whoever draws the page makes
    /// it readable and cuts it, with all others of the page. It ends where `to`
    /// returns an error. For the rest it is [`Self::line`].
    pub fn tell(
        &self,
        language: &str,
        text: &PluginText,
        member: impl Fn(u64) -> String,
        moment: impl Fn(&PluginMoment) -> String,
        to: &mut impl Write,
    ) -> Option<Spent> {
        match text.kind.as_ref()? {
            Kind::Plain(plain) => {
                let is_cut = to.write_str(plain).is_err();
                Some(Spent {
                    is_cut,
                    ..Spent::default()
                })
            }
            Kind::Message(message) => {
                let arguments = message.arguments.iter();
                let arguments = arguments.filter_map(|argument| value(argument, &member, &moment));
                let arguments: Vec<_> = arguments.collect();
                let texts = &self.face.texts;
                texts.write(language, &message.id, &arguments, to)
            }
        }
    }

    /// A text the manifest names. It is in English at least.
    fn named(&self, language: &str, key: &str) -> String {
        let mut text = Cut::new(usize::MAX, true);
        self.face.texts.write(language, key, &[], &mut text);
        text.text
    }
}

/// An argument as the texts take it. One of a kind this version does not know is
/// left out, and is shown as missing.
fn value<'a>(
    argument: &'a PluginArgument,
    member: &impl Fn(u64) -> String,
    moment: &impl Fn(&PluginMoment) -> String,
) -> Option<(&'a str, TextValue<'a>)> {
    let value = match argument.value.as_ref()? {
        Value::Text(text) => TextValue::Text(text.as_str().into()),
        Value::Number(number) => TextValue::Number(*number),
        Value::MemberId(id) => TextValue::Written(member(*id).into()),
        Value::Moment(at) => TextValue::Written(moment(at).into()),
    };
    Some((&argument.name, value))
}

/// A text that ends after so many characters, and with it the work of whoever
/// writes it.
struct Cut {
    text: String,
    left: usize,
    is_line: bool,
}

impl Cut {
    const fn new(most: usize, is_line: bool) -> Self {
        Self {
            text: String::new(),
            left: most,
            is_line,
        }
    }
}

impl Write for Cut {
    fn write_str(&mut self, more: &str) -> fmt::Result {
        for character in more.chars() {
            let character = match character {
                '\n' if self.is_line => ' ',
                '\n' => '\n',
                other if is_forbidden_in_names(other) => continue,
                other => other,
            };
            self.left = self.left.checked_sub(1).ok_or(fmt::Error)?;
            self.text.push(character);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
