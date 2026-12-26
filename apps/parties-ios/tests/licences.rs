//! The licences come from the bundle, or the window has no way to them.

use parties_ios::licences::{FILE, of};

#[test]
fn a_bundle_with_the_file_hands_it_over_and_one_without_offers_nothing() {
    let bundle = tempfile::tempdir().expect("a directory");
    assert!(of(bundle.path()).is_none());
    // A directory of that name is not the file.
    std::fs::create_dir(bundle.path().join(FILE)).expect("a directory");
    assert!(of(bundle.path()).is_none());
    std::fs::remove_dir(bundle.path().join(FILE)).expect("it is empty");

    std::fs::write(bundle.path().join(FILE), "first").expect("a file");
    let read = of(bundle.path()).expect("the file is there");
    assert_eq!(read().expect("it can be read"), b"first");
    // It is read when it is asked for, and an error of the system is one.
    std::fs::write(bundle.path().join(FILE), "second").expect("a file");
    assert_eq!(read().expect("it can be read"), b"second");
    std::fs::remove_file(bundle.path().join(FILE)).expect("it is there");
    assert!(read().is_err());
}
