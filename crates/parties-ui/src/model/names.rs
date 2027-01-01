//! Names as they are typed: how people are found by them, and how the party
//! keeps them.

use std::borrow::Cow;

use parties_proto::text::role_name;

/// Whether `name` is found by what was typed into a search for people:
/// the name holds the text, whatever the case of either. Letters with a
/// mark are not folded: "e" does not find "é". `typed` is in lower case
/// already ([`str::to_lowercase`]); an empty text finds everybody.
///
/// The member list and the mention picker of the composer search with the
/// same rule.
pub fn name_matches(name: &str, typed: &str) -> bool {
    typed.is_empty() || name.to_lowercase().contains(typed)
}

/// Puts the best matches of a mention first: names that start with what
/// was typed before names that only hold it, then by name. `typed` is in
/// lower case.
pub fn mention_order(name: &str, typed: &str) -> (bool, String) {
    let lower = name.to_lowercase();
    (!lower.starts_with(typed), lower)
}

/// The name of a role as the party would keep it. One that it would refuse
/// stays as it was typed.
pub fn role_name_kept(typed: &str) -> Cow<'_, str> {
    role_name(typed).unwrap_or(Cow::Borrowed(typed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_is_called_what_the_party_keeps() {
        assert_eq!(role_name_kept(" Night watch "), "Night watch");
        assert_eq!(role_name_kept("Cafe\u{301}"), "Caf\u{e9}");
        // Refused: nothing is put back and nothing is cut.
        let long = format!(" {} ", "a".repeat(65));
        for refused in ["", "  ", "two\nlines", &long] {
            assert_eq!(role_name_kept(refused), refused);
        }
    }

    #[test]
    fn names_are_found_whatever_their_case() {
        assert!(name_matches("Sara", ""));
        assert!(name_matches("Sara", "sa"));
        assert!(name_matches("SARA", "ar"));
        assert!(!name_matches("Sara", "sb"));
        // A mark on a letter is part of the letter.
        assert!(name_matches("Zoé", "zoé"));
        assert!(!name_matches("Zoé", "zoe"));
    }

    #[test]
    fn a_name_that_starts_with_the_text_comes_first() {
        let mut names = vec!["Lisa", "Sara", "sam", "Isak"];
        names.sort_by_key(|name| mention_order(name, "sa"));
        assert_eq!(names, ["sam", "Sara", "Isak", "Lisa"]);
    }
}
