//! Pages in the form of `targets/drawing.rs`: small games and players, what
//! became of them, and some that break a rule; and what differs between two of
//! them, right and wrong.

use super::super::Seeds;

pub fn all() -> Seeds {
    let text = |key: &str, text: &str| node(key, &[&[5, 2], &string(text), &[1, 2, 1, 1]], &[]);
    let card = |key: &str, x: u8| {
        let packed = [&[6, 1][..], &string("cards/a.webp")].concat();
        // 40 points wide, with a small shadow, and in the scene at `x`, 8 with
        // a scale of 1.
        let style = [
            1, 2, 160, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 4, 1, x, 32, 0, 4, 1, 0,
        ];
        styled(key, &packed, &style, &[])
    };
    let greeting = |word: &str| {
        let button = [
            &[9, 2],
            &string("Go")[..],
            &[1],
            &string("heart"),
            &[0, 0, 0, 1],
        ];
        page(&[
            node("root", &[&[0]], &[1, 2]),
            text("word", word),
            node("go", &button, &[]),
        ])
    };
    let table = |cards: [Vec<u8>; 2]| {
        let [first, second] = cards;
        page(&[node("table", &[&[3, 200, 200]], &[1, 2]), first, second])
    };
    let slider = |value: u8| {
        let slider = [&[11, 2], &string("Volume")[..], &[value, 0, 4, 0, 1]];
        let link = [
            &[15, 2],
            &string("Page")[..],
            &string("https://example.org/a"),
            &[4],
        ];
        page(&[
            node("root", &[&[1]], &[1, 2, 3, 4, 5]),
            node("volume", &slider, &[]),
            node("who", &[&[8, 7]], &[]),
            node("left", &[&[14, 9, 0, 2]], &[]),
            node("song", &[&[13, 2, 1, b'a', 0, 1, 1, 9, 0]], &[]),
            node("page", &link, &[]),
        ])
    };
    let said = [
        &[5, 1],
        &string("rolled")[..],
        &[2],
        &string("member"),
        &[3, 7],
        &string("count"),
        &[2, 24],
        &[1, 0, 0, 1],
    ];
    vec![
        [greeting("Hello"), greeting("Hello again")].concat(),
        [
            table([card("a", 0), card("b", 80)]),
            table([card("b", 0), card("c", 80)]),
            table([card("c", 80), card("b", 0)]),
        ]
        .concat(),
        [slider(1), slider(2)].concat(),
        page(&[node("said", &said, &[])]),
        // Two with one key, one in itself, one that belongs to nobody.
        page(&[
            node("a", &[&[0]], &[1, 2]),
            text("b", "one"),
            text("b", "two"),
        ]),
        page(&[node("a", &[&[0]], &[0])]),
        page(&[node("a", &[&[0]], &[]), text("b", "one")]),
        // A width that is no number.
        page(&[styled("a", &[0], &[1, 2, 255, 0, 0, 0xc0, 0x7f], &[])]),
        // A list whose rows can be moved, and the page after one of them was.
        [queue(["a", "b", "c"]), queue(["b", "c", "a"])].concat(),
        // A padding at the left that is no number, and one below that is too
        // large; a symbol of a field with a thing in its name nobody sees.
        page(&[padded(&[0, 0, 0, 255, 0, 0, 0xc0, 0x7f])]),
        page(&[padded(&[0, 0, 255, 0, 0x40, 0x9c, 0x46, 0])]),
        page(&[search("se\u{202e}arch")]),
        // More of them than there may be.
        vec![255],
        // What is taken out of a text and what is not, a name that has such a
        // thing in it, and a scene in a scene.
        page(&[text("a", "\u{feff}b\r\n\t\u{202e}\0\u{200f}c")]),
        page(&[text("a\u{202e}", "b")]),
        page(&[
            node("a", &[&[3, 200, 200]], &[1]),
            node("b", &[&[3, 200, 200]], &[]),
        ]),
        [greeting("Hello"), last_word(&[(1, false)])].concat(),
        // Of one node twice, and of one nothing.
        [greeting("Hello"), last_word(&[(1, false), (1, false)])].concat(),
        [greeting("Hello"), last_word(&[(1, true)])].concat(),
        // Names of nodes, one that is another on the next page and one that is
        // none; a name that is too long, and one that says nothing.
        [
            player("You won 40", 2),
            player("You lost", 1),
            player("", 0),
        ]
        .concat(),
        page(&[named("a", &[2, 250, b'a'], &[0])]),
        page(&[named("a", &[0], &[0])]),
        // The last moment there is and the first that is none.
        page(&[node("a", &[&moment(253_402_300_799_999)], &[])]),
        page(&[node("a", &[&moment(253_402_300_800_000)], &[])]),
        [greeting("Hello"), other_name(Some("Hi")), other_name(None)].concat(),
    ]
}

