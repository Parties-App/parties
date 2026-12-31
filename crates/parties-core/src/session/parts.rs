//! The parts of plugins a session fetches
//! (`docs/architecture/21-plugins.md` section 7).
//!
//! The session knows which parts there are: those the server names of the
//! plugins that run. It wants every face, and of the rest what callers wait
//! for. One part is on its way at a time ([`work`]), as a step among those of
//! the transfers, and after everything else that needs a file stream. It has
//! ended, also when nobody wants it any more, before the next begins.
//!
//! A part is looked for where it may be kept, on disk or in memory, with or
//! without a connection. Only one that is not there is fetched.

mod shelf;
mod waits;
mod work;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Weak};

use parties_proto::v2::{Plugin, PluginPart};
use tokio::sync::{oneshot, watch};
use tokio::time::{Instant, sleep_until};

use self::shelf::Shelf;
use self::waits::{Waits, is_final};
pub(super) use self::work::PartEnd;
use self::work::{Found, Keeper, Reading, Wanted, Work};
use super::task::SessionTask;
use super::transfers::WorkerOutput;
use super::wire::Live;
use super::{Command, SessionHandle};
use crate::parts::{
    Outcome, PartError, PartKind, PartName, PartRequest, PartSlot, PartSlots, PartTicket,
    PluginAssets, PluginCode, SessionSlots, Unpacked,
};
use crate::state::Change;
use crate::transfer::worker::Hash;

/// A caller asks for a part.
pub(crate) struct PartAsk {
    plugin: String,
    kind: PartKind,
    reply: oneshot::Sender<Result<PartTicket, PartError>>,
}

/// The parts a session knows of, wants and has.
#[derive(Default)]
pub(super) struct Parts {
    /// The session is over for good: nothing is looked for any more.
    over: bool,
    /// The plugins `named` was made of. They are compared by address, for this
    /// is looked at after every input.
    seen: Option<Arc<BTreeMap<String, Arc<Plugin>>>>,
    /// The parts the server names now, with their length: at most three of each
    /// plugin.
    named: BTreeMap<PartName, u64>,
    /// The plugins that do not run and whose face stays, because they have an
    /// activity: one that is updated stops first.
    stays: BTreeSet<String>,
    /// The faces that are not in the state yet.
    faces: BTreeSet<PartName>,
    /// The faces that were in the state and are not now.
    shelf: Shelf,
    /// What callers wait for.
    asked: BTreeMap<PartName, Asked>,
    /// What callers got and may still have, to give it to others who ask.
    handed_out: BTreeMap<PartName, HandedOut>,
    /// How much of what callers wait for, or have something of, may be in use:
    /// also of parts that are not named any more.
    slots: SessionSlots,
    /// What is not looked for or fetched yet.
    waits: Waits,
    /// The parts that were looked for and are not kept. Of those the server
    /// names.
    absent: BTreeSet<PartName>,
    running: Option<Running>,
    /// When a task wakes the session for a part that is to be tried again.
    wakes_at: Option<Instant>,
}

struct Asked {
    outcome: Arc<watch::Sender<Outcome>>,
    received: Arc<AtomicU64>,
    slot: Arc<PartSlot>,
}

/// A part that is in use somewhere. The session does not keep it alive.
enum HandedOut {
    Assets(Weak<PluginAssets>),
    Code(Weak<PluginCode>),
}

impl HandedOut {
    fn of(part: &Unpacked) -> Option<Self> {
        match part {
            Unpacked::Face(_) => None,
            Unpacked::Assets(assets) => Some(Self::Assets(Arc::downgrade(assets))),
            Unpacked::Code(code) => Some(Self::Code(Arc::downgrade(code))),
        }
    }

    fn part(&self) -> Option<Unpacked> {
        match self {
            Self::Assets(assets) => assets.upgrade().map(Unpacked::Assets),
            Self::Code(code) => code.upgrade().map(Unpacked::Code),
        }
    }
}

