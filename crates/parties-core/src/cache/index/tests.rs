use super::super::seal::{FOLDER_LEN, FileName, NAME_LEN};
use super::*;

/// A day, in seconds: what the tests record a use after.
const DAY: u64 = 86_400;

/// A file by a mark. The upper half of the mark says which server it
/// is of, so the files of a test are of several.
fn hash(mark: u8) -> Entry {
    Entry {
        server: ServerFolder([mark >> 4; FOLDER_LEN]),
        name: FileName([mark; NAME_LEN]),
        kind: Kind::Picture,
    }
}

fn found(mark: u8, len: u64, recorded: u64) -> Found {
    Found {
        entry: hash(mark),
        len,
        recorded,
    }
}

/// A cache of nothing but pictures.
fn pictures(files: usize, bytes: u64, limit: u64) -> CacheUsage {
    CacheUsage {
        pictures: Kept { files, bytes },
        limit,
        ..CacheUsage::default()
    }
}

/// Admits and inserts, as a write that succeeds does.
fn store(index: &mut Index, mark: u8, len: u64, now: u64) -> Vec<Entry> {
    let gone = index.admit(&hash(mark), len, now).expect("admitted");
    index.insert(hash(mark), len, now);
    gone
}

#[test]
fn what_was_used_longest_ago_goes_first() {
    let mut index = Index::new(300, 100);
    assert!(store(&mut index, 1, 100, 10).is_empty());
    assert!(store(&mut index, 2, 100, 11).is_empty());
    assert!(store(&mut index, 3, 100, 12).is_empty());
    assert_eq!(index.usage(), pictures(3, 300, 300));
    // A read of the first makes the second the oldest.
    assert!(!index.touch(hash(1), 100, 13, DAY));
    assert_eq!(index.order(), [hash(2), hash(3), hash(1)]);
    assert_eq!(store(&mut index, 4, 100, 14), [hash(2)]);
    // A longer file takes as many as it needs, oldest first.
    assert_eq!(store(&mut index, 5, 250, 15), [hash(3), hash(1), hash(4)]);
    assert_eq!(index.usage().bytes(), 250);
    assert_eq!(index.order(), [hash(5)]);
}

#[test]
fn the_count_of_files_is_a_bound_too() {
    let mut index = Index::new(1_000_000, 2);
    store(&mut index, 1, 1, 0);
    store(&mut index, 2, 1, 0);
    assert_eq!(store(&mut index, 3, 1, 0), [hash(1)]);
    assert_eq!(index.usage().files(), 2);
}

#[test]
fn a_file_longer_than_the_cache_is_not_stored_and_costs_nothing() {
    let mut index = Index::new(100, 10);
    store(&mut index, 1, 60, 0);
    assert_eq!(index.admit(&hash(2), 101, 0), Err(Refused::TooLong));
    assert!(index.contains(&hash(1)));
    // One that just fits pushes everything else out.
    assert_eq!(store(&mut index, 3, 100, 0), [hash(1)]);
}

#[test]
fn the_same_file_again_counts_once() {
    let mut index = Index::new(100, 10);
    store(&mut index, 1, 40, 0);
    store(&mut index, 2, 40, 0);
    // Written again: nothing has to go for it, and it is the newest.
    assert!(store(&mut index, 1, 40, 1).is_empty());
    assert_eq!(index.usage().bytes(), 80);
    assert_eq!(index.order(), [hash(2), hash(1)]);
}

#[test]
fn a_lowered_bound_shrinks_at_once() {
    let mut index = Index::new(1_000, 10);
    for mark in 1..=5 {
        store(&mut index, mark, 100, u64::from(mark));
    }
    assert_eq!(index.set_limit(250), [hash(1), hash(2), hash(3)]);
    assert_eq!(index.usage(), pictures(2, 200, 250));
    // Raised again: nothing comes back, nothing goes.
    assert!(index.set_limit(1_000).is_empty());
    assert_eq!(index.usage().files(), 2);
    // Lowered to nothing: empty.
    assert_eq!(index.set_limit(0).len(), 2);
    assert_eq!(index.usage().bytes(), 0);
}

