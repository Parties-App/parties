//! The server part: a table for every activity. It brings the table what
//! happens in the party, and the pages and the file what came of it.

mod deck;
mod files;
mod presses;

use std::collections::BTreeMap;

use parties_plugin::server::{Event, EventOf, Party, ServerPart};
use parties_plugin::text::Message;
use parties_plugin::{ActivityId, SendError, ViewId};

use crate::settings::Settings;
use crate::table::Table;
use crate::talk::PokerTalk;
pub use deck::{Dealer, Shuffled};
pub use files::{CLEANED_AFTER_MS, name};
use presses::Presses;
#[cfg(test)]
pub use presses::{MAX_PRESSES, PRESSES_MS};

/// `D` is where the cards come from; only a test gives another.
pub struct Server<D = Shuffled> {
    settings: Settings,
    rooms: BTreeMap<ActivityId, Room>,
    presses: Presses,
    dealer: D,
}

/// The table of an activity.
pub struct Room {
    pub table: Table,
    /// The line under the channel, as it was set last.
    line: Option<Message>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Alarm {
    /// Something happens at a table by itself.
    Table(ActivityId),
    /// The files of activities that are no more go.
    CleanUp,
}

impl<D: Dealer> ServerPart for Server<D> {
    type Talk = PokerTalk;
    type Alarm = Alarm;

    fn start(party: &mut Party<Self>) -> parties_plugin::Result<Self> {
        party.wake_at(Alarm::CleanUp, party.now() + CLEANED_AFTER_MS)?;
        Ok(Self {
            settings: Settings::default(),
            rooms: BTreeMap::new(),
            presses: Presses::default(),
            dealer: D::default(),
        })
    }

    async fn hear(
        &mut self,
        event: EventOf<Self>,
        party: &mut Party<Self>,
    ) -> parties_plugin::Result {
        let now = party.now();
        match event {
            Event::Configured => self.configure(party),
            Event::ActivityStarted(activity) => {
                // What is wrong with a file is told when the table stands.
                let (session, fault) = files::session(party, &activity);
                let table = Table::new(session, self.settings.clone(), now);
                let room = Room { table, line: None };
                self.rooms.insert(activity.id, room);
                self.follow(activity.id, None, party).and(fault)
            }
            Event::ActivityEnded(activity) => {
                self.rooms.remove(&activity.id);
                party.forget(&Alarm::Table(activity.id));
                files::remove(party, activity.id)
            }
            Event::ViewOpened(view) => {
                self.at(view.activity, |table| {
                    table.opened(view.id, view.member.id, now)
                });
                self.follow(view.activity, Some(view.id), party)
            }
            Event::ViewClosed(view) => {
                self.at(view.activity, |table| table.closed(view.id, now));
                self.follow(view.activity, None, party)
            }
            // The server part answers somebody who presses all the time no more
            // than it listens to them.
            Event::Message(view, press) if self.presses.count(view.member.id, now) => {
                self.at(view.activity, |table| {
                    table.press(view.member.id, press, now)
                });
                self.follow(view.activity, Some(view.id), party)
            }
            Event::Garbled(view, _) if self.presses.count(view.member.id, now) => {
                self.follow(view.activity, Some(view.id), party)
            }
            Event::Alarm(Alarm::Table(id)) => {
                let Some(room) = self.rooms.get_mut(&id) else {
                    return Ok(());
                };
                let dealer = &mut self.dealer;
                let shuffle = || dealer.deck(&mut |bytes| party.fill_random(bytes));
                let dealt = room.table.wake(now, shuffle);
                let followed = self.follow(id, None, party);
                followed.and(dealt.map_err(Into::into))
            }
            Event::Alarm(Alarm::CleanUp) => files::clean_up(party),
            Event::Stopping => self.keep_all(party),
            _ => Ok(()),
        }
    }
}

impl<D: Dealer> Server<D> {
    fn configure(&mut self, party: &mut Party<Self>) -> parties_plugin::Result {
        self.settings = Settings::read(|key| party.setting(key));
        let rooms: Vec<_> = self.rooms.keys().copied().collect();
        let mut done = Ok(());
        for id in rooms {
            let settings = self.settings.clone();
            self.at(id, |table| table.set_settings(settings, party.now()));
            // What goes wrong at one table keeps nothing from the others.
            done = self.follow(id, None, party).and(done);
        }
        done
    }

    fn at(&mut self, id: ActivityId, act: impl FnOnce(&mut Table)) {
        if let Some(room) = self.rooms.get_mut(&id) {
            act(&mut room.table);
        }
    }

    #[cfg(test)]
    pub fn room(&self, id: ActivityId) -> Option<&Room> {
        self.rooms.get(&id)
    }

    /// Keeps, tells and asks for whatever came of an event at this table.
    /// `asked` is a page that is told in any case: it was opened just now, or
    /// waits for what came of a press.
    ///
    /// A file that cannot be written stops nobody from playing. It is tried
    /// again with the next change, and the log has the reason.
    fn follow(
        &mut self,
        id: ActivityId,
        asked: Option<ViewId>,
        party: &mut Party<Self>,
    ) -> parties_plugin::Result {
        let Some(room) = self.rooms.get_mut(&id) else {
            return Ok(());
        };
        let kept = room.keep(id, party);
        let told = room.tell(asked, party);
        room.set_line(id, party);
        match room.table.next_moment() {
            // Never at once: alarms that are due keep every other event away.
            Some(moment) => party.wake_at(Alarm::Table(id), moment.max(party.now() + 1))?,
            None => {
                party.forget(&Alarm::Table(id));
            }
        }
        kept.and(told)
    }

    fn keep_all(&mut self, party: &Party<Self>) -> parties_plugin::Result {
        let kept = self
            .rooms
            .iter_mut()
            .map(|(id, room)| room.keep(*id, party));
        kept.fold(Ok(()), parties_plugin::Result::and)
    }
}

impl Room {
    fn keep<D: Dealer>(
        &mut self,
        id: ActivityId,
        party: &Party<Server<D>>,
    ) -> parties_plugin::Result {
        let Some(session) = self.table.take_unsaved() else {
            return Ok(());
        };
        let kept = party.save(&name(id), &session);
        if kept.is_err() {
            self.table.is_not_saved();
        }
        Ok(kept?)
    }

    fn tell<D: Dealer>(
        &mut self,
        asked: Option<ViewId>,
        party: &Party<Server<D>>,
    ) -> parties_plugin::Result {
        let now = party.now();
        let is_due = self.table.is_news_due(now);
        if !is_due && asked.is_none() {
            return Ok(());
        }
        let telling = self.table.telling(now);
        let mut told = Ok(());
        for (page, member) in self.table.pages() {
            if !is_due && asked != Some(page) {
                continue;
            }
            match party.send(page, &telling.to(member)) {
                // That it is closed is on its way to here.
                Ok(()) | Err(SendError::Closed) => {}
                Err(error) => told = Err(error.into()),
            }
        }
        if is_due {
            self.table.told(now);
        }
        told
    }

    fn set_line<D: Dealer>(&mut self, id: ActivityId, party: &Party<Server<D>>) {
        let line = self.table.line();
        if self.line.as_ref() != Some(&line) {
            party.set_status(id, line.clone(), None);
            self.line = Some(line);
        }
    }
}