struct Running {
    name: PartName,
    /// It uses a file stream.
    fetches: bool,
    /// Set when it is not wanted any more.
    stop: watch::Sender<bool>,
    /// That of the part it unpacks, if it is not a face.
    slot: Option<Weak<PartSlot>>,
}

impl SessionHandle {
    /// The pictures and sounds of a plugin that runs, for whoever opens a page
    /// of it. They are looked for in the cache and fetched if they are not
    /// there; [`PartRequest::ready`] waits for them.
    ///
    /// They stay in memory for as long as a caller has them, or the request
    /// they came with.
    ///
    /// # Errors
    ///
    /// [`PartError`], if it is known at once that they will not come.
    pub async fn plugin_assets(
        &self,
        plugin: &str,
    ) -> Result<PartRequest<PluginAssets>, PartError> {
        let ticket = self.ask_for_part(plugin, PartKind::Assets).await?;
        Ok(PartRequest::new(ticket, |part| match part {
            Unpacked::Assets(assets) => Some(assets),
            _ => None,
        }))
    }

    /// The program of the pages of a plugin that runs, otherwise as
    /// [`Self::plugin_assets`].
    ///
    /// # Errors
    ///
    /// [`PartError`], if it is known at once that it will not come.
    pub async fn plugin_code(&self, plugin: &str) -> Result<PartRequest<PluginCode>, PartError> {
        let ticket = self.ask_for_part(plugin, PartKind::Code).await?;
        Ok(PartRequest::new(ticket, |part| match part {
            Unpacked::Code(code) => Some(code),
            _ => None,
        }))
    }

    async fn ask_for_part(&self, plugin: &str, kind: PartKind) -> Result<PartTicket, PartError> {
        let plugin = plugin.to_owned();
        let (reply, answer) = oneshot::channel();
        let ask = Command::Part(PartAsk {
            plugin,
            kind,
            reply,
        });
        let sent = self.commands.send(ask).await;
        sent.map_err(|_| PartError::Ended)?;
        answer.await.map_err(|_| PartError::Ended)?
    }
}

impl Parts {
    /// How many file streams they use right now.
    pub(super) fn streams(&self) -> usize {
        usize::from(self.running.as_ref().is_some_and(|running| running.fetches))
    }

    /// Nobody waits for a part any more, or has one. What is on its way finds
    /// out by itself.
    fn forget_unwanted(&mut self) {
        self.asked.retain(|_, asked| !asked.outcome.is_closed());
        self.handed_out.retain(|_, part| part.part().is_some());
    }

    /// The slot of a part somebody asks for anew: the one it has if it is being
    /// unpacked for somebody who does not wait any more.
    fn slot(&mut self, name: &PartName, of_all: &PartSlots) -> Option<Arc<PartSlot>> {
        let running = self
            .running
            .as_ref()
            .filter(|running| running.name == *name);
        let slot = running.and_then(|running| running.slot.as_ref()?.upgrade());
        slot.or_else(|| self.slots.take(of_all, &name.plugin, name.kind))
    }

    /// What the server names now changed: only that is wanted from here on.
    fn keep_named(&mut self) {
        let named = &self.named;
        self.absent.retain(|name| named.contains_key(name));
        self.handed_out.retain(|name, _| named.contains_key(name));
        self.asked.retain(|name, asked| {
            let stays = named.contains_key(name);
            if !stays {
                asked.outcome.send_replace(Some(Err(PartError::Replaced)));
            }
            stays
        });
        if let Some(running) = &self.running
            && !named.contains_key(&running.name)
        {
            running.stop.send_replace(true);
        }
    }

    /// When a face may be looked for, or fetched if it is not kept.
    fn face_at(&self, name: &PartName, now: Instant) -> Option<Instant> {
        self.waits.face_at(name, self.absent.contains(name), now)
    }

    /// The next part to look for or to fetch: one a caller waits for before the
    /// faces. Without `may_fetch` only one that was not looked for yet.
    fn next(&self, may_fetch: bool, now: Instant) -> Option<PartName> {
        let is_due = |name: &&PartName| self.face_at(name, now).is_some_and(|at| at <= now);
        let mut wanted = self.asked.keys().chain(self.faces.iter().filter(is_due));
        wanted
            .find(|name| may_fetch || !self.absent.contains(*name))
            .cloned()
    }

