//! The table of poker of the fixtures deals as its design says
//! (`docs/design/specs/plugins.md`).

use parties_plugin_api::page::{Element, Node};
use parties_ui::fixtures::plugin_pages::table::{Moment, poker_table};

#[test]
fn cards_come_from_the_middle_of_the_upper_side_to_whoever_plays() {
    for size in [(1_108.0, 708.0), (404.0, 640.0)] {
        let page = poker_table(size, Moment::Dealt);
        let nodes = page.nodes();
        let width = nodes.iter().find_map(|node| match node.element {
            Element::Scene(scene) => Some(scene.width),
            _ => None,
        });
        let width = width.expect("the table");
        let keys = |begin: &'static str| {
            let keys = nodes.iter().map(|node| &*node.key);
            keys.filter_map(move |key| key.strip_prefix(begin))
        };
        let out: Vec<_> = keys("folded ").collect();
        assert_eq!(out.len(), 1, "one has folded");
        for round in ["card 0 of ", "card 1 of "] {
            let dealt: Vec<_> = keys(round).collect();
            let plays: Vec<_> = keys("plate ").filter(|member| *member != out[0]).collect();
            assert_eq!(dealt, plays, "{size:?}, {round}");
        }
        let is_dealt = |node: &&Node| node.key.starts_with("card ");
        let (mut before, mut count) = (None, 0);
        for card in nodes.iter().filter(is_dealt) {
            let from = card.style.entrance.and_then(|entrance| entrance.place);
            let from = from.expect("it comes from somewhere");
            assert_eq!((from.x, from.y), (width / 2.0, 0.0), "{}", card.key);
            // One after the other, without a gap for who is out.
            let delay = card.style.motion.expect("it moves").delay_ms;
            assert!(before.is_none_or(|had| delay == had + 70), "{}", card.key);
            (before, count) = (Some(delay), count + 1);
        }
        assert_eq!(count, 2 * keys("plate ").count() - 2);
    }
}
