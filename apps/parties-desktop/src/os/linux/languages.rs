//! The languages the user reads, as the environment of a Linux session has
//! them: in the variables of gettext, by its rules.
//!
//! The first of `LC_ALL`, `LC_MESSAGES` and `LANG` that is not empty is the
//! locale. `LANGUAGE` lists languages, best first, and goes before it, but
//! not where the locale is that of a program that speaks to nobody (`C` or
//! `POSIX`), or none: that asks for the texts as they are written, which are
//! English.

/// The languages the user asks for, as tags ("de-AT"), best first; none when
/// the environment `env` names none.
pub fn preferred_languages(env: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let is_set = |name| env(name).filter(|value| !value.is_empty());
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(is_set)
        .filter(|locale| tag(locale).is_some());
    let Some(locale) = locale else {
        return Vec::new();
    };
    is_set("LANGUAGE")
        .unwrap_or(locale)
        .split(':')
        .filter(|entry| !entry.is_empty())
        // What comes after the language the texts are written in is not
        // looked at.
        .map_while(tag)
        .collect()
}

/// The language and the region of a locale such as `uk_UA.UTF-8@latin`, as a
/// tag; `None` for `C` and `POSIX`. The character set says nothing about the
/// language, and the client has no language in two scripts, which is what
/// the word behind the `@` tells apart.
fn tag(locale: &str) -> Option<String> {
    let name = locale.split(['.', '@']).next().unwrap_or_default();
    (!matches!(name, "" | "C" | "POSIX")).then(|| name.replace('_', "-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The languages for `LANGUAGE`, `LC_ALL`, `LC_MESSAGES` and `LANG`.
    fn asked(set: [Option<&str>; 4]) -> Vec<String> {
        preferred_languages(|name| {
            let place = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
                .iter()
                .position(|it| *it == name)
                .unwrap_or_else(|| panic!("{name} was asked for"));
            set[place].map(str::to_owned)
        })
    }

    #[test]
    fn the_locale_is_the_first_variable_that_is_set() {
        let set = Some;
        let (none, empty) = (None, Some(""));
        for (variables, languages) in [
            ([none, none, none, set("uk_UA.UTF-8")], &["uk-UA"][..]),
            ([none, none, set("de_AT"), set("uk_UA")], &["de-AT"]),
            ([none, set("pt_BR.utf8"), set("de"), set("uk")], &["pt-BR"]),
            // An empty value is none.
            ([empty, empty, empty, set("fr_FR@euro")], &["fr-FR"]),
            ([none, none, none, set("uk_UA.UTF-8@latin")], &["uk-UA"][..]),
            ([none, none, none, none], &[]),
            ([empty, empty, empty, empty], &[]),
        ] {
            assert_eq!(asked(variables), languages, "{variables:?}");
        }
    }

    #[test]
    fn the_list_goes_before_the_locale_unless_that_is_none() {
        let list = Some("de_AT:de::uk_UA.UTF-8");
        for (variables, languages) in [
            (
                [list, None, None, Some("en_US.UTF-8")],
                &["de-AT", "de", "uk-UA"][..],
            ),
            ([list, Some("C"), None, Some("en_US.UTF-8")], &[]),
            ([list, None, Some("POSIX"), None], &[]),
            ([list, None, None, Some("C.UTF-8")], &[]),
            ([list, None, None, None], &[]),
            // The texts as they are written, and nothing after them.
            ([Some("fr:C:de"), None, None, Some("uk_UA")], &["fr"]),
            ([Some("C:de"), None, None, Some("uk_UA")], &[]),
        ] {
            assert_eq!(asked(variables), languages, "{variables:?}");
        }
    }
}