    /// When the next face may be tried that may not be now. One that may waits
    /// for a connection or a stream, and those wake the session themselves.
    fn next_try(&self, now: Instant) -> Option<Instant> {
        let faces = self.faces.iter();
        let times = faces.filter_map(|name| self.face_at(name, now));
        times.filter(|at| *at > now).min()
    }
}

/// The parts of a plugin with their length.
fn parts_of(plugin: &Plugin) -> impl Iterator<Item = (PartName, u64)> {
    let name = |kind, part: &Option<PluginPart>| {
        let part = part.as_ref()?;
        let sha512 = Hash::try_from(part.sha512.as_ref()).ok()?;
        let plugin = plugin.id.clone();
        let name = PartName {
            plugin,
            kind,
            sha512,
        };
        Some((name, part.size))
    };
    let parts = [
        name(PartKind::Face, &plugin.face),
        name(PartKind::Assets, &plugin.assets),
        name(PartKind::Code, &plugin.code),
    ];
    parts.into_iter().flatten()
}

impl SessionTask {
    pub(super) fn part_asked(&mut self, ask: PartAsk) {
        self.parts_look();
        let ticket = self.part_ticket(&ask.plugin, ask.kind);
        // Whoever asked may be gone, and then nobody waits for the part.
        let _ = ask.reply.send(ticket);
    }

    fn part_ticket(&mut self, plugin: &str, kind: PartKind) -> Result<PartTicket, PartError> {
        if self.parts.over {
            return Err(PartError::Ended);
        }
        if !self.state.plugins.offered {
            return Err(PartError::NotOffered);
        }
        let running = &self.state.plugins.running;
        let plugin = running.get(plugin).ok_or(PartError::NoSuchPlugin)?;
        let part = parts_of(plugin).find(|(name, _)| name.kind == kind);
        let (name, size) = part.ok_or(PartError::NoSuchPart)?;
        let max = kind.max_len();
        if size > max {
            return Err(PartError::TooLong { size, max });
        }
        let received = Arc::<AtomicU64>::default();
        if let Some(part) = self.parts.handed_out.get(&name).and_then(HandedOut::part) {
            return Ok(PartTicket {
                outcome: watch::channel(Some(Ok(part))).1,
                received,
                size,
            });
        }
        if let Some(asked) = self.parts.asked.get(&name) {
            return Ok(PartTicket {
                outcome: asked.outcome.subscribe(),
                received: Arc::clone(&asked.received),
                size,
            });
        }
        if let Some(error) = self.parts.waits.error(&name, Instant::now()) {
            return Err(error.clone());
        }
        self.parts.forget_unwanted();
        let of_all = &self.shared.pictures.parts.slots;
        let slot = self.parts.slot(&name, of_all).ok_or(PartError::TooMany)?;
        let (sender, outcome) = watch::channel(None);
        let asked = Asked {
            outcome: Arc::new(sender),
            received: Arc::clone(&received),
            slot,
        };
        self.parts.asked.insert(name, asked);
        Ok(PartTicket {
            outcome,
            received,
            size,
        })
    }

