//! The texts a manifest names, in every language of the plugin: what the list
//! of the plugins and the question before an installation show.

use std::collections::BTreeMap;

/// The language every plugin has.
pub(crate) const ENGLISH: &str = "en";

/// The languages a text is looked for in, for somebody with this one (a tag
/// such as `pt-BR`): theirs, then `pt`, then English. A tag no plugin has,
/// because it is empty or damaged, leaves English.
pub(crate) fn languages_for(language: &str) -> [&str; 3] {
    let short = language.split('-').next().unwrap_or_default();
    [language, short, ENGLISH]
}

/// The texts behind the keys of a manifest.
///
/// A manifest names a thousand at most and a plugin has 64 languages, so what
/// is kept for each text beside its letters is four bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamedTexts {
    /// In their order, each once.
    keys: Vec<String>,
    languages: BTreeMap<String, Said>,
}

/// What one language says.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Said {
    /// The texts one behind the other, in the order of the keys.
    texts: String,
    /// Where each ends. An empty one is missing in this language: a text the
    /// manifest names is never empty.
    ends: Vec<u32>,
}

impl NamedTexts {
    /// For the texts behind these keys.
    pub(crate) fn new<'a>(keys: impl IntoIterator<Item = &'a str>) -> Self {
        let mut keys: Vec<_> = keys.into_iter().map(str::to_owned).collect();
        keys.sort_unstable();
        keys.dedup();
        Self {
            keys,
            languages: BTreeMap::new(),
        }
    }

    /// Takes in what a language says. Its file has 256 KiB at most.
    pub(crate) fn insert(&mut self, language: &str, said: &BTreeMap<String, String>) {
        let mut texts = String::new();
        let mut ends = Vec::with_capacity(self.keys.len());
        for key in &self.keys {
            texts.push_str(said.get(key).map_or("", String::as_str));
            ends.push(texts.len() as u32);
        }
        texts.shrink_to_fit();
        self.languages
            .insert(language.to_owned(), Said { texts, ends });
    }

    /// The text behind a key for somebody with this language: in it, or in `pt`
    /// for `pt-BR`, or in English, as [`Texts`](crate::Texts) does it. `None`
    /// for a key the manifest does not name.
    #[must_use]
    pub fn say(&self, language: &str, key: &str) -> Option<&str> {
        let key = self.keys.binary_search_by(|one| one.as_str().cmp(key));
        let key = key.ok()?;
        let texts = languages_for(language)
            .into_iter()
            .filter_map(|tag| self.languages.get(tag)?.text(key));
        texts.into_iter().find(|text| !text.is_empty())
    }
}

impl Said {
    fn text(&self, key: usize) -> Option<&str> {
        let start = key.checked_sub(1).map_or(0, |before| self.ends[before]);
        self.texts
            .get(start as usize..*self.ends.get(key)? as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A thousand short texts in every language there may be: what is kept
    /// beside the letters does not grow with the number of texts by more than
    /// four bytes for each.
    #[test]
    fn many_short_texts_take_little_memory() {
        let keys: Vec<_> = (0..1000).map(|n| format!("k{n}")).collect();
        let said: BTreeMap<_, _> = keys.iter().map(|key| (key.clone(), "a".into())).collect();
        let mut texts = NamedTexts::new(keys.iter().map(String::as_str));
        for language in 0..64 {
            texts.insert(&format!("l{language}"), &said);
        }
        assert_eq!(texts.say("l63", "k999"), Some("a"));
        let held = texts.languages.values();
        let held: usize = held
            .map(|one| one.texts.capacity() + size_of_val(&one.ends[..]))
            .sum();
        assert!(held <= 64 * 1000 * (1 + 4), "{held}");
    }

    #[test]
    fn a_language_is_looked_for_before_the_one_it_is_of() {
        assert_eq!(languages_for("pt-BR"), ["pt-BR", "pt", "en"]);
        assert_eq!(languages_for(""), ["", "", "en"]);
    }
}