#[test]
fn the_files_of_earlier_runs_come_before_those_of_this_one() {
    let mut index = Index::new(1_000, 10);
    // Used in this run before the folder was read.
    store(&mut index, 9, 100, 5_000);
    let gone = index.merge([
        found(1, 100, 3_000),
        found(2, 100, 1_000),
        found(3, 100, 2_000),
        // Known already: it keeps its place and counts once.
        found(9, 100, 1),
    ]);
    assert!(gone.is_empty());
    assert_eq!(index.usage().bytes(), 400);
    assert_eq!(index.order(), [hash(2), hash(3), hash(1), hash(9)]);
    // A read moves a file of an earlier run to the end.
    index.touch(hash(2), 100, 5_001, DAY);
    assert_eq!(index.order(), [hash(3), hash(1), hash(9), hash(2)]);
}

#[test]
fn a_folder_that_holds_too_much_is_cut_when_it_is_read() {
    let mut index = Index::new(250, 10);
    let gone = index.merge([
        found(1, 100, 30),
        found(2, 100, 10),
        found(3, 100, 20),
        found(4, 100, 40),
    ]);
    assert_eq!(gone, [hash(2), hash(3)]);
    assert_eq!(index.usage().bytes(), 200);
}

#[test]
fn a_read_is_recorded_on_disk_only_when_the_record_is_old() {
    let mut index = Index::new(1_000, 10);
    index.merge([found(1, 100, 1_000)]);
    // Read within a day of what the file records: no write.
    assert!(!index.touch(hash(1), 100, 1_000 + DAY - 1, DAY));
    // A day later: one write, and then none for another day.
    assert!(index.touch(hash(1), 100, 1_000 + DAY, DAY));
    assert!(!index.touch(hash(1), 100, 1_000 + DAY + 5, DAY));
    assert!(index.touch(hash(1), 100, 1_000 + 2 * DAY, DAY));
    // A clock that went back records nothing.
    assert!(!index.touch(hash(1), 100, 0, DAY));
}

#[test]
fn a_file_the_index_did_not_know_is_taken_in_when_it_is_read() {
    let mut index = Index::new(250, 10);
    store(&mut index, 1, 100, 0);
    store(&mut index, 2, 100, 0);
    // Found on disk by a read: it counts from now on, and something
    // else goes for it.
    assert!(!index.touch(hash(3), 100, 1, DAY));
    assert_eq!(index.usage().bytes(), 300);
    assert_eq!(index.trim(&hash(3)), [hash(1)]);
    assert_eq!(index.usage().bytes(), 200);
    // The file that was just read is never the one that goes, even
    // when it alone is over the bound.
    index.touch(hash(4), 400, 2, DAY);
    assert_eq!(index.trim(&hash(4)), [hash(2), hash(3)]);
    assert!(index.contains(&hash(4)));
}

#[test]
fn a_file_that_vanished_is_forgotten() {
    let mut index = Index::new(1_000, 10);
    store(&mut index, 1, 100, 0);
    assert!(index.remove(&hash(1)));
    assert!(!index.remove(&hash(1)));
    assert_eq!(index.usage().bytes(), 0);
}

#[test]
fn one_order_and_one_bound_for_the_files_of_all_servers() {
    // Marks from 0x10 are of a second server, from 0x20 of a third.
    let mut index = Index::new(300, 100);
    store(&mut index, 0x01, 100, 10);
    store(&mut index, 0x11, 100, 11);
    store(&mut index, 0x02, 100, 12);
    assert_ne!(hash(0x01).server, hash(0x11).server);
    // The bound is one bound: a file of a third server makes the
    // oldest go, which is of the first.
    assert_eq!(store(&mut index, 0x21, 100, 13), [hash(0x01)]);
    // And then the one of the second, not the other of the first.
    assert_eq!(store(&mut index, 0x22, 100, 14), [hash(0x11)]);
    assert_eq!(index.order(), [hash(0x02), hash(0x21), hash(0x22)]);
    // Files of a server this run never entered, found by the start,
    // are older than all of them and go before them.
    let mut index = Index::new(300, 100);
    store(&mut index, 0x01, 100, 5_000);
    index.merge([found(0x31, 100, 2_000), found(0x32, 100, 1_000)]);
    assert_eq!(store(&mut index, 0x02, 100, 5_001), [hash(0x32)]);
    assert_eq!(store(&mut index, 0x03, 100, 5_002), [hash(0x31)]);
    assert_eq!(store(&mut index, 0x04, 100, 5_003), [hash(0x01)]);
}

#[test]
fn the_files_of_a_server_are_forgotten_together() {
    let mut index = Index::new(1_000, 100);
    store(&mut index, 0x01, 100, 10);
    store(&mut index, 0x11, 150, 11);
    store(&mut index, 0x12, 50, 12);
    store(&mut index, 0x02, 100, 13);
    assert_eq!(index.remove_server(&hash(0x11).server), 2);
    assert_eq!(index.usage(), pictures(2, 200, 1_000));
    assert_eq!(index.order(), [hash(0x01), hash(0x02)]);
    // A server the index holds nothing of.
    assert_eq!(index.remove_server(&hash(0x31).server), 0);
    assert_eq!(index.remove_server(&hash(0x11).server), 0);
    assert_eq!(index.usage().bytes(), 200);
}

