//! What makes one page of another.
//!
//! It is found and applied by the keys of the nodes, so that a window changes
//! what is there and moves it, and a page that changed a little is short on
//! the wire.

use std::collections::{HashMap, HashSet, VecDeque};

use super::{Element, Node, Page, PageFault, Style, Text};
use crate::limits::MAX_PAGE_NODES;

/// What differs between two pages: exactly that, and the same page again when
/// it is [applied](Page::apply) to the older one.
///
/// Whoever changes a window by it and not a [`Page`] does it in this order,
/// for a place is one in the newer page: take out what is gone and everything
/// that moved; then put in what is new and what moved, both together, from the
/// first place to the last in each parent; what changed can come at any time
/// before or after.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Difference {
    /// The keys of the nodes that are not there any more, each before those
    /// that lay in it.
    pub gone: Vec<String>,
    /// Nodes that were not there, each before those that lie in it.
    pub new: Vec<New>,
    /// Nodes that are somewhere else. One that only made room for another is
    /// not among them.
    pub moved: Vec<Moved>,
    /// Nodes that are something else, look different or have another name.
    pub changed: Vec<Changed>,
}

/// Where a node lies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    /// The key of what it lies in; none for the root.
    pub parent: Option<String>,
    /// Its place among those that lie there, in the newer page.
    pub index: u32,
}

/// A node that was not there.
#[derive(Clone, Debug, PartialEq)]
pub struct New {
    /// Its key.
    pub key: String,
    /// Where it is.
    pub spot: Spot,
    /// What is read out of it.
    pub name: Option<Text>,
    /// What it is.
    pub element: Element,
    /// How it looks.
    pub style: Style,
}

/// A node that is somewhere else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    /// Its key.
    pub key: String,
    /// Where it is now.
    pub spot: Spot,
}

/// A node that is not as it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Changed {
    /// Its key.
    pub key: String,
    /// What is read out of it now, if that is something else: a name, or that
    /// it has none any more.
    pub name: Option<Option<Text>>,
    /// What it is now, if that is something else.
    pub element: Option<Element>,
    /// How it looks now, if that is different.
    pub style: Option<Style>,
}

impl Difference {
    /// What makes `new` of `old`.
    #[must_use]
    pub fn between(old: &Page, new: &Page) -> Self {
        let before = places(old);
        let after = places(new);
        let stays = staying(old, new, &before);
        let mut difference = Self::default();
        for node in &old.nodes {
            if !after.contains_key(node.key.as_str()) {
                difference.gone.push(node.key.clone());
            }
        }
        for node in &new.nodes {
            let key = &node.key;
            let place = &after[key.as_str()];
            let Some(earlier) = before.get(key.as_str()) else {
                difference.new.push(New {
                    key: key.clone(),
                    spot: place.spot(),
                    name: node.name.clone(),
                    element: node.element.clone(),
                    style: node.style.clone(),
                });
                continue;
            };
            if !stays.contains(key.as_str()) {
                difference.moved.push(Moved {
                    key: key.clone(),
                    spot: place.spot(),
                });
            }
            let earlier = &old.nodes[earlier.node];
            let name = (earlier.name != node.name).then(|| node.name.clone());
            let element = (earlier.element != node.element).then(|| node.element.clone());
            let style = (earlier.style != node.style).then(|| node.style.clone());
            if name.is_some() || element.is_some() || style.is_some() {
                difference.changed.push(Changed {
                    key: key.clone(),
                    name,
                    element,
                    style,
                });
            }
        }
        difference
    }

    /// Whether nothing differs.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.gone.is_empty()
            && self.new.is_empty()
            && self.moved.is_empty()
            && self.changed.is_empty()
    }

    /// Whether it has no more in it than there can be between a page of so many
    /// nodes and another: whoever makes one up would have us look at the rest.
    fn check_len(&self, nodes: usize) -> Result<(), PageFault> {
        let gone = self.gone.len();
        let fits = gone <= nodes
            && self.moved.len() <= nodes - gone
            && self.changed.len() <= nodes - gone
            && self.new.len() <= MAX_PAGE_NODES;
        fits.then_some(())
            .ok_or(PageFault::Unfit("there is more in it than two pages have"))
    }
}

/// Where a node of a page lies.
struct Place<'a> {
    /// Its place in the list.
    node: usize,
    parent: Option<&'a str>,
    /// Its place among those with the same parent.
    index: u32,
}

