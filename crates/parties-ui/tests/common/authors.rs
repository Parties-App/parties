//! The signs of an author in a window: the picture beside a message, and the
//! word "Plugin" beside the name of a plugin.

use lurq::app::Tree;

use super::audit::{self, Node};

/// The square a plugin has in place of the round picture of a member.
pub const SQUARE: &str = "plugin-picture";
/// What the square shows without an icon.
pub const SYMBOL: &str = "plugin-symbol";
/// The word "Plugin".
pub const MARK: &str = "plugin-mark";

/// The elements of this class within the element `id`.
pub fn within(tree: &mut Tree, id: &str, class: &str) -> Vec<Node> {
    let found = tree.get_elements_by_class_name(class);
    let found: Vec<_> = found.iter().map(|element| element.node_id()).collect();
    let nodes = audit::nodes(tree);
    let is_meant = |at: usize| found.contains(&nodes[at].node) && audit::is_in(&nodes, at, id);
    let meant: Vec<bool> = (0..nodes.len()).map(is_meant).collect();
    let mut meant = meant.into_iter();
    let drawn = nodes.into_iter().filter(|_| meant.next() == Some(true));
    drawn.filter(|node| !node.dropped).collect()
}

/// The one element of this class there.
pub fn one(tree: &mut Tree, id: &str, class: &str) -> Node {
    let mut found = within(tree, id, class);
    assert_eq!(found.len(), 1, "{class} in {id}");
    found.remove(0)
}

/// The text `words` within the element `id`.
pub fn text(tree: &Tree, id: &str, words: &str) -> Node {
    let nodes = audit::nodes(tree);
    let is_meant =
        |at: usize| nodes[at].text.as_deref() == Some(words) && audit::is_in(&nodes, at, id);
    let at = (0..nodes.len()).find(|at| is_meant(*at));
    let at = at.unwrap_or_else(|| panic!("{words:?} is not in {id}"));
    nodes.into_iter().nth(at).expect("it was found")
}