#[test]
fn a_failed_write_gives_the_disk_a_rest() {
    let mut index = Index::new(1_000, 10);
    store(&mut index, 1, 100, 100);
    index.rest_until(160);
    assert_eq!(index.admit(&hash(2), 100, 159), Err(Refused::Resting));
    // Nothing went for the file that was not written.
    assert!(index.contains(&hash(1)));
    assert!(index.admit(&hash(2), 100, 160).is_ok());
    // Emptying the cache ends the rest: the user made room.
    index.rest_until(1_000);
    index.clear();
    assert!(index.admit(&hash(2), 100, 161).is_ok());
    assert_eq!(index.usage().files(), 0);
}

// -----------------------------------------------------------------
// For every sequence of uses
// -----------------------------------------------------------------

use proptest::collection::vec;
use proptest::prelude::*;

/// What a cache is asked to do.
#[derive(Clone, Debug)]
enum Step {
    /// A file is written.
    Store { mark: u8, len: u64 },
    /// A file is read: one the index knows, or one it finds.
    Read { mark: u8, len: u64 },
    /// A file vanished.
    Lose { mark: u8 },
    /// The limit changes.
    Limit { limit: u64 },
    /// The folder is read: files of earlier runs turn up.
    Start { found: Vec<(u8, u64)> },
    /// The folder of a server is removed.
    Purge { server: u8 },
}

fn step() -> impl Strategy<Value = Step> {
    let mark = 0_u8..48;
    let len = 0_u64..400;
    prop_oneof![
        6 => (mark.clone(), len.clone()).prop_map(|(mark, len)| Step::Store { mark, len }),
        4 => (mark.clone(), len.clone()).prop_map(|(mark, len)| Step::Read { mark, len }),
        1 => mark.clone().prop_map(|mark| Step::Lose { mark }),
        1 => (0_u64..1_500).prop_map(|limit| Step::Limit { limit }),
        1 => vec((mark, len), 0..8).prop_map(|found| Step::Start { found }),
        1 => (0_u8..4).prop_map(|server| Step::Purge { server }),
    ]
}

/// The cache as a list, the file that goes first at its front: what
/// the index is held to.
#[derive(Debug, Default)]
struct Model {
    files: Vec<(Entry, u64)>,
    /// How many of them, from the front, are of earlier runs.
    earlier: usize,
}

impl Model {
    fn bytes(&self) -> u64 {
        self.files.iter().map(|(_, len)| len).sum()
    }

    fn take(&mut self, hash: &Entry) -> Option<u64> {
        let at = self.files.iter().position(|(held, _)| held == hash)?;
        if at < self.earlier {
            self.earlier -= 1;
        }
        Some(self.files.remove(at).1)
    }