impl Place<'_> {
    fn spot(&self) -> Spot {
        Spot {
            parent: self.parent.map(str::to_owned),
            index: self.index,
        }
    }
}

fn places(page: &Page) -> HashMap<&str, Place<'_>> {
    let mut places = HashMap::with_capacity(page.nodes.len());
    if let Some(root) = page.nodes.first() {
        let place = Place {
            node: 0,
            parent: None,
            index: 0,
        };
        places.insert(root.key.as_str(), place);
    }
    for parent in &page.nodes {
        for (child, index) in parent.children.iter().zip(0..) {
            let node = *child as usize;
            let place = Place {
                node,
                parent: Some(&parent.key),
                index,
            };
            places.insert(page.nodes[node].key.as_str(), place);
        }
    }
    places
}

/// The keys of the nodes that are where they were: in the same parent, and in
/// the same order as the most of the others that are.
fn staying<'a>(old: &Page, new: &'a Page, before: &HashMap<&str, Place<'_>>) -> HashSet<&'a str> {
    let mut stays = HashSet::with_capacity(new.nodes.len());
    if let Some((earlier, root)) = old.nodes.first().zip(new.nodes.first())
        && earlier.key == root.key
    {
        stays.insert(root.key.as_str());
    }
    for parent in &new.nodes {
        let children = parent.children.iter().filter_map(|child| {
            let key = new.nodes[*child as usize].key.as_str();
            let earlier = before.get(key)?;
            (earlier.parent == Some(&parent.key)).then_some((key, earlier.index))
        });
        let children: Vec<_> = children.collect();
        let order: Vec<_> = children.iter().map(|(_, index)| *index).collect();
        stays.extend(longest_rise(&order).into_iter().map(|at| children[at].0));
    }
    stays
}

/// The places of the longest row of numbers that rises, among numbers of which
/// none is there twice.
fn longest_rise(numbers: &[u32]) -> Vec<usize> {
    // For each length the place where the row of that length ends that ends
    // lowest, and for each number the one before it in its row.
    let mut ends: Vec<usize> = Vec::new();
    let mut earlier = vec![None; numbers.len()];
    for (at, number) in numbers.iter().enumerate() {
        let length = ends.partition_point(|end| numbers[*end] < *number);
        earlier[at] = length.checked_sub(1).map(|shorter| ends[shorter]);
        if length == ends.len() {
            ends.push(at);
        } else {
            ends[length] = at;
        }
    }
    let mut row = Vec::with_capacity(ends.len());
    let mut last = ends.last().copied();
    while let Some(at) = last {
        row.push(at);
        last = earlier[at];
    }
    row
}

/// A node by itself, with the keys of what lies in it.
struct Held {
    name: Option<Text>,
    element: Element,
    style: Style,
    children: Vec<String>,
}

impl Page {
    /// Makes the newer page of this one. A difference that comes from another
    /// machine is as little to be trusted as a page, so the result is
    /// [checked](Self::check).
    ///
    /// # Errors
    ///
    /// A [`PageFault`]: the difference does not belong to this page, or what it
    /// makes is no page.
    pub fn apply(&self, difference: Difference) -> Result<Self, PageFault> {
        difference.check_len(self.nodes.len())?;
        let mut root = self.nodes.first().map(|node| node.key.clone());
        let mut held = self.held();
        let mut left = HashSet::with_capacity(difference.gone.len() + difference.moved.len());
        for key in difference.gone {
            held.remove(&key).ok_or(UNKNOWN)?;
            left.insert(key);
        }
        change(&mut held, difference.changed)?;
        let mut arrive = Vec::with_capacity(difference.new.len() + difference.moved.len());
        for moved in difference.moved {
            if !held.contains_key(&moved.key) {
                return Err(UNKNOWN);
            }
            left.insert(moved.key.clone());
            arrive.push((moved.key, moved.spot));
        }
        for new in difference.new {
            let node = Held {
                name: new.name,
                element: new.element,
                style: new.style,
                children: Vec::new(),
            };
            if held.insert(new.key.clone(), node).is_some() {
                return Err(PageFault::Unfit("something new was there before"));
            }
            arrive.push((new.key, new.spot));
        }
        if !left.is_empty() {
            for node in held.values_mut() {
                node.children.retain(|child| !left.contains(child));
            }
            root = root.filter(|root| !left.contains(root));
        }
        arrange(&mut held, &mut root, arrive)?;
        Self::check(listed(held, root)?)
    }

