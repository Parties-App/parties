//! The bell itself. It hangs in every room at once.

use parties_plugin::server::{Event, EventOf, Party, ServerPart};
use parties_plugin::text::timed;

use crate::{Bell, BellTalk, Ring};

/// The name of the file the bell is kept in.
const FILE: &str = "bell";
pub const SWINGS_MS: u64 = 3000;

pub struct Server {
    bell: Bell,
}

impl ServerPart for Server {
    type Talk = BellTalk;
    /// There is one: the bell hangs still again.
    type Alarm = ();

    fn start(party: &mut Party<Self>) -> parties_plugin::Result<Self> {
        let mut bell: Bell = party.load(FILE)?.unwrap_or_default();
        bell.swings = None;
        Ok(Self { bell })
    }

    async fn hear(
        &mut self,
        event: EventOf<Self>,
        party: &mut Party<Self>,
    ) -> parties_plugin::Result {
        match event {
            Event::ViewOpened(view) => party.send(view.id, &self.bell)?,
            Event::Message(view, Ring) if self.bell.swings.is_none() => {
                let now = party.now();
                self.bell.rung += 1;
                self.bell.last = Some(view.member.id);
                self.bell.swings = Some(timed(now, now + SWINGS_MS));
                party.save(FILE, &self.bell)?;
                party.wake_at((), now + SWINGS_MS)?;
                self.tell(party)?;
            }
            Event::Alarm(()) => {
                self.bell.swings = None;
                self.tell(party)?;
            }
            _ => {}
        }
        Ok(())
    }
}

impl Server {
    fn tell(&self, party: &Party<Self>) -> parties_plugin::Result {
        for activity in party.activities() {
            party.send_all(activity.id, &self.bell)?;
        }
        Ok(())
    }
}
