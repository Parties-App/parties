use super::*;
use crate::parts::PartStore;

fn name(plugin: &str, kind: PartKind) -> PartName {
    PartName {
        plugin: plugin.to_owned(),
        kind,
        sha512: [1; 64],
    }
}

#[test]
fn what_a_caller_waits_for_comes_before_the_faces() {
    let now = Instant::now();
    let mut parts = Parts::default();
    assert_eq!(parts.next(true, now), None);
    parts.faces.insert(name("a", PartKind::Face));
    parts.faces.insert(name("b", PartKind::Face));
    let (outcome, waiting) = watch::channel(None);
    let slots = PartStore::default().slots;
    let asked = Asked {
        outcome: Arc::new(outcome),
        received: Arc::default(),
        slot: PartSlot::take(&parts.slots, &slots, PartKind::Code).expect("a slot"),
    };
    parts.asked.insert(name("b", PartKind::Code), asked);
    assert_eq!(parts.next(true, now), Some(name("b", PartKind::Code)));
    // Without a connection what is not kept waits, and the others are looked
    // for.
    parts.absent.insert(name("b", PartKind::Code));
    assert_eq!(parts.next(false, now), Some(name("a", PartKind::Face)));
    let failed = name("a", PartKind::Face);
    parts.waits.has_failed(&failed, &PartError::TooSlow, now);
    assert_eq!(parts.next(false, now), Some(name("b", PartKind::Face)));
    let again = parts.next_try(now).expect("it is tried again");
    assert_eq!(parts.next(false, again), Some(name("a", PartKind::Face)));
    drop(waiting);
    parts.forget_unwanted();
    assert!(parts.asked.is_empty());
}
