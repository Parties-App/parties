//! The parts of plugins in the cache on disk: the rules of the pictures hold for
//! them, with a length and a share of their own.

use super::*;
use crate::limits::DISK_CACHE_MAX_PART_LEN;

const PART: Kind = Kind::Plugin;

#[test]
fn a_part_is_found_by_its_hash_and_for_its_server_alone() {
    let temp = TempDir::new("part");
    let (part, bytes) = file(1, 5000);
    let kept = {
        let cache = DiskCache::in_folder(temp.path().to_owned(), MIN_CACHE_BYTES);
        let (keys, other) = (enter(&cache, 1), enter(&cache, 2));
        cache
            .put_file(PART, &keys, part, &bytes, NOON)
            .expect("kept");
        assert_eq!(cache.get_file(PART, &other, &part, NOON), None);
        // It is no picture, though the name is made the same way.
        assert_eq!(cache.get(&keys, &part, NOON), None);
        Folder::new(temp.path().to_owned()).path(&keys.entry(PART, &part))
    };
    // Whoever looks at the disk learns that it is of a plugin, and not which.
    let on_disk = std::fs::read(&kept).expect("the file");
    assert!(!holds_a_run_of(&on_disk, &bytes, 8));
    assert!(kept.to_string_lossy().ends_with(".plugin"));
    // The next start of the client knows it, and what it is.
    let cache = DiskCache::in_folder(temp.path().to_owned(), MIN_CACHE_BYTES);
    let watched = cache.watch();
    cache.open(NOON);
    let holds = CacheUsage {
        plugins: Kept {
            files: 1,
            bytes: 5000,
        },
        limit: MIN_CACHE_BYTES,
        ..CacheUsage::default()
    };
    assert_eq!((cache.usage(), *watched.borrow()), (holds, holds));
    let keys = enter(&cache, 1);
    assert_eq!(
        cache.get_file(PART, &keys, &part, NOON).as_deref(),
        Some(&bytes[..])
    );
    cache.clear();
    assert!(!kept.exists());
}

#[test]
fn a_part_that_was_damaged_or_cut_short_is_not_there_and_goes() {
    let (cache, memory) = in_memory(1 << 20);
    let keys = enter(&cache, 1);
    let (part, bytes) = file(1, 5000);
    let entry = keys.entry(PART, &part);
    for damage in [
        |sealed: &mut Vec<u8>| sealed[100] ^= 1,
        |sealed: &mut Vec<u8>| sealed.truncate(2500),
        |sealed: &mut Vec<u8>| sealed.clear(),
    ] {
        cache
            .put_file(PART, &keys, part, &bytes, NOON)
            .expect("kept");
        damage(&mut memory.files().get_mut(&entry).expect("the file").0);
        assert_eq!(cache.get_file(PART, &keys, &part, NOON), None);
        assert!(!memory.holds(&entry));
    }
    assert_eq!((cache.counters().rejected, cache.usage().bytes()), (3, 0));
}

/// A server that was set up anew gives another key: its folder is empty then,
/// parts and all.
#[test]
fn a_session_with_another_key_opens_no_part_and_none_stays() {
    let (cache, memory) = in_memory(1 << 20);
    let keys = enter(&cache, 1);
    let (part, bytes) = file(1, 5000);
    cache
        .put_file(PART, &keys, part, &bytes, NOON)
        .expect("kept");
    let entry = keys.entry(PART, &part);
    let other = cache.enter(&secret(7), &server(1)).expect("the keys");
    assert_eq!(cache.get_file(PART, &other, &part, NOON), None);
    assert!(!memory.holds(&entry));
    assert_eq!(cache.usage(), usage(0, 0, 1 << 20));
    cache
        .put_file(PART, &other, part, &bytes, NOON)
        .expect("kept");
    let kept = cache.get_file(PART, &other, &part, NOON);
    assert_eq!(kept.as_deref(), Some(&bytes[..]));
}

#[test]
fn a_part_may_be_as_long_as_the_largest_assets() {
    let temp = TempDir::new("long-part");
    let cache = DiskCache::in_folder(temp.path().to_owned(), MIN_CACHE_BYTES);
    let keys = enter(&cache, 1);
    let most = usize::try_from(DISK_CACHE_MAX_PART_LEN).expect("in range");
    let (part, bytes) = file(1, most + SEAL);
    cache
        .put_file(PART, &keys, part, &bytes, NOON)
        .expect("kept");
    let kept = cache.get_file(PART, &keys, &part, NOON);
    assert_eq!(kept.map(|kept| kept.len()), Some(most));
    assert!(matches!(
        cache.put(&keys, part, &bytes, NOON),
        Err(CacheError::TooLong)
    ));
    let (longer, bytes) = file(1, most + SEAL + 1);
    let kept = cache.put_file(PART, &keys, longer, &bytes, NOON);
    assert!(matches!(kept, Err(CacheError::TooLong)));
    // One in the folder that is longer than any the cache writes goes unread.
    let folder = Folder::new(temp.path().to_owned());
    let entry = keys.entry(PART, &longer);
    folder
        .write(&entry, &vec![0; most + SEAL + 1], NOON)
        .expect("written");
    let next = DiskCache::in_folder(temp.path().to_owned(), MIN_CACHE_BYTES);
    next.open(NOON);
    assert_eq!((next.usage().files(), next.counters().rejected), (1, 1));
    assert!(!folder.path(&entry).exists());
}

#[test]
fn a_full_disk_and_a_party_that_was_left_keep_no_part() {
    let (cache, memory) = in_memory(1 << 20);
    let keys = enter(&cache, 1);
    let (part, bytes) = file(1, 5000);
    memory.full.store(true, Ordering::Relaxed);
    let kept = cache.put_file(PART, &keys, part, &bytes, NOON);
    assert!(matches!(kept, Err(CacheError::Io(_))));
    memory.full.store(false, Ordering::Relaxed);
    let later = NOON + DISK_CACHE_REST.as_secs();
    cache
        .put_file(PART, &keys, part, &bytes, later)
        .expect("kept");
    cache.remove_server(&keys.folder());
    assert_eq!(memory.of_server(&keys.folder()), 0);
    let kept = cache.put_file(PART, &keys, part, &bytes, later);
    assert!(matches!(kept, Err(CacheError::GivenUp)));
}