    /// Takes in which parts the server names. It is called after every input,
    /// and does something when the plugins changed, or while the face of one
    /// that does not run waits for its activities to end.
    fn parts_look(&mut self) {
        if self.parts.over {
            return;
        }
        let plugins = &mut self.state.plugins;
        let seen = self.parts.seen.as_ref();
        if self.parts.stays.is_empty()
            && seen.is_some_and(|seen| Arc::ptr_eq(seen, &plugins.running))
        {
            return;
        }
        let running = Arc::clone(&plugins.running);
        let has_activity = |plugin: &str| {
            let mut activities = plugins.activities.iter();
            activities.any(|(_, activity)| activity.plugin_id == plugin)
        };
        let stopped = plugins.faces.keys().filter(|id| !running.contains_key(*id));
        let stays: BTreeSet<String> = stopped.filter(|id| has_activity(id)).cloned().collect();
        let is_gone = |id: &String| !running.contains_key(id) && !stays.contains(id);
        let parts = &mut self.parts;
        let gone: Vec<_> = plugins
            .faces
            .keys()
            .filter(|id| is_gone(id))
            .cloned()
            .collect();
        let mut has_changed = !gone.is_empty();
        for id in gone {
            if let Some(face) = Arc::make_mut(&mut plugins.faces).remove(&id) {
                parts.shelf.put(id, face);
            }
        }
        parts.named = running.values().flat_map(|one| parts_of(one)).collect();
        let is_there = |name: &PartName| {
            let face = plugins.faces.get(&name.plugin);
            face.is_some_and(|face| *face.sha512() == name.sha512)
        };
        let faces = parts.named.keys();
        let faces = faces.filter(|name| name.kind == PartKind::Face && !is_there(name));
        parts.faces = faces.cloned().collect();
        let shelf = &mut parts.shelf;
        parts.faces.retain(|name| {
            let Some(face) = shelf.take(name) else {
                return true;
            };
            let faces = Arc::make_mut(&mut plugins.faces);
            if let Some(had) = faces.insert(name.plugin.clone(), face) {
                shelf.put(name.plugin.clone(), had);
            }
            has_changed = true;
            false
        });
        if has_changed {
            self.batch.push(Change::Plugins);
        }
        parts.stays = stays;
        parts.seen = Some(running);
        parts.keep_named();
        let hashes: BTreeSet<Hash> = parts.named.keys().map(|name| name.sha512).collect();
        let memory = &self.shared.pictures.parts.memory;
        memory.keep_only(self.id, |hash| hashes.contains(hash));
    }

    /// Starts on the next part, if none is on its way: where it may be kept
    /// with or without a connection, then at the server, on a file stream
    /// nothing else uses. The rest was given theirs before this is called.
    pub(super) fn parts_pump(&mut self, live: Option<&mut Live>) {
        self.parts_look();
        if self.parts.over || self.parts.running.is_some() {
            return;
        }
        self.parts.forget_unwanted();
        let live = live.filter(|live| live.connection.close_reason().is_none());
        let connection = live.filter(|_| self.has_free_stream());
        while let Some(name) = self.parts.next(connection.is_some(), Instant::now()) {
            let size = self.parts.named.get(&name).copied().unwrap_or_default();
            let max = name.kind.max_len();
            if size > max {
                self.part_ended(name, PartEnd::Failed(PartError::TooLong { size, max }));
                continue;
            }
            let fetches = self.parts.absent.contains(&name);
            let connection = connection.as_ref().filter(|_| fetches);
            self.part_starts(name, size, connection.map(|live| live.connection.clone()));
            return;
        }
        self.parts_wake();
    }

    fn part_starts(
        &mut self,
        name: PartName,
        size: u64,
        connection: Option<parties_transport::Connection>,
    ) {
        let fetches = connection.is_some();
        if name.kind == PartKind::Face {
            self.parts.waits.face_starts(fetches, Instant::now());
        }
        let asked = self.parts.asked.get(&name);
        let slot = asked.map(|asked| Arc::downgrade(&asked.slot));
        let (stop, stopped) = watch::channel(false);
        self.parts.running = Some(Running {
            name: name.clone(),
            fetches,
            stop,
            slot: slot.clone(),
        });
        let work = Work {
            size,
            patience: self.shared.config.part_timeout,
            connection,
            received: asked
                .map(|asked| Arc::clone(&asked.received))
                .unwrap_or_default(),
            wanted: Wanted {
                stopped,
                waiting: asked.map(|asked| Arc::clone(&asked.outcome)),
            },
            reading: Reading {
                name,
                slot,
                keeper: Keeper {
                    disk: self.kept(),
                    pictures: Arc::clone(&self.shared.pictures),
                    session: self.id,
                    platform: Arc::clone(&self.shared.platform),
                },
            },
        };
        self.transfers.workers.spawn(async move {
            let (name, end) = work.run().await;
            WorkerOutput::Part { name, end }
        });
    }

