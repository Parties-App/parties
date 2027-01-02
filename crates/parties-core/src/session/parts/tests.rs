use std::sync::Weak;

use tokio::sync::{broadcast, mpsc};

use super::*;
use crate::engine::SessionId;
use crate::parts::PartStore;
use crate::pictures::PictureStore;
use crate::session::{ChannelBinding, Command, SessionHandle, SessionReader};
use crate::state::SessionState;

impl SessionHandle {
    /// A session that stands so, for as long as the test does not say another
    /// thing, and of which nothing is asked but parts: this answers for them.
    pub(crate) fn that_gives(
        state: SessionState,
        mut gives: impl FnMut(PartKind) -> Result<PartTicket, PartError> + Send + 'static,
    ) -> (Self, watch::Sender<Arc<SessionState>>) {
        let (stands, snapshots) = watch::channel(Arc::new(state));
        let changes = broadcast::channel(1).1;
        let nothing = watch::channel(Arc::default()).1;
        let reader = SessionReader::new(
            snapshots,
            changes,
            watch::channel(Default::default()).1,
            watch::channel(Default::default()).1,
            watch::channel(Arc::default()).1,
            nothing,
        );
        let (commands, mut asked) = mpsc::channel(1);
        tokio::spawn(async move {
            while let Some(Command::Part(ask)) = asked.recv().await {
                let _ = ask.reply.send(gives(ask.kind));
            }
        });
        let session = Self {
            id: SessionId(1),
            commands,
            reader,
            pictures: Arc::new(PictureStore::new(None)),
            binding: ChannelBinding::of(None),
            plugin_lists: Default::default(),
            shared: Weak::new(),
        };
        (session, stands)
    }
}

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
        slot: parts
            .slots
            .take(&slots, "b", PartKind::Code)
            .expect("a slot"),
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
