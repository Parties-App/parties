use parties_plugin_api::Package;
use parties_proto::v2::{PluginMessage, PluginMomentPart};
use parties_testkit::TestPlugin;

use super::*;

const ENGLISH_TEXTS: &str = "\
name = Dice
summary = Throws dice
terms = The dice are not fair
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
since = { $when ->
    [now] from now on
   *[other] since { $when }
}
plays = { $what ->
    [game] A game
    [one] One of them
    [7] Seven
   *[other] { $what }
} is on
only-parts =
    .label = here
";

const PORTUGUESE: &str = "name = Dados\nwon = { $who } ganhou\nsummary = Lança dados\n\
     terms = Os dados não são justos\n";

fn face() -> PluginFace {
    let command = "[[command]]\nname = \"throw\"\nsummary = \"throw\"\narguments = \"how-many\"\n\
                   [[command]]\nname = \"stop\"\nsummary = \"throw\"\n";
    let package = TestPlugin::new("org.example.dice", "1.0.0")
        .with_notice("terms")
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

/// What a client writes whose user is an hour ahead of UTC in winter and two in
/// summer, which begins with the ninetieth day of a year of this calendar.
fn moment(moment: &PluginMoment) -> String {
    const HOUR: u64 = 3_600_000;
    let is_summer = (90..300).contains(&(moment.at_ms / (24 * HOUR)));
    let there = moment.at_ms + if is_summer { 2 * HOUR } else { HOUR };
    let (day, hour) = (there / (24 * HOUR), there / HOUR % 24);
    match moment.part() {
        PluginMomentPart::Time => format!("{hour}:00"),
        PluginMomentPart::Day => format!("day {day}"),
        PluginMomentPart::DayAndTime | PluginMomentPart::Unspecified => {
            format!("day {day} {hour}:00")
        }
    }
}

#[test]
fn what_the_manifest_names_is_in_the_language_or_one_near_to_it() {
    let face = face();
    assert_eq!(face.name("en"), "Dice");
    assert_eq!(face.name("pt"), "Dados");
    assert_eq!(face.summary("pt-BR"), "Lança dados");
    assert_eq!(face.name("uk"), "Dice");
    assert_eq!(face.notice("en").as_deref(), Some("The dice are not fair"));
    let portuguese = face.notice("pt-BR");
    assert_eq!(portuguese.as_deref(), Some("Os dados não são justos"));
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
    let line = |language, text| face.line(language, &text, member, moment);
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

/// A plugin names a choice on purpose, and nobody takes one by what they call
/// themselves.
#[test]
fn a_member_who_is_called_like_a_choice_is_shown_by_that_name() {
    let face = face();
    let says = |what: Value, name: &str| {
        let text = message("plays", &[("what", what)]);
        let member = |_| name.to_owned();
        let line = face.line("en", &text, member, moment);
        assert_eq!(line, face.answer("en", &text, member, moment));
        line.expect("a line")
    };
    let game = Value::Text("game".to_owned());
    assert_eq!(says(game, "nobody"), "A game is on");
    for name in ["game", "one", "7"] {
        assert_eq!(says(Value::MemberId(7), name), format!("{name} is on"));
    }
}

/// The zone is that of whoever shows the text, at the moment that is named.
#[test]
fn a_moment_is_written_by_the_client() {
    let face = face();
    let at = |day: u64, hour: u64, part: i32| {
        let at_ms = (day * 24 + hour) * 3_600_000;
        Value::Moment(PluginMoment { at_ms, part })
    };
    let time = PluginMomentPart::Time.into();
    for (value, expected) in [
        (at(10, 21, time), "since 22:00"),
        (at(100, 21, time), "since 23:00"),
        (at(10, 23, PluginMomentPart::Day.into()), "since day 11"),
        (
            at(100, 22, PluginMomentPart::DayAndTime.into()),
            "since day 101 0:00",
        ),
        // Of a part that came later all is written.
        (at(10, 1, 99), "since day 10 2:00"),
    ] {
        let text = message("since", &[("when", value)]);
        let line = face.line("en", &text, member, moment);
        assert_eq!(line.as_deref(), Some(expected));
        let answer = face.answer("en", &text, member, moment);
        assert_eq!(answer.as_deref(), Some(expected));
    }
    // No choice is that of a moment, whatever the client makes of it.
    let text = message("since", &[("when", at(0, 0, time))]);
    let line = face.line("en", &text, member, |_| "now".to_owned());
    assert_eq!(line.as_deref(), Some("since now"));
    // A client from before there were any knows no value.
    let mut text = message("since", &[("when", at(0, 0, time))]);
    if let Some(Kind::Message(message)) = &mut text.kind {
        message.arguments[0].value = None;
    }
    let line = face.line("en", &text, member, moment);
    assert_eq!(line.as_deref(), Some("since {$when}"));
}

#[test]
fn a_text_ends_at_its_length() {
    let face = face();
    let most = MAX_ACTIVITY_STATUS_CHARS;
    for (len, wanted) in [(most, most), (most + 1, most)] {
        let line = face.line("en", &plain(&"й".repeat(len)), member, moment);
        assert_eq!(line.expect("a line").chars().count(), wanted);
    }
    let most = MAX_PLUGIN_ANSWER_CHARS;
    for (len, wanted) in [(most, most), (most + 1, most)] {
        let answer = face.answer("en", &plain(&"й".repeat(len)), member, moment);
        assert_eq!(answer.expect("an answer").chars().count(), wanted);
    }
    // One that is put together, too: this one has 128 characters.
    let line = face
        .line("en", &message("long", &[]), member, moment)
        .expect("a line");
    assert_eq!(line.chars().count(), MAX_ACTIVITY_STATUS_CHARS);
    let line = face
        .line("en", &message("deep", &[]), member, moment)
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
        face.line("en", &plain(hostile), member, moment).as_deref(),
        Some("a bcd")
    );
    assert_eq!(
        face.answer("en", &plain(hostile), member, moment)
            .as_deref(),
        Some("a\nbcd")
    );
    let turned = face.line("en", &message("turned", &[]), member, moment);
    assert_eq!(turned.as_deref(), Some("left right below"));
}

/// The texts are the server's: none of them takes more than a moment, and none
/// ends the program.
#[test]
fn a_text_that_names_itself_or_asks_for_a_lot_is_short() {
    let face = face();
    for (id, wanted) in [("nested", " plays"), ("choice", " plays"), ("digits", "a")] {
        let line = face.line("en", &message(id, &[]), member, moment);
        assert_eq!(line.as_deref(), Some(wanted));
    }
    for id in ["round", "deep"] {
        let answer = face.answer("en", &message(id, &[]), member, moment);
        assert!(answer.expect("an answer").len() < 1000, "{id}");
    }
}

#[test]
fn a_text_of_a_page_is_told_as_it_is_and_ends_where_the_writer_does() {
    /// Takes so many characters.
    struct Few(usize, String);
    impl Write for Few {
        fn write_str(&mut self, more: &str) -> fmt::Result {
            for character in more.chars() {
                self.0 = self.0.checked_sub(1).ok_or(fmt::Error)?;
                self.1.push(character);
            }
            Ok(())
        }
    }
    let face = face();
    let told = |text: &PluginText, most: usize| {
        let mut to = Few(most, String::new());
        let spent = face.tell("en", text, member, moment, &mut to);
        (to.1, spent)
    };
    // Lines, and what turns a direction: that is for whoever draws.
    let (turned, spent) = told(&message("turned", &[]), usize::MAX);
    assert_eq!(turned, "left \u{202E}right\nbelow");
    let spent = spent.expect("a message");
    assert!(spent.source > 0 && !spent.is_cut, "{spent:?}");
    let (cut, spent) = told(&message("turned", &[]), 4);
    assert_eq!(
        (&*cut, spent.map(|spent| spent.is_cut)),
        ("left", Some(true))
    );
    let (cut, spent) = told(&plain("left\nright"), 5);
    assert_eq!(
        (&*cut, spent.map(|spent| spent.is_cut)),
        ("left\n", Some(true))
    );
    let won = message(
        "won",
        &[("who", Value::MemberId(7)), ("points", Value::Number(1.0))],
    );
    assert_eq!(
        told(&won, usize::MAX).0,
        "member 7 won a point in the parlour"
    );
    assert_eq!(
        told(&message("no-such", &[]), usize::MAX),
        (String::new(), None)
    );
}

#[test]
fn a_face_says_how_many_run_in_a_voice_channel() {
    let face = |rules: &str| {
        let package = TestPlugin::new("org.example.dice", "1.0.0")
            .with_settings(rules)
            .pack();
        let package = Package::read(&package).expect("a package");
        let part = &package.parts().face;
        PluginFace::new(Face::read(part.bytes()).expect("a face"), *part.sha512())
    };
    let rules = |channels: &str, more: &str| {
        face(&format!(
            "[activity]\nchannels = [{channels}]\nopens = \"nothing\"\n{more}"
        ))
    };
    assert_eq!(face("").activities_in_voice(), 0);
    assert_eq!(rules("\"text\"", "").activities_in_voice(), 0);
    assert_eq!(rules("\"voice\", \"text\"", "").activities_in_voice(), 1);
    let three = rules("\"voice\"", "per-channel = 3\n");
    assert_eq!(three.activities_in_voice(), 3);
}
