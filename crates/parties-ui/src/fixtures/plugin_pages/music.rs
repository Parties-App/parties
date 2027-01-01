//! The queue of music (`docs/design/specs/plugins.md`, "Music from
//! SoundCloud"): two columns, or one where there is less room.

use std::sync::Arc;

use parties_plugin_api::page::{
    Align, Element, Justify, Page, Progress, ProgressValue, Shape, Sides, TextAlign, TextField,
    TextRole, ThemeColor, Timed, Weight,
};

use super::{PARTY_MS, PageBoard, Picture, Thing, button, cover, people, plain};

/// Narrower than this it is one column.
const TWO_COLUMNS: f32 = 860.0;
/// Narrower than this the rows go without the length of their track.
const LENGTHS: f32 = 380.0;
/// The columns of a row where there are two on the page, and what is between
/// them.
const BY: f32 = 84.0;
const LENGTH: f32 = 40.0;
const PLAYS_AT: f32 = 48.0;
const CROSS: f32 = 32.0;
const WIDE_ROW_GAP: f32 = 12.0;

struct Track {
    title: &'static str,
    artist: &'static str,
    by: (u64, &'static str),
    length: &'static str,
    plays_at: &'static str,
    colors: [[u8; 3]; 2],
}

const PLAYS: Track = Track {
    title: "Slow Elevator",
    artist: "Paper Harbour",
    by: (1, "Nora"),
    length: "4:12",
    plays_at: "20:19",
    colors: [[0xE0, 0x7A, 0x5F], [0x3D, 0x40, 0x5B]],
};

const WAIT: [Track; 7] = [
    track(
        "Night Bus Home",
        "Ada Lind",
        (2, "Mika"),
        "3:48",
        "20:23",
        0,
    ),
    track(
        "Glass Weather",
        "The Quiet Engines",
        (3, "Sara"),
        "5:02",
        "20:27",
        1,
    ),
    track(
        "A Room With No Clock and Windows on Three of Its Sides",
        "Tomas Verhoeven and the Late Trains",
        (1, "Nora"),
        "6:31",
        "20:32",
        2,
    ),
    track("Low Tide", "Marit", (4, "Ivan"), "2:57", "20:39", 3),
    track("Copper Roofs", "Ada Lind", (2, "Mika"), "4:20", "20:42", 0),
    track(
        "Second Hand Moon",
        "North Pier",
        (5, "Leo"),
        "3:33",
        "20:46",
        1,
    ),
    track(
        "Until the Kettle Sings",
        "Ferry Lights",
        (6, "Yuki"),
        "4:01",
        "20:50",
        2,
    ),
];

const fn track(
    title: &'static str,
    artist: &'static str,
    by: (u64, &'static str),
    length: &'static str,
    plays_at: &'static str,
    color: usize,
) -> Track {
    const COLORS: [[[u8; 3]; 2]; 4] = [
        [[0x81, 0xB2, 0x9A], [0x26, 0x46, 0x53]],
        [[0xF2, 0xCC, 0x8F], [0xBC, 0x4B, 0x51]],
        [[0x8E, 0xCA, 0xE6], [0x02, 0x30, 0x47]],
        [[0xCD, 0xB4, 0xDB], [0x5A, 0x18, 0x9A]],
    ];
    Track {
        title,
        artist,
        by,
        length,
        plays_at,
        colors: COLORS[color],
    }
}

/// The page for a place of this size, and a board with everything it shows.
pub fn music_queue(width: f32, touch: bool) -> (Arc<Page>, PageBoard) {
    let is_wide = width >= TWO_COLUMNS;
    let page = if is_wide {
        two_columns(touch)
    } else {
        one_column(width >= LENGTHS, touch)
    };
    let page = page.page();
    let board = super::board_of(&page, touch);
    board.set_people(people());
    board.set_speaking([2].into());
    for (at, track) in (0..).zip([&PLAYS].into_iter().chain(&WAIT)) {
        let [from, to] = track.colors;
        board.set_picture(&Picture::Packed(cover_of(at)), Some(cover(400, from, to)));
    }
    (page, board)
}

fn cover_of(at: usize) -> String {
    format!("covers/{at}.png")
}

fn ground(root: Thing) -> Thing {
    root.filling().reaching().filled(ThemeColor::Surface)
}

fn two_columns(touch: bool) -> Thing {
    let title = Thing::line("title", TextRole::Title, PLAYS.title);
    let artist = Thing::line("artist", TextRole::Body, PLAYS.artist).ink(ThemeColor::QuietInk);
    let under = Thing::row("under").filling().gap(10.0).styled(|style| {
        middle(style);
        style.justify = Justify::Between;
    });
    let words = Thing::column("words")
        .gap(4.0)
        .filling()
        .holding([title, under.holding([artist, link("track")])]);
    let playing = Thing::column("playing")
        .wide(344.0)
        .reaching()
        .gap(18.0)
        .holding([
            playing_cover(344.0, 16.0),
            words,
            times(),
            added_by(),
            Thing::column("rest").reaching(),
            skip(),
        ]);
    let queue = Thing::column("next")
        .filling()
        .reaching()
        .gap(16.0)
        .holding([search(touch), wide_head(), queue(wide_row)]);
    ground(
        Thing::row("music")
            .gap(36.0)
            .styled(|style| style.padding = all(28.0)),
    )
    .holding([playing, queue])
}

fn one_column(has_lengths: bool, touch: bool) -> Thing {
    let title = Thing::line("title", TextRole::Heading, PLAYS.title).filling();
    let artist = Thing::line("artist", TextRole::Detail, PLAYS.artist).filling();
    let words = Thing::column("words").filling().gap(2.0).holding([
        title,
        artist,
        link("track"),
        added_by(),
    ]);
    let top = Thing::row("top")
        .filling()
        .gap(12.0)
        .holding([playing_cover(88.0, 12.0), words]);
    let votes = Thing::line("votes", TextRole::Caption, "2 of 4 votes").filling();
    let skip = Thing::button("skip", Weight::Normal, "Vote to skip");
    let foot = Thing::row("foot")
        .filling()
        .styled(middle)
        .holding([votes, skip]);
    let block = Thing::column("playing")
        .filling()
        .gap(12.0)
        .filled(ThemeColor::Raised);
    let block = block.styled(|style| {
        style.padding = all(12.0);
        style.radius = 14.0;
        style.border = Some(parties_plugin_api::page::Color::Theme(ThemeColor::Line));
    });
    ground(
        Thing::column("music")
            .gap(12.0)
            .styled(|style| style.padding = all(12.0)),
    )
    .holding([
        block.holding([top, times(), foot]),
        search(touch),
        head(),
        queue(|at, track| narrow_row(at, track, has_lengths)),
    ])
}

fn all(side: f32) -> Sides {
    Sides {
        top: side,
        right: side,
        bottom: side,
        left: side,
    }
}

fn middle(style: &mut parties_plugin_api::page::Style) {
    style.align = Align::Center;
}

fn playing_cover(side: f32, radius: f32) -> Thing {
    let cover = Thing::image("cover", &cover_of(0)).sized(side, side);
    cover.named("The cover of Slow Elevator").styled(|style| {
        style.radius = radius;
    })
}

/// It is not in the accent: on every row that would outshine the titles.
fn link(of: &str) -> Thing {
    let link = Thing::link(
        format!("{of} link"),
        TextRole::Caption,
        "SoundCloud",
        "https://soundcloud.com/paper-harbour/slow-elevator",
    );
    link.ink(ThemeColor::QuietInk)
}

/// The bar and the times under it. The clock counts up from where the track
/// began.
fn times() -> Thing {
    let start_ms = PARTY_MS - 156_000;
    let progress = Progress {
        label: plain("How far the track is"),
        shape: Shape::Bar,
        value: ProgressValue::Timed(Timed {
            start_ms,
            end_ms: start_ms + 252_000,
            paused_at_ms: None,
        }),
    };
    let line = Thing::row("times")
        .filling()
        .styled(|style| style.justify = Justify::Between);
    let line = line.holding([
        Thing::clock("position", TextRole::Caption, start_ms, true),
        Thing::line("length", TextRole::Caption, PLAYS.length),
    ]);
    let bar = Thing::progress("bar", progress).filling();
    Thing::column("how far")
        .filling()
        .gap(6.0)
        .holding([bar, line])
}

fn added_by() -> Thing {
    let by = format!("Added by {}", PLAYS.by.1);
    let words = Thing::line("by", TextRole::Detail, &by);
    let face = Thing::avatar("by face", PLAYS.by.0, 22.0).named("");
    Thing::row("added")
        .gap(8.0)
        .styled(middle)
        .holding([face, words])
}

fn skip() -> Thing {
    let votes = Thing::line("votes", TextRole::Strong, "2 of 4 votes to skip");
    let who = Thing::line("who", TextRole::Detail, "Mika and Sara");
    let words = Thing::column("votes and who")
        .filling()
        .gap(2.0)
        .holding([votes, who]);
    let mut skip = button(Weight::Primary, "Skip");
    skip.icon = Some("skip".to_owned());
    let card = Thing::row("skip card").filling().high(86.0).gap(12.0);
    let card = card.filled(ThemeColor::Raised).styled(|style| {
        middle(style);
        style.radius = 14.0;
        style.padding = all(16.0);
        style.border = Some(parties_plugin_api::page::Color::Theme(ThemeColor::Line));
    });
    card.holding([words, Thing::pressed("skip", skip)])
}

fn search(touch: bool) -> Thing {
    let field = TextField {
        label: plain("Search SoundCloud or paste a link"),
        value: String::new(),
        most: 200,
        icon: Some("search".to_owned()),
        clear: true,
    };
    let field = Thing::new("search", Element::TextField(field))
        .filling()
        .high(if touch { 44.0 } else { 40.0 });
    field.styled(|style| {
        style.radius = 12.0;
        style.border = Some(parties_plugin_api::page::Color::Theme(ThemeColor::Line));
    })
}

/// What the columns of the rows are stands over them.
fn wide_head() -> Thing {
    let over = |key: &str, words: &str, width| {
        let words = Thing::line(key, TextRole::Caption, words).wide(width);
        words.ink(ThemeColor::QuietInk)
    };
    Thing::row("columns")
        .filling()
        .gap(WIDE_ROW_GAP)
        .styled(middle)
        .holding([
            head(),
            over("head by", "Added by", BY),
            at_the_end(over("head length", "Length", LENGTH)),
            at_the_end(over("head plays at", "Plays at", PLAYS_AT)),
            Thing::row("head cross").wide(CROSS),
        ])
}

fn head() -> Thing {
    let next = Thing::line("head next", TextRole::Heading, "Next");
    let sum = Thing::line("head sum", TextRole::Caption, "7 tracks, 30 minutes").filling();
    Thing::row("head")
        .filling()
        .high(20.0)
        .gap(10.0)
        .styled(middle)
        .holding([next, sum])
}

fn queue(row: impl Fn(usize, &Track) -> Thing) -> Thing {
    let rows = (1..).zip(&WAIT).map(|(at, track)| row(at, track));
    Thing::scroll("queue")
        .filling()
        .reaching()
        .gap(6.0)
        .holding(rows)
}

fn wide_row(at: usize, track: &Track) -> Thing {
    let key = |what: &str| format!("{what} {at}");
    let words = Thing::column(key("words")).filling().gap(2.0);
    let words = words.holding([title(at, track), artist(at, track)]);
    let link = Thing::row(key("link place"))
        .wide(100.0)
        .holding([link(&key("row"))]);
    let face = Thing::avatar(key("face"), track.by.0, 22.0).named("");
    let name = Thing::line(key("name"), TextRole::Detail, track.by.1).filling();
    let by = Thing::row(key("by"))
        .wide(BY)
        .gap(8.0)
        .styled(middle)
        .holding([face, name]);
    lying(at, 72.0, 10.0, WIDE_ROW_GAP).holding([
        handle(at),
        cover_in_row(at, 52.0),
        words,
        link,
        by,
        figures(&key("length"), track.length, LENGTH),
        figures(&key("plays at"), track.plays_at, PLAYS_AT),
        cross(at, track),
    ])
}

/// The link stands beside the artist.
fn narrow_row(at: usize, track: &Track, has_length: bool) -> Thing {
    let key = |what: &str| format!("{what} {at}");
    let under = Thing::row(key("under")).filling().gap(8.0).styled(middle);
    let under = under.holding([artist(at, track), link(&key("row"))]);
    // The link in the second line is higher than its words.
    let words = Thing::column(key("words")).filling();
    let words = words.holding([title(at, track), under]);
    let length = has_length.then(|| figures(&key("length"), track.length, LENGTH));
    let mut parts = vec![handle(at), cover_in_row(at, 44.0), words];
    parts.extend(length);
    parts.push(cross(at, track));
    lying(at, 60.0, 6.0, 10.0).holding(parts)
}

fn lying(at: usize, height: f32, left: f32, gap: f32) -> Thing {
    let row = Thing::row(format!("track {at}")).filling().high(height);
    row.gap(gap).filled(ThemeColor::Raised).styled(|style| {
        middle(style);
        style.radius = 12.0;
        style.padding.left = left;
    })
}

fn handle(at: usize) -> Thing {
    let handle = Thing::icon(format!("handle {at}"), "grip").sized(16.0, 16.0);
    handle.ink(ThemeColor::QuietInk)
}

fn cover_in_row(at: usize, side: f32) -> Thing {
    let cover = Thing::image(format!("cover {at}"), &cover_of(at)).sized(side, side);
    cover.styled(|style| style.radius = 8.0)
}

fn title(at: usize, track: &Track) -> Thing {
    Thing::line(format!("title {at}"), TextRole::Strong, track.title).filling()
}

fn artist(at: usize, track: &Track) -> Thing {
    Thing::line(format!("artist {at}"), TextRole::Detail, track.artist)
}

/// Figures end in one line from row to row.
fn figures(key: &str, figures: &str, width: f32) -> Thing {
    at_the_end(Thing::line(key, TextRole::Detail, figures).wide(width))
}

fn at_the_end(words: Thing) -> Thing {
    words.changed(|element| {
        if let Element::Text(label) = element {
            label.align = TextAlign::End;
        }
    })
}

fn cross(at: usize, track: &Track) -> Thing {
    let remove = format!("Remove {}", track.title);
    Thing::sign(format!("cross {at}"), "close", &remove).sized(CROSS, 32.0)
}
