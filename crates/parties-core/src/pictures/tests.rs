use core::time::Duration;

use super::*;

/// The start of a PNG that states a size, padded to `len` bytes.
pub(crate) fn png(width: u32, height: u32, len: usize) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    bytes.extend_from_slice(&13_u32.to_be_bytes());
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.resize(len.max(bytes.len()), 0);
    bytes
}

/// The start of a JPEG that states a size.
fn jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8];
    // An application segment of 16 bytes, then the frame header.
    bytes.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x10]);
    bytes.extend_from_slice(&[0; 14]);
    bytes.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 0x08]);
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&[0; 16]);
    bytes
}

fn picture(len: usize) -> (PictureHash, Picture) {
    let bytes = png(256, 256, len);
    (
        PictureHash::of(&bytes),
        Picture {
            format: PictureFormat::Png,
            bytes: Bytes::from(bytes),
        },
    )
}

#[test]
fn the_size_is_read_from_the_header() {
    assert_eq!(
        inspect(&png(256, 256, 64)),
        Some((PictureFormat::Png, 256, 256))
    );
    assert_eq!(
        inspect(&jpeg(640, 480)),
        Some((PictureFormat::Jpeg, 640, 480))
    );
    assert_eq!(inspect(b"GIF89a"), None);
    assert_eq!(inspect(&[]), None);
    // Headers that are cut short, and segments that lead nowhere.
    assert_eq!(inspect(&png(256, 256, 64)[..20]), None);
    assert_eq!(inspect(&[0xFF, 0xD8, 0xFF]), None);
    assert_eq!(inspect(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x00]), None);
    assert_eq!(inspect(&[0xFF, 0xD8, 0xFF, 0xE0, 0xFF, 0xFF, 0x00]), None);
    assert_eq!(inspect(&[0xFF, 0xD8, 0xFF, 0xDA, 0x00, 0x02]), None);
}

#[test]
fn the_own_picture_is_checked_at_the_limits() {
    assert_eq!(check_own(&[]), Err(PictureError::Empty));
    assert_eq!(
        check_own(&png(256, 256, MAX_PICTURE_LEN)),
        Ok(PictureFormat::Png)
    );
    assert_eq!(
        check_own(&png(256, 256, MAX_PICTURE_LEN + 1)),
        Err(PictureError::TooLarge {
            len: MAX_PICTURE_LEN + 1,
            max: MAX_PICTURE_LEN
        })
    );
    assert_eq!(check_own(b"not a picture"), Err(PictureError::Format));
    assert_eq!(
        check_own(&png(257, 256, 64)),
        Err(PictureError::Dimensions {
            width: 257,
            height: 256
        })
    );
    assert_eq!(check_own(&jpeg(256, 256)), Ok(PictureFormat::Jpeg));
    assert_eq!(
        check_own(&jpeg(128, 128)),
        Err(PictureError::Dimensions {
            width: 128,
            height: 128
        })
    );
}

#[test]
fn a_fetched_picture_must_be_what_was_asked_for() {
    let bytes = png(256, 256, 500);
    let hash = PictureHash::of(&bytes);
    assert!(check_fetched(&hash, PictureFormat::Png, &bytes));
    // Another hash, another format than claimed, too many pixels, too
    // many bytes.
    assert!(!check_fetched(
        &PictureHash::of(b"other"),
        PictureFormat::Png,
        &bytes
    ));
    assert!(!check_fetched(&hash, PictureFormat::Jpeg, &bytes));
    let huge = png(4096, 4096, 500);
    assert!(!check_fetched(
        &PictureHash::of(&huge),
        PictureFormat::Png,
        &huge
    ));
    let long = png(256, 256, MAX_PICTURE_LEN + 1);
    assert!(!check_fetched(
        &PictureHash::of(&long),
        PictureFormat::Png,
        &long
    ));
    // A smaller picture is one.
    let small = png(64, 64, 100);
    assert!(check_fetched(
        &PictureHash::of(&small),
        PictureFormat::Png,
        &small
    ));
}

#[test]
fn the_cache_drops_what_was_asked_for_longest_ago() {
    let mut cache = PictureCache::new(10_000, 3, 4);
    let (a, picture_a) = picture(1_000);
    let (b, picture_b) = picture(1_001);
    let (c, picture_c) = picture(1_002);
    let (d, picture_d) = picture(1_003);
    cache.insert(a, picture_a.clone());
    cache.insert(b, picture_b);
    cache.insert(c, picture_c);
    assert_eq!((cache.len(), cache.bytes()), (3, 3_003));
    // `a` is asked for, so `b` is the oldest when `d` comes.
    assert_eq!(cache.get(&a), Some(picture_a));
    cache.insert(d, picture_d);
    assert_eq!(cache.len(), 3);
    assert!(cache.contains(&a) && !cache.contains(&b) && cache.contains(&c));
    assert_eq!(cache.bytes(), 1_000 + 1_002 + 1_003);

    // The byte bound: one large picture pushes the others out, and
    // stays even when it alone is over the bound.
    let (large, picture_large) = picture(9_500);
    cache.insert(large, picture_large);
    assert_eq!((cache.len(), cache.bytes()), (1, 9_500));
    let (larger, picture_larger) = picture(20_000);
    cache.insert(larger, picture_larger);
    assert_eq!((cache.len(), cache.bytes()), (1, 20_000));

    // The same hash again replaces, and counts once.
    let (again, picture_again) = picture(20_000);
    cache.insert(again, picture_again);
    assert_eq!((cache.len(), cache.bytes()), (1, 20_000));
}

#[test]
fn a_missing_picture_is_asked_for_again_later() {
    let start = Instant::now();
    let mut cache = PictureCache::new(10_000, 3, 2);
    let (a, picture_a) = picture(100);
    let later = start + Duration::from_secs(60);
    cache.set_missing(a, later);
    assert!(cache.is_missing(&a, start));
    assert!(!cache.is_missing(&a, later));
    // Forgotten once it ran out.
    assert!(!cache.is_missing(&a, start));

    // The list is bounded: the entry that runs out first makes room.
    let (b, _) = picture(101);
    let (c, _) = picture(102);
    cache.set_missing(a, start + Duration::from_secs(10));
    cache.set_missing(b, start + Duration::from_secs(20));
    cache.set_missing(c, start + Duration::from_secs(30));
    assert!(!cache.is_missing(&a, start));
    assert!(cache.is_missing(&b, start) && cache.is_missing(&c, start));

    // A picture that arrives is not missing.
    cache.insert(b, picture_a);
    assert!(!cache.is_missing(&b, start));
}

#[test]
fn a_hash_is_64_bytes_or_none() {
    assert!(PictureHash::from_slice(&[]).is_none());
    assert!(PictureHash::from_slice(&[0; 63]).is_none());
    let hash = PictureHash::from_slice(&[0xAB; 64]).unwrap();
    assert_eq!(hash.as_bytes(), &[0xAB; 64]);
    assert_eq!(format!("{hash:?}"), "PictureHash(abababababab..)");
}
