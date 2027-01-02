//! From what a plugin built to the list of nodes a client takes: each behind
//! what it lies in, with a key of its own.

use std::collections::{HashMap, VecDeque};

use super::handlers::Handler;
use super::keys::{Counts, Keys};
use super::limits::{mend_element, mend_name, mend_style};
use super::node::Node;
use crate::wit::client::parties::plugin::ui;

/// A page, and what is meant by what somebody does on it.
pub(super) struct Laid<A> {
    pub(super) nodes: Vec<ui::Node>,
    pub(super) handlers: HashMap<String, Handler<A>>,
}

/// Lays the page out row by row: first the root, then what lies in it, then
/// what lies in that.
pub(super) fn lay<A>(root: Node<A>) -> Laid<A> {
    let mut keys = Keys::default();
    let root_key = keys.of_root(root.key.as_deref());
    let mut open = VecDeque::from([(root_key, root)]);
    let mut nodes: Vec<ui::Node> = Vec::new();
    let mut handlers = HashMap::new();
    while let Some((key, node)) = open.pop_front() {
        let Node {
            mut name,
            mut style,
            handler,
            children,
            kind: mut element,
            ..
        } = node;
        mend_element(&mut element);
        mend_style(&mut style);
        if let Some(name) = &mut name {
            mend_name(name);
        }

        let mut counts = Counts::default();
        let mut places = Vec::with_capacity(children.len());
        let mut keys_of_children = Vec::with_capacity(children.len());
        for child in children {
            let given = child.key.as_deref();
            let child_key = keys.of_child(given, &key, &mut counts, &child.kind);
            // Behind this one, and behind everything that waits. More than a
            // `u32` counts does not fit into the memory.
            places.push((nodes.len() + 1 + open.len()) as u32);
            keys_of_children.push(child_key.clone());
            open.push_back((child_key, child));
        }
        let handler = match handler {
            Some(Handler::List { moved, .. }) => Some(Handler::List {
                moved,
                keys: keys_of_children,
            }),
            other => other,
        };
        if let Some(handler) = handler {
            handlers.insert(key.clone(), handler);
        }
        nodes.push(ui::Node {
            key,
            name,
            element,
            style,
            children: places,
        });
    }
    Laid { nodes, handlers }
}
