use parties_plugin_api::Package;
use parties_proto::v2::PluginMessage;
use parties_testkit::TestPlugin;

use super::*;

const ENGLISH_TEXTS: &str = "\
name = Dice
summary = Throws dice
throw = Throws
how-many = [number]
won = { $who } won { $points ->
    [one] a point
   *[other] { $points } points
} in { -room }
-room = the parlour
deep = { d1 }{ d1 }{ d1 }{ d1 }{ d1 }{ d1 }{ d1 }{ d1 }{ d1 }{ d1 }
d1 = { d2 }{ d2 }{ d2 }{ d2 }{ d2 }{ d2 }{ d2 }{ d2 }{ d2 }{ d2 }
d2 = { d3 }{ d3 }{ d3 }{ d3 }{ d3 }{ d3 }{ d3 }{ d3 }{ d3 }{ d3 }
d3 = ha
round = { round }
long = 123456789 123456789 123456789 123456789 123456789 123456789 123456789 123456789 123456789 123456789 123456789 123456789 12345678
e = { \"\" }
f = { e }{ e }{ e }{ e }{ e }{ e }{ e }{ e }{ e }{ e }{ e }
g = { f }{ f }{ f }{ f }{ f }{ f }{ f }{ f }{ f }{ f }{ f }
nested = { { g } } plays
choice = { \"a\" ->
   *[x] { g }
} plays
digits = { 1.0000000000000000000000 ->
    [one] a
   *[other] b
}
turned = left \u{202E}right
    below
only-parts =
    .label = here
";

const PORTUGUESE: &str = "name = Dados\nwon = { $who } ganhou\nsummary = Lança dados\n";

fn face() -> PluginFace {
    let command = "[[command]]\nname = \"throw\"\nsummary = \"throw\"\narguments = \"how-many\"\n\
                   [[command]]\nname = \"stop\"\nsummary = \"throw\"\n";
    let package = TestPlugin::new("org.example.dice", "1.0.0")
        .with_settings(command)
        .with_texts(ENGLISH_TEXTS)
        .with_file("l10n/pt.ftl", PORTUGUESE.into())
        .pack();
    let package = Package::read(&package).expect("a package");
    let part = &package.parts().face;
    let face = Face::read(part.bytes()).expect("a face");
    PluginFace::new(face, *part.sha512())
}

fn message(id: &str, arguments: &[(&str, Value)]) -> PluginText {
    let arguments = arguments.iter().map(|(name, value)| PluginArgument {
        name: (*name).to_owned(),
        value: Some(value.clone()),
    });
    PluginText {
        kind: Some(Kind::Message(PluginMessage {
            id: id.to_owned(),
            arguments: arguments.collect(),
        })),
    }
}

fn plain(text: &str) -> PluginText {
    PluginText {
        kind: Some(Kind::Plain(text.to_owned())),
    }
}

fn member(id: u64) -> String {
    format!("member {id}")
}

#[test]
fn what_the_manifest_names_is_in_the_language_or_one_near_to_it() {
    let face = face();
    assert_eq!(face.name("en"), "Dice");
    assert_eq!(face.name("pt"), "Dados");
    assert_eq!(face.summary("pt-BR"), "Lança dados");
    assert_eq!(face.name("uk"), "Dice");
    assert_eq!(face.publisher(), "The tests");
    assert!(face.icon().starts_with(b"\x89PNG"));
    let commands = face.commands("pt");
    assert_eq!(
        commands,
        [
            CommandText {
                name: "throw".to_owned(),
                summary: "Throws".to_owned(),
                arguments: Some("[number]".to_owned()),
            },
            CommandText {
                name: "stop".to_owned(),
                summary: "Throws".to_owned(),
                arguments: None,
            },
        ]
    );
}

#[test]
fn a_message_is_put_together_with_its_arguments() {
    let face = face();
    let won = |points: f64| {
        let who = ("who", Value::MemberId(7));
        message("won", &[who, ("points", Value::Number(points))])
    };
    let line = |language, text| face.line(language, &text, member);
    assert_eq!(
        line("en", won(1.0)).as_deref(),
        Some("member 7 won a point in the parlour")
    );
    assert_eq!(
        line("en", won(3.0)).as_deref(),
        Some("member 7 won 3 points in the parlour")
    );
    assert_eq!(line("pt-BR", won(3.0)).as_deref(), Some("member 7 ganhou"));
    assert_eq!(line("en", message("nothing", &[])), None);
    assert_eq!(line("en", message("only-parts", &[])), None);
    assert_eq!(line("en", PluginText { kind: None }), None);
    // What is missing is seen to be missing, and an argument is no Fluent.
    let who = ("who", Value::Text("{ -room }".to_owned()));
    let half = line("en", message("won", &[who])).expect("a line");
    assert!(half.starts_with("{ -room } won "), "{half}");
}

#[test]
fn a_text_ends_at_its_length() {
    let face = face();
    let most = MAX_ACTIVITY_STATUS_CHARS;
    for (len, wanted) in [(most, most), (most + 1, most)] {
        let line = face.line("en", &plain(&"й".repeat(len)), member);
        assert_eq!(line.expect("a line").chars().count(), wanted);
    }
    let most = MAX_PLUGIN_ANSWER_CHARS;
    for (len, wanted) in [(most, most), (most + 1, most)] {
        let answer = face.answer("en", &plain(&"й".repeat(len)), member);
        assert_eq!(answer.expect("an answer").chars().count(), wanted);
    }
    // One that is put together, too: this one has 128 characters.
    let line = face
        .line("en", &message("long", &[]), member)
        .expect("a line");
    assert_eq!(line.chars().count(), MAX_ACTIVITY_STATUS_CHARS);
    let line = face
        .line("en", &message("deep", &[]), member)
        .expect("a line");
    assert!(line.chars().count() <= MAX_ACTIVITY_STATUS_CHARS);
}

/// It stands beside words of the client: nothing in it breaks the line or turns
/// what comes after it.
#[test]
fn a_line_is_one_line_that_turns_nothing() {
    let face = face();
    let hostile = "a\nb\u{202E}c\0d\u{200B}";
    assert_eq!(
        face.line("en", &plain(hostile), member).as_deref(),
        Some("a bcd")
    );
    assert_eq!(
        face.answer("en", &plain(hostile), member).as_deref(),
        Some("a\nbcd")
    );
    let turned = face.line("en", &message("turned", &[]), member);
    assert_eq!(turned.as_deref(), Some("left right below"));
}

/// The texts are the server's: none of them takes more than a moment, and none
/// ends the program.
#[test]
fn a_text_that_names_itself_or_asks_for_a_lot_is_short() {
    let face = face();
    for (id, wanted) in [("nested", " plays"), ("choice", " plays"), ("digits", "a")] {
        let line = face.line("en", &message(id, &[]), member);
        assert_eq!(line.as_deref(), Some(wanted));
    }
    for id in ["round", "deep"] {
        let answer = face.answer("en", &message(id, &[]), member);
        assert!(answer.expect("an answer").len() < 1000, "{id}");
    }
}