/// The button of a greeting goes, a line comes before the word, the root says
/// where, and of these nodes the look changes, or nothing.
fn last_word(changed: &[(u8, bool)]) -> Vec<u8> {
    let line = [&string("line")[..], &[1, 0, 0, 0, 16, 0]].concat();
    let one = |(node, is_empty): &(u8, bool)| {
        let look = [1, 0, 0, 4, 1, 2, 3, 4, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0];
        let look: &[u8] = if *is_empty { &[0] } else { &look };
        [&[*node, 0, 0], look].concat()
    };
    let changed_all: Vec<u8> = changed.iter().flat_map(one).collect();
    let gone = [1, 2];
    let moved = [1, 1, 1, 0, 1];
    [
        &[254][..],
        &gone,
        &[1],
        &line,
        &moved,
        &[len(changed.len())],
        &changed_all,
    ]
    .concat()
}

/// The word of a greeting gets a name, or none any more.
fn other_name(name: Option<&str>) -> Vec<u8> {
    let name = name.map_or(vec![1, 0], |name| [&[1, 1, 2][..], &string(name)].concat());
    [&[254, 0, 0, 0, 1, 1][..], &name, &[0, 0]].concat()
}

/// A text that is read out by its name, a symbol that is one for everybody or
/// for nobody, and a button of a symbol alone.
fn player(says: &str, sees: u8) -> Vec<u8> {
    let points = [&[5, 2][..], &string("+40"), &[1, 1, 2, 1]].concat();
    let skip = [
        &[9, 2][..],
        &string("Skip"),
        &[1],
        &string("next"),
        &[0, 1, 0, 1],
    ]
    .concat();
    let says = [&[2][..], &string(says)].concat();
    let heart = string("heart");
    page(&[
        node("root", &[&[1]], &[1, 2, 3]),
        named("points", &says, &points),
        match sees {
            0 => node("heart", &[&[7], &heart], &[]),
            _ => named(
                "heart",
                &[&[2][..], &string("Liked")].concat(),
                &[&[7][..], &heart].concat(),
            ),
        },
        node("skip", &[&skip], &[]),
    ])
}

/// A text with a moment in it.
fn moment(at_ms: u64) -> Vec<u8> {
    [
        &[5, 1][..],
        &string("since"),
        &[1],
        &string("when"),
        &[4, 255],
        &at_ms.to_le_bytes(),
        &[3, 1, 0, 0, 0],
    ]
    .concat()
}

/// What a player of music shows: a field to search in, a cover, and rows that
/// can be moved.
fn queue(rows: [&str; 3]) -> Vec<u8> {
    let cover = [&[6, 0], &string("cover")[..]].concat();
    let name = [&[2][..], &string("A cover")].concat();
    let row = |key: &str| node(key, &[&[5, 2], &string(key), &[3, 1, 0, 0]], &[]);
    let [first, second, third] = rows.map(row);
    page(&[
        node("root", &[&[0]], &[1, 2, 3]),
        search("search"),
        named("cover", &name, &cover),
        node("queue", &[&[4, 0, 1]], &[4, 5, 6]),
        first,
        second,
        third,
    ])
}

/// A field for 100 characters, with this symbol and a button that empties it.
fn search(icon: &str) -> Vec<u8> {
    let field = [
        &[10, 2],
        &string("Search")[..],
        &[0, 100, 0, 1],
        &string(icon),
        &[1],
    ];
    node("search", &field, &[])
}

/// A column with this around what is in it, at the top first.
fn padded(padding: &[u8]) -> Vec<u8> {
    let style = [&[1, 0, 0, 0], padding, &[0, 0, 0, 0, 0, 0, 0, 4, 0, 0]].concat();
    styled("a", &[0], &style, &[])
}

fn page(nodes: &[Vec<u8>]) -> Vec<u8> {
    [&[len(nodes.len())][..], &nodes.concat()].concat()
}

/// A node that looks like nothing special.
fn node(key: &str, element: &[&[u8]], children: &[u8]) -> Vec<u8> {
    styled(key, &element.concat(), &[0], children)
}

fn styled(key: &str, element: &[u8], style: &[u8], children: &[u8]) -> Vec<u8> {
    let count = [len(children.len())];
    [&string(key)[..], &[0], element, style, &count, children].concat()
}

/// One with a name and nothing in it.
fn named(key: &str, name: &[u8], element: &[u8]) -> Vec<u8> {
    [&string(key)[..], &[1], name, element, &[0, 0]].concat()
}

fn string(text: &str) -> Vec<u8> {
    [&[len(text.len())], text.as_bytes()].concat()
}

fn len(len: usize) -> u8 {
    u8::try_from(len).expect("a short one")
}