    fn held(&self) -> HashMap<String, Held> {
        let nodes = self.nodes.iter().map(|node| {
            let children = node.children.iter();
            let children = children.map(|child| self.nodes[*child as usize].key.clone());
            let held = Held {
                name: node.name.clone(),
                element: node.element.clone(),
                style: node.style.clone(),
                children: children.collect(),
            };
            (node.key.clone(), held)
        });
        nodes.collect()
    }
}

const UNKNOWN: PageFault = PageFault::Unfit("something in it is not there");

/// Makes what changed what it is now.
fn change(held: &mut HashMap<String, Held>, changed: Vec<Changed>) -> Result<(), PageFault> {
    let mut seen = HashSet::with_capacity(changed.len());
    for Changed {
        key,
        name,
        element,
        style,
    } in changed
    {
        if name.is_none() && element.is_none() && style.is_none() {
            return Err(PageFault::Unfit("something in it changed and did not"));
        }
        let node = held.get_mut(&key).ok_or(UNKNOWN)?;
        if let Some(name) = name {
            node.name = name;
        }
        if let Some(element) = element {
            node.element = element;
        }
        if let Some(style) = style {
            node.style = style;
        }
        if !seen.insert(key) {
            return Err(PageFault::Unfit("something in it changed twice"));
        }
    }
    Ok(())
}

/// Puts what arrives between what stayed.
fn arrange(
    held: &mut HashMap<String, Held>,
    root: &mut Option<String>,
    arrive: Vec<(String, Spot)>,
) -> Result<(), PageFault> {
    let mut by_parent: HashMap<String, Vec<(u32, String)>> = HashMap::new();
    for (key, spot) in arrive {
        match spot.parent {
            Some(parent) => {
                let arriving = by_parent.entry(parent).or_default();
                arriving.push((spot.index, key));
            }
            None if root.is_none() => *root = Some(key),
            None => return Err(PageFault::Unfit("the page would have two roots")),
        }
    }
    for (parent, mut arriving) in by_parent {
        let parent = held.get_mut(&parent).ok_or(UNKNOWN)?;
        arriving.sort_unstable_by_key(|(index, _)| *index);
        let mut stayed = VecDeque::from(std::mem::take(&mut parent.children));
        for (index, key) in arriving {
            let index = usize::try_from(index).unwrap_or(usize::MAX);
            let before = index.checked_sub(parent.children.len());
            let before = before.filter(|before| *before <= stayed.len());
            let before = before.ok_or(PageFault::Unfit("a place in it is not there"))?;
            parent.children.extend(stayed.drain(..before));
            parent.children.push(key);
        }
        parent.children.extend(stayed);
    }
    Ok(())
}

/// The list of a page, in the order of the tree.
fn listed(mut held: HashMap<String, Held>, root: Option<String>) -> Result<Vec<Node>, PageFault> {
    let mut nodes: Vec<Node> = Vec::with_capacity(held.len());
    // Each with the place of its parent. Those that come next are at the end.
    let mut next: Vec<(String, Option<usize>)> = root.into_iter().map(|key| (key, None)).collect();
    while let Some((key, parent)) = next.pop() {
        // Whoever was listed is not there a second time, so this ends.
        let node = held.remove(&key).ok_or(UNKNOWN)?;
        let place = nodes.len();
        if let Some(parent) = parent {
            let place = u32::try_from(place).unwrap_or(u32::MAX);
            nodes[parent].children.push(place);
        }
        let children = node.children.into_iter().rev();
        next.extend(children.map(|child| (child, Some(place))));
        nodes.push(Node {
            key,
            name: node.name,
            element: node.element,
            style: node.style,
            children: Vec::new(),
        });
    }
    if held.is_empty() {
        Ok(nodes)
    } else {
        Err(PageFault::Unfit("something is left that lies nowhere"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_row_that_rises_is_found() {
        let rows: [(&[u32], usize); 6] = [
            (&[], 0),
            (&[7], 1),
            (&[0, 1, 2, 3], 4),
            (&[3, 2, 1, 0], 1),
            // The last came to the front.
            (&[3, 0, 1, 2], 3),
            (&[2, 5, 3, 7, 1, 4, 6, 0], 4),
        ];
        for (numbers, length) in rows {
            let mut row = longest_rise(numbers);
            row.reverse();
            assert_eq!(row.len(), length, "{numbers:?}");
            assert!(row.is_sorted_by(|a, b| a < b && numbers[*a] < numbers[*b]));
        }
    }
}