    /// Has the session look again when the next face may be tried.
    fn parts_wake(&mut self) {
        let Some(at) = self.parts.next_try(Instant::now()) else {
            return;
        };
        if self.parts.wakes_at.is_some_and(|wakes_at| wakes_at <= at) {
            return;
        }
        self.parts.wakes_at = Some(at);
        self.transfers.workers.spawn(async move {
            sleep_until(at).await;
            WorkerOutput::PartIsDue
        });
    }

    pub(super) fn part_is_due(&mut self) {
        self.parts.wakes_at = None;
    }

    /// The work on a part ended. The next begins with the next round.
    pub(super) fn part_ended(&mut self, name: PartName, end: PartEnd) {
        let parts = &mut self.parts;
        parts.running.take_if(|running| running.name == name);
        if let PartEnd::Failed(error) = &end {
            // Also of one that is not named now: it may be again.
            parts.waits.has_failed(&name, error, Instant::now());
        }
        if !parts.named.contains_key(&name) {
            // It was replaced meanwhile, and who waited knows.
            return;
        }
        match end {
            PartEnd::NotKept => {
                parts.absent.insert(name);
            }
            // Nothing is known about it: it is fetched on the next connection,
            // or not at all if nobody wants it any more.
            PartEnd::Lost | PartEnd::Stopped => {}
            PartEnd::Here(Found { part, not_on_disk }) => {
                parts.waits.has_come(&name);
                parts.absent.remove(&name);
                if let Some(bytes) = not_on_disk {
                    let memory = &self.shared.pictures.parts.memory;
                    memory.put(self.id, name.sha512, bytes);
                }
                if let Some(handed_out) = HandedOut::of(&part) {
                    parts.handed_out.insert(name.clone(), handed_out);
                }
                self.part_told(&name, Ok(part));
            }
            PartEnd::Failed(error) => self.part_told(&name, Err(error)),
        }
    }

    /// Says what became of a part: to those who wait for it, or in the state for
    /// a face.
    fn part_told(&mut self, name: &PartName, outcome: Result<Unpacked, PartError>) {
        if name.kind == PartKind::Face {
            let faces = &mut self.state.plugins.faces;
            let had = match outcome {
                Ok(Unpacked::Face(face)) => {
                    self.parts.faces.remove(name);
                    Arc::make_mut(faces).insert(name.plugin.clone(), face)
                }
                // This version will never have one, and what the one before says
                // is not true any more.
                Err(error) if is_final(&error) && faces.contains_key(&name.plugin) => {
                    Arc::make_mut(faces).remove(&name.plugin)
                }
                _ => return,
            };
            if let Some(had) = had {
                self.parts.shelf.put(name.plugin.clone(), had);
            }
            self.batch.push(Change::Plugins);
        } else if let Some(asked) = self.parts.asked.remove(name) {
            asked.outcome.send_replace(Some(outcome));
        }
    }

    /// The session is on a connection.
    pub(super) fn parts_connected(&mut self) {
        self.parts.over = false;
    }

    /// The session is over for good, or for as long as nobody asks it to come
    /// back: nothing of its plugins stays in memory.
    pub(super) fn parts_left(&mut self) {
        for asked in self.parts.asked.values() {
            asked.outcome.send_replace(Some(Err(PartError::Ended)));
        }
        if let Some(running) = &self.parts.running {
            running.stop.send_replace(true);
        }
        self.parts = Parts {
            over: true,
            // It ends by itself, and is waited for: it may have a stream.
            running: self.parts.running.take(),
            // What a caller has is in use, and what failed did so.
            slots: core::mem::take(&mut self.parts.slots),
            waits: core::mem::take(&mut self.parts.waits),
            ..Parts::default()
        };
        self.shared
            .pictures
            .parts
            .memory
            .keep_only(self.id, |_| false);
        if !self.state.plugins.faces.is_empty() {
            self.state.plugins.faces = Arc::default();
            self.batch.push(Change::Plugins);
        }
    }
}

#[cfg(test)]
mod tests;
