//! What differs between two pages: exactly what changed, and the newer page
//! again when it is applied to the older one.

use std::collections::BTreeSet;

use parties_plugin_api::limits::MAX_PAGE_NODES;
use parties_plugin_api::page::{
    Changed, Difference, Element, Moved, New, Node, Page, PageFault, Shadow, Spot, Style,
};
use proptest::prelude::*;

use crate::pages::{label, node, plain};

/// A page of a root and what lies in it, each a key and what lies in that.
fn page(children: &[(&str, &[&str])]) -> Page {
    let mut nodes = vec![node("root", Element::Column, &[])];
    for (key, inner) in children {
        let place = u32::try_from(nodes.len()).expect("few");
        nodes[0].children.push(place);
        let inner_places: Vec<_> = (place + 1..).take(inner.len()).collect();
        nodes.push(node(key, Element::Row, &inner_places));
        nodes.extend(inner.iter().map(|key| node(key, Element::Row, &[])));
    }
    Page::check(nodes).expect("a page")
}

fn spot(parent: &str, index: u32) -> Spot {
    Spot {
        parent: Some(parent.to_owned()),
        index,
    }
}

fn moved(key: &str, parent: &str, index: u32) -> Moved {
    Moved {
        key: key.to_owned(),
        spot: spot(parent, index),
    }
}

#[test]
fn only_what_moved_has_moved() {
    let before = page(&[("a", &[]), ("b", &[]), ("c", &[]), ("d", &["e"])]);
    let cases: [(Page, Vec<Moved>, Vec<&str>); 4] = [
        // The last came to the front, and the others made room.
        (
            page(&[("d", &["e"]), ("a", &[]), ("b", &[]), ("c", &[])]),
            vec![moved("d", "root", 0)],
            vec![],
        ),
        // The first went to the end.
        (
            page(&[("b", &[]), ("c", &[]), ("d", &["e"]), ("a", &[])]),
            vec![moved("a", "root", 3)],
            vec![],
        ),
        // Into another node.
        (
            page(&[("a", &[]), ("b", &["e"]), ("c", &[]), ("d", &[])]),
            vec![moved("e", "b", 0)],
            vec![],
        ),
        // One is gone; those behind it did nothing.
        (
            page(&[("b", &[]), ("c", &[]), ("d", &["e"])]),
            vec![],
            vec!["a"],
        ),
    ];
    for (after, moved, gone) in cases {
        let difference = Difference::between(&before, &after);
        let expected = Difference {
            gone: gone.into_iter().map(str::to_owned).collect(),
            moved,
            ..Difference::default()
        };
        assert_eq!(difference, expected);
        assert_eq!(before.apply(difference).as_ref(), Ok(&after));
    }
}

#[test]
fn a_node_that_changed_says_what_of_it() {
    let nodes = |text: &str, gap: f32| {
        let mut text = node("text", label(plain(text)), &[]);
        text.style.gap = gap;
        vec![node("root", Element::Column, &[1]), text]
    };
    let check = |nodes| Page::check(nodes).expect("a page");
    let before = check(nodes("one", 0.0));
    let changed = |element: Option<Element>, style: Option<Style>| Difference {
        changed: vec![Changed {
            key: "text".to_owned(),
            name: None,
            element,
            style,
        }],
        ..Difference::default()
    };
    let wider = Style {
        gap: 1.0,
        ..Style::default()
    };
    let two = label(plain("two"));
    for (after, expected) in [
        (nodes("one", 0.0), Difference::default()),
        (nodes("two", 0.0), changed(Some(two.clone()), None)),
        (nodes("one", 1.0), changed(None, Some(wider.clone()))),
        (nodes("two", 1.0), changed(Some(two), Some(wider))),
    ] {
        let after = check(after);
        let difference = Difference::between(&before, &after);
        assert_eq!(difference, expected);
        assert_eq!(before.apply(difference).as_ref(), Ok(&after));
    }
}