    /// Drops from the front, `keep` aside, until `more` bytes in
    /// `more_files` files fit.
    fn make_room(
        &mut self,
        more: u64,
        more_files: usize,
        limit: u64,
        max_files: usize,
        keep: Option<&Entry>,
    ) -> Vec<Entry> {
        let mut gone = Vec::new();
        while self.bytes() + more > limit || self.files.len() + more_files > max_files {
            let Some(at) = self.files.iter().position(|(hash, _)| Some(hash) != keep) else {
                break;
            };
            let hash = self.files[at].0;
            self.take(&hash);
            gone.push(hash);
        }
        gone
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 512,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// Whatever is written, read, lost and found, and whatever the
    /// limit is set to:
    ///
    /// - the index counts exactly the files it holds and their bytes;
    /// - after a write, and after a new limit, the cache is within
    ///   both bounds;
    /// - what goes is what was used longest ago, in that order, and
    ///   no more of it than has to go;
    /// - the file that is written or read is never what goes for it;
    /// - the files are of three servers, and none of this asks which
    ///   server a file is of, except removing the folder of one,
    ///   which takes exactly its files.
    #[test]
    fn the_bound_holds_and_the_oldest_goes_first(
        max_files in 1_usize..12,
        first_limit in 0_u64..1_500,
        steps in vec(step(), 0..80),
    ) {
        let mut index = Index::new(first_limit, max_files);
        let mut model = Model::default();
        let mut limit = first_limit;
        // Every file of an earlier run records another time, so that
        // their order is one order.
        let mut recorded = 0;
        for (now, step) in steps.into_iter().enumerate() {
            let now = now as u64;
            match step {
                Step::Store { mark, len } => {
                    let hash = hash(mark);
                    match index.admit(&hash, len, now) {
                        Err(refused) => {
                            prop_assert_eq!(refused, Refused::TooLong);
                            prop_assert!(len > limit);
                        }
                        Ok(gone) => {
                            model.take(&hash);
                            let expected =
                                model.make_room(len, 1, limit, max_files, Some(&hash));
                            prop_assert_eq!(&gone, &expected);
                            prop_assert!(!gone.contains(&hash));
                            index.insert(hash, len, now);
                            model.files.push((hash, len));
                            // Within both bounds after every write.
                            prop_assert!(index.usage().bytes() <= limit);
                            prop_assert!(index.usage().files() <= max_files);
                        }
                    }
                }
                Step::Read { mark, len } => {
                    let hash = hash(mark);
                    // A file the index knows has the length it knows.
                    let len = model.take(&hash).unwrap_or(len);
                    index.touch(hash, len, now, DAY);
                    model.files.push((hash, len));
                    let gone = index.trim(&hash);
                    let expected = model.make_room(0, 0, limit, max_files, Some(&hash));
                    prop_assert_eq!(&gone, &expected);
                    prop_assert!(index.contains(&hash));
                }
                Step::Lose { mark } => {
                    let hash = hash(mark);
                    prop_assert_eq!(index.remove(&hash), model.take(&hash).is_some());
                }
                Step::Limit { limit: new } => {
                    limit = new;
                    let gone = index.set_limit(limit);
                    let expected = model.make_room(0, 0, limit, max_files, None);
                    prop_assert_eq!(&gone, &expected);
                    prop_assert!(index.usage().bytes() <= limit);
                }
                Step::Start { found } => {
                    let mut new = Vec::new();
                    for (mark, len) in found {
                        let hash = hash(mark);
                        let known = model.files.iter().any(|(held, _)| *held == hash)
                            || new.iter().any(|file: &Found| file.entry == hash);
                        recorded += 1;
                        if !known {
                            // Found in any order; older than whatever
                            // an earlier reading of the folder found.
                            new.push(Found { entry: hash, len, recorded: 1_000_000 - recorded });
                        }
                    }
                    // In the model the oldest is at the front: these
                    // are older than every file it holds.
                    for file in &new {
                        model.files.insert(0, (file.entry, file.len));
                        model.earlier += 1;
                    }
                    new.reverse();
                    let gone = index.merge(new);
                    let expected = model.make_room(0, 0, limit, max_files, None);
                    prop_assert_eq!(&gone, &expected);
                }
                Step::Purge { server } => {
                    let server = hash(server << 4).server;
                    let held: Vec<Entry> = model
                        .files
                        .iter()
                        .map(|(entry, _)| *entry)
                        .filter(|entry| entry.server == server)
                        .collect();
                    for entry in &held {
                        model.take(entry);
                    }
                    prop_assert_eq!(index.remove_server(&server), held.len());
                }
            }
            // The index counts what it holds, in the order of the
            // model.
            let order: Vec<Entry> =
                model.files.iter().map(|(hash, _)| *hash).collect();
            prop_assert_eq!(index.order(), order);
            prop_assert_eq!(
                index.usage(),
                pictures(model.files.len(), model.bytes(), limit)
            );
        }
    }
}

/// A part of a plugin by a mark, as [`hash`].
fn part(mark: u8) -> Entry {
    Entry {
        kind: Kind::Plugin,
        ..hash(mark)
    }
}

fn store_part(index: &mut Index, mark: u8, len: u64, now: u64) -> Vec<Entry> {
    let gone = index.admit(&part(mark), len, now).expect("admitted");
    index.insert(part(mark), len, now);
    gone
}

#[test]
fn parts_of_plugins_push_out_each_other_before_a_picture() {
    let mut index = Index::new(100, 100);
    store(&mut index, 1, 40, 0);
    store_part(&mut index, 2, 20, 0);
    // To the byte of their half, and then one beyond it.
    assert_eq!(store_part(&mut index, 3, 30, 0), []);
    assert_eq!(store_part(&mut index, 4, 1, 0), [part(2)]);
    assert_eq!(index.order(), [hash(1), part(3), part(4)]);
    // A part that is longer than all of them may be is not taken, and nothing
    // went for it; a picture of that length is.
    assert_eq!(index.admit(&part(5), 51, 0), Err(Refused::TooLong));
    assert_eq!(index.usage().bytes(), 71);
    // Half of the cache is not kept for them: the oldest goes, whatever it is.
    assert_eq!(store(&mut index, 6, 70, 0), [hash(1), part(3)]);
    assert_eq!(index.order(), [part(4), hash(6)]);
}

#[test]
fn a_picture_and_a_part_of_one_name_are_two_files() {
    let mut index = Index::new(100, 100);
    store(&mut index, 1, 10, 0);
    store_part(&mut index, 1, 20, 0);
    assert_eq!(index.usage().files(), 2);
    assert!(index.remove(&part(1)));
    assert!(index.contains(&hash(1)));
    // What went is not counted any more: their half is empty again.
    assert_eq!(store_part(&mut index, 2, 50, 0), []);
    index.remove_server(&hash(2).server);
    assert_eq!(index.usage().bytes(), 0);
    assert_eq!(store_part(&mut index, 3, 50, 0), []);
    index.clear();
    assert_eq!(store_part(&mut index, 3, 50, 0), []);
}

#[test]
fn what_the_folder_holds_and_a_lower_limit_are_held_to_the_half_of_parts() {
    let mut index = Index::new(100, 100);
    let files = [(part(1), 30, 1), (hash(2), 40, 2), (part(3), 30, 3)];
    let files = files.map(|(entry, len, recorded)| Found {
        entry,
        len,
        recorded,
    });
    assert_eq!(index.merge(files), [part(1)]);
    assert_eq!(index.set_limit(80), []);
    assert_eq!(index.set_limit(58), [part(3)]);
    assert_eq!(index.order(), [hash(2)]);
}

/// The rows counted anew, each kind apart.
fn counted(index: &Index) -> CacheUsage {
    let of = |kind| {
        let rows = index.rows.iter().filter(|(entry, _)| entry.kind == kind);
        let lens: Vec<u64> = rows.map(|(_, row)| row.len).collect();
        Kept {
            files: lens.len(),
            bytes: lens.iter().sum(),
        }
    };
    CacheUsage {
        pictures: of(Kind::Picture),
        plugins: of(Kind::Plugin),
        limit: index.usage.limit,
    }
}

#[test]
fn pictures_and_parts_of_plugins_are_counted_apart_whatever_happens_to_them() {
    let mut index = Index::new(100, 100);
    let says = |index: &Index, pictures: (usize, u64), plugins: (usize, u64)| {
        let usage = index.usage();
        assert_eq!(usage, counted(index), "it counts what it holds");
        assert_eq!((usage.pictures.files, usage.pictures.bytes), pictures);
        assert_eq!((usage.plugins.files, usage.plugins.bytes), plugins);
        assert_eq!(usage.files(), pictures.0 + plugins.0);
        assert_eq!(usage.bytes(), pictures.1 + plugins.1);
    };
    // What the folder holds at the start.
    let files = [(hash(1), 30, 1), (part(2), 20, 2)];
    let files = files.map(|(entry, len, recorded)| Found {
        entry,
        len,
        recorded,
    });
    assert_eq!(index.merge(files), []);
    says(&index, (1, 30), (1, 20));
    // New ones, one in the place of one of the same name, and one that was
    // read though the index did not know it.
    store(&mut index, 3, 10, 3);
    store_part(&mut index, 4, 10, 3);
    store_part(&mut index, 4, 25, 4);
    index.touch(part(5), 5, 5, DAY);
    says(&index, (2, 40), (3, 50));
    // A part pushes out a part, a picture whatever is the oldest.
    assert_eq!(store_part(&mut index, 6, 15, 6), [part(2)]);
    says(&index, (2, 40), (3, 45));
    assert_eq!(store(&mut index, 7, 30, 7), [hash(1)]);
    says(&index, (2, 40), (3, 45));
    // A lower limit, a file that is gone, a party that was left, and all.
    assert_eq!(index.set_limit(80), [part(4)]);
    says(&index, (2, 40), (2, 20));
    assert!(index.remove(&hash(3)) && index.remove(&part(5)));
    says(&index, (1, 30), (1, 15));
    index.touch(part(0x11), 5, 8, DAY);
    index.touch(hash(0x12), 6, 8, DAY);
    index.remove_server(&hash(0x11).server);
    says(&index, (1, 30), (1, 15));
    index.clear();
    says(&index, (0, 0), (0, 0));
    assert_eq!(index.usage().limit, 80, "the limit stays");
}
