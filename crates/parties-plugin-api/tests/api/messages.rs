//! The texts of a plugin as they are shown: what they may use, what becomes of
//! them, and that none of them costs more than its budget.

use parties_plugin_api::limits::{
    MAX_MESSAGE_LEN, MAX_TEXT_CHARS, MAX_TEXT_DEPTH, MAX_TEXT_SOURCE_LEN, MAX_TEXT_STEPS,
};
use parties_plugin_api::{PackageError, Spent, TextValue, Texts, TextsError};

use crate::parts::face_that_says;

/// The texts of a face whose English has these messages as well.
fn texts(more: &str) -> Texts {
    face_that_says(more).expect("a face").texts
}

fn number(number: f64) -> TextValue<'static> {
    TextValue::Number(number)
}

fn word(text: &str) -> TextValue<'_> {
    TextValue::Text(text.into())
}

fn told(texts: &Texts, key: &str, arguments: &[(&str, TextValue<'_>)]) -> (String, Spent) {
    let mut told = String::new();
    let spent = texts.write("en", key, arguments, &mut told);
    (told, spent.expect("the message"))
}

#[test]
fn a_message_is_put_together_of_all_it_may_use() {
    let texts = texts(
        "-card = Ace of { -suit }\n    .kind = card\n-suit = spades\n\
         who = { $name }\n    .short = N.\n\
         line = { who } ({ who.short }) has { -card } { \"\\u007B\\\"\" } { 0.50 } { { { who } } }\n\
         many = one\n    two\n\n    three\n",
    );
    let arguments = [("name", word("{ -card } \\u0041"))];
    let line = texts.say("en", "line", &arguments);
    let name = "{ -card } \\u0041";
    let wanted = format!("{name} (N.) has Ace of spades {{\" 0.5 {name}");
    assert_eq!(line, Some(wanted));
    assert_eq!(
        texts.say("en", "many", &[]).as_deref(),
        Some("one\ntwo\n\nthree")
    );
    // Nobody asks for a term, or for what is no key.
    for key in ["-card", "card", "", "lin", "line2"] {
        assert_eq!(texts.say("en", key, &[]), None, "{key}");
    }
}

#[test]
fn a_selection_takes_the_choice_of_a_number_or_a_word() {
    let texts = texts(
        "cards = { $count ->\n    [0] none\n    [one] one card\n   *[other] { $count } cards\n}\n\
         won = { $what ->\n   *[game] the game\n    [1] a number\n    [round] the round\n}\n\
         fixed = { \"b\" ->\n    [a] A\n   *[c] C\n    [b] B\n} { 1.0 ->\n    [one] 1\n   *[other] 2\n}\n",
    );
    let cards = |count| texts.say("en", "cards", &[("count", count)]).expect("it");
    assert_eq!(cards(number(0.0)), "none");
    assert_eq!(cards(number(1.0)), "one card");
    assert_eq!(cards(number(1.5)), "1.5 cards");
    assert_eq!(cards(number(1e21)), "1000000000000000000000 cards");
    assert_eq!(cards(word("one")), "one card");
    assert_eq!(cards(number(f64::NAN)), "{$count} cards");
    let won = |what| texts.say("en", "won", &[("what", what)]).expect("it");
    assert_eq!(won(word("round")), "the round");
    assert_eq!(won(word("1")), "the game");
    assert_eq!(won(number(1.0)), "a number");
    assert_eq!(texts.say("en", "won", &[]).as_deref(), Some("the game"));
    assert_eq!(texts.say("en", "fixed", &[]).as_deref(), Some("B 1"));
}

/// As the time of day, in whatever language: a plugin cannot count on what it
/// is, so no choice is that of it, only the default.
#[test]
fn what_the_client_writes_is_shown_and_never_chosen() {
    let texts = texts(
        "at = { $when ->\n    [today] a word\n    [22] a number\n    [one] a form\n\
         \u{20}  *[other] at { $when }\n}\n",
    );
    let at = |when| texts.say("en", "at", &[("when", when)]);
    for written in ["today", "22", "one", "22:40"] {
        let said = at(TextValue::Written(written.into()));
        assert_eq!(said, Some(format!("at {written}")));
    }
    assert_eq!(at(word("today")).as_deref(), Some("a word"));
}

#[test]
fn numbers_have_the_forms_of_the_language_the_text_is_in() {
    let forms =
        "k = { $n ->\n    [one] one\n    [few] few\n    [many] many\n   *[other] other\n}\n";
    let form = |file: &str, asked: &str, n: f64| {
        let face = crate::parts::face_with(&[(file, forms)]);
        let texts = face.expect("a face").texts;
        texts.say(asked, "k", &[("n", number(n))])
    };
    let russian: Vec<_> = [1.0, 3.0, 5.0, 21.0, 1.5]
        .map(|n| form("ru", "ru-RU", n).expect("it"))
        .into();
    assert_eq!(russian, ["one", "few", "many", "one", "other"]);
    // Portuguese says so of nothing, and that of Portugal does not.
    assert_eq!(form("pt", "pt-PT", 0.0).as_deref(), Some("one"));
    assert_eq!(form("pt-PT", "pt-PT", 0.0).as_deref(), Some("other"));
    // One no rules are known of, and numbers with more digits than fit.
    assert_eq!(form("xx", "xx", 1.0).as_deref(), Some("other"));
    for n in [f64::MAX, f64::MIN_POSITIVE, -1.0 / 3.0, 5e-324] {
        assert!(form("ru", "ru", n).is_some());
    }
}

#[test]
fn a_text_is_in_the_language_or_one_near_to_it() {
    let french = [
        ("fr", "one = un\ntwo =\n    .a = b\n"),
        ("fr-CA", "one = un'\n"),
    ];
    let texts = crate::parts::face_with(&french).expect("a face").texts;
    let one = |language| texts.say(language, "one", &[]);
    assert_eq!(one("fr-CA").as_deref(), Some("un'"));
    assert_eq!(one("fr-CH").as_deref(), Some("un"));
    assert_eq!(one("de"), None);
    assert!(
        texts.say("fr", "plugin-name", &[]).is_some(),
        "it is English"
    );
    assert_eq!(texts.say("fr", "two", &[]), None);
}

/// One that has attributes alone in a language does not hide the text another
/// has.
#[test]
fn a_text_is_in_the_first_language_in_which_it_says_something() {
    let silent = "start-queue =\n    .a = b\n";
    let say = |french: &[(&str, &str)], language| {
        let texts = crate::parts::face_with(french).expect("a face").texts;
        texts.say(language, "start-queue", &[])
    };
    let english = say(&[], "en");
    assert!(english.is_some());
    assert_eq!(say(&[("fr", silent)], "fr"), english);
    let both = [("fr-CA", silent), ("fr", silent)];
    assert_eq!(say(&both, "fr-CA"), english);
    let spoken = [("fr-CA", silent), ("fr", "start-queue = Nom\n")];
    assert_eq!(say(&spoken, "fr-CA").as_deref(), Some("Nom"));
}

/// What is not there is seen to be missing, as Fluent has it, and a message in
/// itself is not there.
#[test]
fn what_is_missing_stands_in_the_text() {
    let texts = texts(
        "half = { $who } { nobody } { nobody.x } { half.x } { -nobody }.\n\
         round = ({ circle })\ncircle = { round }\n\
         term = { -seen }\n-seen = { $who }\n",
    );
    let say = |key| texts.say("en", key, &[]).expect("it");
    assert_eq!(
        say("half"),
        "{$who} {nobody} {nobody.x} {half.x} {-nobody}."
    );
    assert_eq!(say("round"), "({round})");
    let seen = texts.say("en", "term", &[("who", word("Mila"))]);
    assert_eq!(seen.as_deref(), Some("{$who}"), "a term is given nothing");
}

/// The last line of a file needs no end.
#[test]
fn a_file_may_end_with_its_last_letter() {
    let texts = texts("who = Somebody\nturn = { who } plays");
    assert_eq!(
        texts.say("en", "turn", &[]).as_deref(),
        Some("Somebody plays")
    );
}

/// The formatter of our own texts panics on each of these.
#[test]
fn no_text_ends_the_program() {
    let eleven = |inside: &str| inside.repeat(11);
    let texts = texts(&format!(
        "e = {{ \"\" }}\nd = {}\nx = {}\nnested = {{ {{ x }} }}\n\
         chosen = {{ \"a\" ->\n   *[x] {{ x }}\n}}\n\
         digits = {{ 1.0000000000000000000000 ->\n    [one] a\n   *[other] b\n}}\n\
         long = {{ {}.5 }}\n",
        eleven("{ e }"),
        eleven("{ d }"),
        "9".repeat(400),
    ));
    for (key, wanted) in [("nested", ""), ("chosen", ""), ("digits", "a")] {
        assert_eq!(texts.say("en", key, &[]).as_deref(), Some(wanted));
    }
    let long = texts.say("en", "long", &[]).expect("it");
    assert!(long.starts_with("{999"), "a number beyond all is missing");
}

#[test]
fn what_a_plugin_cannot_use_is_refused_by_name() {
    let term = "-t = x\n    .a = b\n";
    let select = |by: &str| format!("bad = {{ {by} ->\n   *[a] b\n}}\n");
    let cases = [
        ("bad = { NUMBER($n) }\n".to_owned(), "a function"),
        ("bad = { { \"\" } }{ A() }\n".to_owned(), "a function"),
        ("bad = x\n    .y = { A() }\n".to_owned(), "a function"),
        (
            "bad = { $n ->\n   *[a] { A() }\n}\n".to_owned(),
            "a function",
        ),
        ("bad = { -t(a: 1) }\n".to_owned(), "a term with arguments"),
        ("bad = { -t() }\n".to_owned(), "a term with arguments"),
        (
            select("-t.a"),
            "a selection by something else than a variable or a literal",
        ),
        (
            select("NUMBER($n)"),
            "a selection by something else than a variable or a literal",
        ),
    ];
    for (bad, wanted) in cases {
        let Err(PackageError::Texts { error, .. }) = face_that_says(&format!("{term}{bad}")) else {
            panic!("it is taken: {bad}");
        };
        let TextsError::Unknown { key, what, .. } = &error else {
            panic!("another mistake: {error}");
        };
        assert_eq!((&key[..], *what), ("bad", wanted));
        assert!(
            error.to_string().contains("the message bad at line"),
            "{error}"
        );
    }
    let bad = face_that_says("-bad = { A() }\n").expect_err("a term, too");
    assert!(bad.to_string().contains("the message -bad"), "{bad}");
}

/// To the number, and one beyond.
#[test]
fn a_text_ends_with_its_budget() {
    let choices = |count: usize| {
        let choices: String = (1..count).map(|at| format!("    [{at}] x\n")).collect();
        let texts = texts(&format!("k = {{ $n ->\n{choices}   *[0] end\n}}\n"));
        told(&texts, "k", &[("n", number(0.0))])
    };
    // Beside the choices: the message, its selection and the word.
    let (text, spent) = choices(MAX_TEXT_STEPS - 3);
    assert_eq!(
        (&text[..], spent.steps, spent.is_cut),
        ("end", MAX_TEXT_STEPS, false)
    );
    let (text, spent) = choices(MAX_TEXT_STEPS - 2);
    assert_eq!(
        (&text[..], spent.steps, spent.is_cut),
        ("", MAX_TEXT_STEPS, true)
    );

    let chain = |length: usize| {
        let mut chain: String = (1..length)
            .map(|at| format!("m{at} = {{ m{} }}\n", at + 1))
            .collect();
        chain.push_str(&format!("m{length} = end\n"));
        told(&texts(&chain), "m1", &[])
    };
    let (text, spent) = chain(MAX_TEXT_DEPTH);
    assert_eq!((&text[..], spent.is_cut), ("end", false));
    let (text, spent) = chain(MAX_TEXT_DEPTH + 1);
    assert_eq!((&text[..], spent.is_cut), ("", true));
    // Brackets are as deep as messages: these with the message are at it.
    let brackets = |count: usize| {
        let (open, close) = ("{ ".repeat(count), " }".repeat(count));
        told(&texts(&format!("k = {open}\"end\"{close}\n")), "k", &[])
    };
    assert_eq!(brackets(MAX_TEXT_DEPTH).0, "end");
    assert_eq!(brackets(MAX_TEXT_DEPTH + 1).0, "");

    let characters = |count: usize| {
        let texts = texts(&format!("k = {}{{ $x }}\n", "й".repeat(count)));
        told(&texts, "k", &[("x", word("ab"))])
    };
    let (_, spent) = characters(MAX_TEXT_CHARS - 2);
    assert_eq!((spent.characters, spent.is_cut), (MAX_TEXT_CHARS, false));
    let (text, spent) = characters(MAX_TEXT_CHARS - 1);
    assert_eq!((spent.characters, spent.is_cut), (MAX_TEXT_CHARS, true));
    assert!(text.ends_with("йa"));
}

#[test]
fn so_much_is_read_for_one_text_and_no_more() {
    // Long, and with little to say.
    let message = |key: &str, len: usize| {
        let around = format!("{key} = {{ 1 ->\n    [2] \n   *[1] .\n}}\n").len();
        format!(
            "{key} = {{ 1 ->\n    [2] {}\n   *[1] .\n}}\n",
            "x".repeat(len - around)
        )
    };
    let whole = |last: usize| {
        let mut file = String::from("k = { a }{ b }{ c }{ d }\n");
        for (key, len) in [
            ("a", MAX_MESSAGE_LEN),
            ("b", MAX_MESSAGE_LEN),
            ("c", MAX_MESSAGE_LEN),
        ] {
            file.push_str(&message(key, len));
        }
        let named = "k = { a }{ b }{ c }{ d }\n".len();
        file.push_str(&message("d", MAX_MESSAGE_LEN - named + last));
        // One nobody names costs nothing.
        file.push_str(&message("e", MAX_MESSAGE_LEN));
        told(&texts(&file), "k", &[])
    };
    let (text, spent) = whole(0);
    assert_eq!(
        (&text[..], spent.source, spent.is_cut),
        ("....", MAX_TEXT_SOURCE_LEN, false)
    );
    let (text, spent) = whole(1);
    assert_eq!((&text[..], spent.is_cut), ("...", true));
}
