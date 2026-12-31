//! What a plugin is told of the party, at the moment it happens there.

use std::sync::Weak;
use std::time::Instant;

use super::{Inbox, Shared};
use crate::queues::Busy;
use crate::world::{Activity, ActivityId, Command, Passage};

/// Tells a plugin what happens in the party. It waits for nobody, and keeps
/// nothing of a run that is over.
#[derive(Clone)]
pub struct Line(pub(super) Weak<Shared>);

impl Line {
    /// Somebody came or went, in a channel the plugin is on for. More than it
    /// has room for is kept as where each is now
    /// ([`MAX_EVENTS`](crate::limits::MAX_EVENTS)), and beyond
    /// [`MAX_LATE_PEOPLE`](crate::limits::MAX_LATE_PEOPLE) it is told to ask
    /// who is where.
    pub fn passed(&self, passage: Passage) {
        if let Some(shared) = self.0.upgrade() {
            shared.tell(|inbox, now| inbox.queues.passed(passage, now));
        }
    }

    /// An activity began, or was there before this run (`resumed`). The plugin
    /// hears of its start and of its end, however short it is.
    ///
    /// # Errors
    ///
    /// When there are 64 already, one has this number, the ends of too many
    /// wait for the plugin ([`MAX_ENDS_UNHEARD`](crate::limits::MAX_ENDS_UNHEARD)),
    /// or it has ended.
    pub fn activity_started(&self, activity: Activity) -> Result<(), Busy> {
        let shared = self.0.upgrade().ok_or(Busy)?;
        shared.tell(|inbox, now| inbox.activity_started(activity, now))
    }

    /// An activity is over. Its pages close with it, and its sound ends.
    pub fn activity_ended(&self, activity: ActivityId) {
        let Some(shared) = self.0.upgrade() else {
            return;
        };
        shared.tell(|inbox, now| {
            let Some(views) = inbox.stage.end(activity) else {
                return;
            };
            for view in views {
                inbox.queues.view_closed(view, now);
            }
            if let Some(end) = inbox.sounds.cut_off(activity) {
                inbox.queues.sound_ended(end, now);
            }
            inbox.queues.activity_ended(activity, now);
        });
        shared.due.notify_one();
    }

    /// Somebody gave a command of the plugin. What became of it is told with
    /// [`World::command_answered`](crate::World::command_answered), in ten
    /// seconds or little more.
    ///
    /// # Errors
    ///
    /// When too much waits for the plugin, too many commands have no answer,
    /// one of them has this number, or the plugin has ended.
    pub fn command(&self, command: Command) -> Result<(), Busy> {
        let shared = self.0.upgrade().ok_or(Busy)?;
        shared.tell(|inbox, now| {
            let id = command.id;
            inbox.commands.check(id)?;
            inbox.queues.command(command, now)?;
            inbox.commands.begin(id, now);
            Ok(())
        })?;
        shared.due.notify_one();
        Ok(())
    }
}

impl Inbox {
    /// What the plugin is not told of is not on the stage either.
    fn activity_started(&mut self, activity: Activity, now: Instant) -> Result<(), Busy> {
        let id = activity.id;
        if !self.stage.start(id) {
            return Err(Busy);
        }
        let told = self.queues.activity_started(activity, now);
        if told.is_err() {
            self.stage.end(id);
        }
        told
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::commands::Commands;
    use crate::limits::MAX_ENDS_UNHEARD;
    use crate::memory::Memory;
    use crate::queues::Queues;
    use crate::sounds::Sounds;
    use crate::stage::Stage;

    /// Else a few refusals would leave no room for any activity.
    #[test]
    fn an_activity_that_did_not_begin_takes_no_place() {
        let now = Instant::now();
        let mut inbox = Inbox {
            queues: Queues::new(now),
            stage: Stage::new(Arc::new(Memory::new(0)), now),
            sounds: Sounds::default(),
            commands: Commands::default(),
            reader: None,
            stop_at: None,
            abandoned: false,
        };
        let new = |id| Activity {
            id,
            channel: 1,
            started_by: 1,
            resumed: false,
        };
        for id in 0..MAX_ENDS_UNHEARD as u64 {
            inbox.activity_started(new(id), now).expect("room");
            inbox.stage.end(id);
            inbox.queues.activity_ended(id, now);
        }
        for id in 100..300 {
            assert_eq!(inbox.activity_started(new(id), now), Err(Busy));
        }
        while inbox.queues.take(now).is_some() {}
        assert_eq!(inbox.activity_started(new(100), now), Ok(()));
    }
}