#[test]
fn the_first_page_is_all_new() {
    let first = page(&[("a", &["b"])]);
    let difference = Difference::between(&Page::default(), &first);
    let keys: Vec<_> = difference.new.iter().map(|new| new.key.as_str()).collect();
    assert_eq!(keys, ["root", "a", "b"]);
    assert_eq!(difference.new[0].spot.parent, None);
    assert_eq!(Page::default().apply(difference), Ok(first));
}

#[test]
fn a_difference_of_another_page_is_refused() {
    let page = page(&[("a", &["b"]), ("c", &[])]);
    let new = |key: &str, spot: Spot| New {
        key: key.to_owned(),
        spot,
        name: None,
        element: Element::Row,
        style: Style::default(),
    };
    let root = Spot {
        parent: None,
        index: 0,
    };
    let none = Difference::default;
    let faults = [
        Difference {
            gone: vec!["x".to_owned()],
            ..none()
        },
        // What lay in it is left.
        Difference {
            gone: vec!["a".to_owned()],
            ..none()
        },
        Difference {
            moved: vec![moved("x", "root", 0)],
            ..none()
        },
        Difference {
            moved: vec![moved("c", "x", 0)],
            ..none()
        },
        // One place further than there are any.
        Difference {
            moved: vec![moved("c", "a", 2)],
            ..none()
        },
        Difference {
            moved: vec![moved("c", "a", u32::MAX)],
            ..none()
        },
        // Two at the same place, and one twice.
        Difference {
            moved: vec![moved("b", "root", 0), moved("c", "root", 0)],
            ..none()
        },
        Difference {
            moved: vec![moved("c", "a", 0), moved("c", "root", 0)],
            ..none()
        },
        // Into itself.
        Difference {
            moved: vec![moved("a", "b", 0)],
            ..none()
        },
        Difference {
            new: vec![new("a", spot("root", 0))],
            ..none()
        },
        Difference {
            new: vec![new("x", root)],
            ..none()
        },
        Difference {
            changed: vec![Changed {
                key: "x".to_owned(),
                name: None,
                element: None,
                style: Some(Style::default()),
            }],
            ..none()
        },
    ];
    for difference in faults {
        let refused = page.apply(difference.clone());
        let is_unfit = matches!(refused, Err(PageFault::Unfit(_)));
        assert!(is_unfit, "{difference:?}: {refused:?}");
    }
}

#[test]
fn what_a_difference_makes_is_held_to_the_rules() {
    let page = page(&[]);
    let more = |count: usize| Difference {
        new: (0..u32::try_from(count).expect("few"))
            .map(|index| New {
                key: index.to_string(),
                spot: spot("root", index),
                name: None,
                element: Element::Divider,
                style: Style::default(),
            })
            .collect(),
        ..Difference::default()
    };
    assert!(page.apply(more(MAX_PAGE_NODES - 1)).is_ok());
    let fault = PageFault::TooManyNodes(MAX_PAGE_NODES + 1);
    assert_eq!(page.apply(more(MAX_PAGE_NODES)), Err(fault));
}

#[test]
fn a_difference_says_each_thing_once_and_no_more_than_there_is() {
    let page = page(&[("a", &[]), ("b", &[])]);
    let changed = |keys: &[&str], style: Option<Style>| Difference {
        changed: keys
            .iter()
            .map(|key| Changed {
                key: (*key).to_owned(),
                name: None,
                element: None,
                style: style.clone(),
            })
            .collect(),
        ..Difference::default()
    };
    let some = || Some(Style::default());
    assert!(page.apply(changed(&["a", "b"], some())).is_ok());
    let twice = page.apply(changed(&["a", "a"], some()));
    let nothing = page.apply(changed(&["a"], None));
    assert!(matches!(twice, Err(PageFault::Unfit(_))), "{twice:?}");
    assert!(matches!(nothing, Err(PageFault::Unfit(_))), "{nothing:?}");

    // Before anything of it is looked at: the keys are not there either.
    let keys = ["x"; 4];
    let too_much = page.apply(changed(&keys, some()));
    let one_node = |key: &str, index: u32| New {
        key: key.to_owned(),
        spot: spot("root", index),
        name: None,
        element: Element::Row,
        style: Style::default(),
    };
    for difference in [
        Difference {
            gone: keys.map(str::to_owned).to_vec(),
            ..Difference::default()
        },
        Difference {
            moved: keys.map(|key| moved(key, "root", 0)).to_vec(),
            ..Difference::default()
        },
        // Whoever is gone has not moved.
        Difference {
            gone: vec!["x".to_owned(); 2],
            moved: vec![moved("x", "root", 0); 2],
            ..Difference::default()
        },
        Difference {
            new: vec![one_node("a", 0); MAX_PAGE_NODES + 1],
            ..Difference::default()
        },
    ] {
        assert_eq!(page.apply(difference), too_much);
    }
    let unknown = page.apply(changed(&["x"], some()));
    assert_ne!(unknown, too_much);
}

