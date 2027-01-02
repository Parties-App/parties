//! The table of the poker as somebody reads it in their window, and the package the
//! poker comes in.

pub mod package;

use std::collections::BTreeMap;

use lurq::layout::quad::QuadContent;

use crate::common::{
    Harness,
    audit::{Node, is_in, nodes},
    scene::Drawn,
};

/// The seats of a table.
pub const SEATS: u8 = 9;

/// What there is of somebody at the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Player {
    pub chips: u64,
    pub bet: u64,
}

/// The table as a page shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub players: BTreeMap<u8, Player>,
    pub pot: u64,
    /// By their names, which have the number of the hand in them.
    pub board: Vec<String>,
}

impl Seen {
    /// `None` while a seat says something else than its chips.
    pub fn on(window: &Harness) -> Option<Self> {
        let players = (0..SEATS).filter_map(|seat| {
            let texts = texts_in(window, &format!("page:seat {seat}"))?;
            let is_free = texts
                .iter()
                .any(|text| text == "Free" || text == "Sit down");
            (!is_free).then(|| {
                let chips = texts.iter().find_map(|text| match &text[..] {
                    "All in" => Some(0),
                    text => number(text),
                })?;
                let bet = amount(window, &format!("page:bet {seat}"));
                Some((seat, Player { chips, bet }))
            })
        });
        // What is drawn on a card has a name as well, that begins with that of the card.
        let is_card = |id: &String| {
            let hand_and_place = id.strip_prefix("page:board ").map(|rest| rest.split(' '));
            hand_and_place.is_some_and(|mut both| both.all(|one| number(one).is_some()))
        };
        let board = nodes(&window.tree).into_iter().filter_map(|node| node.id);
        Some(Self {
            players: players.collect::<Option<_>>()?,
            pot: amount(window, "page:pot"),
            board: board.filter(is_card).collect(),
        })
    }

    pub fn sum(&self) -> u64 {
        self.stacks().values().sum::<u64>() + self.pot
    }

    /// What everybody has, with what lies in front of them.
    pub fn stacks(&self) -> BTreeMap<u8, u64> {
        let players = self.players.iter();
        players
            .map(|(seat, player)| (*seat, player.chips + player.bet))
            .collect()
    }
}

/// Everything there is to read in a node, in its order.
pub fn texts_in(window: &Harness, id: &str) -> Option<Vec<String>> {
    let nodes = nodes(&window.tree);
    let has_it = |node: &Node| node.id.as_deref() == Some(id) && !node.dropped;
    nodes.iter().any(has_it).then(|| {
        let inside = (0..nodes.len()).filter(|index| is_in(&nodes, *index, id));
        let texts = inside.filter_map(|index| nodes[index].text.clone());
        texts.collect()
    })
}

/// "1,960", and nothing beside it.
pub fn number(text: &str) -> Option<u64> {
    text.replace(',', "").parse().ok()
}

/// The number in a node, or 0 where there is no node.
fn amount(window: &Harness, id: &str) -> u64 {
    let texts = texts_in(window, id).into_iter().flatten();
    texts.filter_map(|text| number(&text)).sum()
}

/// What each won, by what the bar says: "You win 2,160." or "Mila wins 60, Jonas
/// wins 60." Nobody while there is no result.
pub fn winnings(window: &Harness, own: &str) -> BTreeMap<String, u64> {
    let bar = texts_in(window, "page:bar").unwrap_or_default();
    let result = bar
        .first()
        .map_or("", |strong| strong.trim_end_matches('.'));
    let parts = result.split(", ").filter_map(|part| {
        let (who, chips) = part
            .split_once(" wins ")
            .or_else(|| Some((own, part.strip_prefix("You win ")?)))?;
        Some((who.to_owned(), number(chips)?))
    });
    parts.collect()
}

/// Where this text is drawn. What lies in the scene of the table is somewhere else
/// than where it is laid out.
pub fn drawn(window: &mut Harness, words: &str) -> Vec<Drawn> {
    let quads = window
        .quads()
        .into_iter()
        .filter(|quad| matches!(&quad.content, QuadContent::Text { text, .. } if text == words));
    quads.map(|quad| Drawn::of(&quad)).collect()
}