/// Any page out of a few keys, so that two of them have many in common.
fn any_page() -> impl Strategy<Value = Page> {
    let keys: Vec<u8> = (0..24).collect();
    let keys = proptest::sample::subsequence(keys, 1..24).prop_shuffle();
    keys.prop_flat_map(|keys| {
        let count = keys.len();
        let looks = proptest::collection::vec((any::<prop::sample::Index>(), 0..4_u8), count);
        (Just(keys), looks).prop_map(|(keys, looks)| tree(&keys, &looks))
    })
}

fn tree(keys: &[u8], looks: &[(prop::sample::Index, u8)]) -> Page {
    let mut nodes: Vec<Node> = Vec::new();
    for (key, (parent, look)) in keys.iter().zip(looks) {
        let place = u32::try_from(nodes.len()).expect("few");
        if place > 0 {
            nodes[parent.index(place as usize)].children.push(place);
        }
        let mut next = node(&key.to_string(), Element::Column, &[]);
        match look {
            0 => {}
            1 => next.element = Element::Row,
            2 => next.style.shadow = Some(Shadow::Small),
            _ => next.name = Some(plain("a")),
        }
        nodes.push(next);
    }
    Page::check(nodes).expect("a page")
}

/// Each key with that of its parent.
fn lies(page: &Page) -> BTreeSet<(String, Option<String>)> {
    let nodes = page.nodes();
    let children = nodes.iter().flat_map(|parent| {
        let inner = parent.children.iter();
        inner.map(|child| (nodes[*child as usize].key.clone(), Some(parent.key.clone())))
    });
    children.chain([(nodes[0].key.clone(), None)]).collect()
}

proptest! {
    #[test]
    fn a_difference_makes_the_newer_page_of_the_older(old in any_page(), new in any_page()) {
        let difference = Difference::between(&old, &new);
        prop_assert_eq!(&old.apply(difference.clone()).expect("it fits"), &new);
        prop_assert!(Difference::between(&new, &new).is_empty());

        // Nothing is in it that did not change.
        let find = |page: &Page, key: &str| page.nodes().iter().find(|node| node.key == key).cloned();
        for key in &difference.gone {
            prop_assert!(find(&old, key).is_some() && find(&new, key).is_none());
        }
        for one in &difference.new {
            prop_assert!(find(&old, &one.key).is_none() && find(&new, &one.key).is_some());
        }
        for one in &difference.changed {
            let (before, after) = (find(&old, &one.key), find(&new, &one.key));
            let (before, after) = before.zip(after).expect("in both");
            prop_assert_eq!(one.name.is_some(), before.name != after.name);
            prop_assert_eq!(one.element.is_some(), before.element != after.element);
            prop_assert_eq!(one.style.is_some(), before.style != after.style);
            prop_assert!(one.name.is_some() || one.element.is_some() || one.style.is_some());
        }
        // Whoever has another parent has moved. The rest of those that did only
        // changed their order, of which the longest row stays.
        let (before, after) = (lies(&old), lies(&new));
        let has_moved: BTreeSet<_> = difference.moved.iter().map(|one| one.key.clone()).collect();
        for (key, parent) in &after {
            let was_there = find(&old, key).is_some();
            let stayed = before.contains(&(key.clone(), parent.clone()));
            if was_there && !stayed {
                prop_assert!(has_moved.contains(key));
            }
        }
    }
}
