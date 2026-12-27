//! Whatever the file holds, it is read or it failed, and never more.

use std::io::{self, Read};
use std::sync::Arc;

use serde_json::{Value, json};

use super::super::limits::{
    MAX_LICENCE_AUTHORS, MAX_LICENCE_AUTHORS_BYTES, MAX_LICENCE_BLOCKS, MAX_LICENCE_FILE_BYTES,
    MAX_LICENCE_LINE_BYTES, MAX_LICENCE_PARTS, MAX_LICENCE_TEXT_BYTES, MAX_LICENCE_TEXTS,
    MAX_TEXTS_OF_A_PART,
};
use super::{LicencesError, ReadLicences, parse, read, read_file, read_from};
use crate::model::{LicenceBook, LicenceText};

/// A file with one entry of which everything is known.
fn file() -> Value {
    json!({
        "own": "The licence of the application",
        "parts": [{
            "name": "serde", "version": "1.0.0", "part_of": "parties-ui 2.0.0",
            "licence": "MIT OR Apache-2.0", "authors": ["Somebody", "Somebody else"],
            "source": "https://example.org/serde", "texts": [2, 0]
        }],
        "texts": ["first", "second", "third"]
    })
}

fn texts<const N: usize>(texts: [&str; N]) -> [Arc<LicenceText>; N] {
    texts.map(|text| Arc::new(LicenceText::of(text)))
}

fn parsed(file: &Value) -> Result<LicenceBook, LicencesError> {
    parse(file.to_string().as_bytes())
}

#[test]
fn everything_the_file_says_of_an_entry_is_there() {
    let mut two = file();
    let sparse = json!({
        "name": "a table", "version": null, "licence": "", "authors": [], "texts": []
    });
    two["parts"].as_array_mut().unwrap().push(sparse);
    let book = parsed(&two).unwrap();
    assert_eq!(*book.own, LicenceText::of("The licence of the application"));
    let [serde, table] = &book.parts[..] else {
        panic!("{:?}", book.parts);
    };
    assert_eq!(serde.name, "serde");
    assert_eq!(serde.version.as_deref(), Some("1.0.0"));
    assert_eq!(serde.part_of.as_deref(), Some("parties-ui 2.0.0"));
    assert_eq!(serde.licence, "MIT OR Apache-2.0");
    assert_eq!(serde.authors, ["Somebody", "Somebody else"]);
    assert_eq!(serde.source.as_deref(), Some("https://example.org/serde"));
    assert_eq!(serde.texts, texts(["third", "first"]));
    assert_eq!(table.name, "a table");
    assert_eq!((&table.version, &table.part_of), (&None, &None));
    assert_eq!(table.source, None);
    assert!(table.authors.is_empty() && table.texts.is_empty());
}

#[test]
fn a_text_that_is_not_there_is_left_out() {
    let mut file = file();
    file["parts"][0]["texts"] = json!([3, 1, u64::MAX, 0]);
    let book = parsed(&file).unwrap();
    assert_eq!(book.parts[0].texts, texts(["second", "first"]));
}

#[test]
fn a_text_that_is_named_again_counts_once() {
    let mut file = file();
    file["parts"][0]["texts"] = json!([2, 0, 2, 2, 0, 1]);
    let book = parsed(&file).unwrap();
    assert_eq!(book.parts[0].texts, texts(["third", "first", "second"]));
}

#[test]
fn a_text_without_a_word_is_left_out() {
    let mut file = file();
    file["texts"] = json!(["", "second", " \n\n\t\n", "-----"]);
    file["parts"][0]["texts"] = json!([0, 1, 2, 3]);
    let part = parsed(&file).unwrap().parts.remove(0);
    assert_eq!(part.texts, texts(["second"]));
    file["parts"][0]["texts"] = json!([0]);
    let part = parsed(&file).unwrap().parts.remove(0);
    assert_eq!(part.texts, []);
}

#[test]
fn a_file_without_the_own_licence_fails() {
    for own in ["", " \n\n", "-----\n"] {
        let mut file = file();
        file["own"] = json!(own);
        assert_eq!(parsed(&file), Err(LicencesError::OtherShape), "{own:?}");
    }
}

#[test]
fn what_is_no_json_or_only_its_beginning_fails() {
    let whole = file().to_string();
    for end in 0..whole.len() {
        let cut = parse(&whole.as_bytes()[..end]);
        assert_eq!(cut, Err(LicencesError::NotJson), "{end}");
    }
    for bytes in [&b"\xff\xfe"[..], b"licences", b"{} {}", b"\0"] {
        assert_eq!(parse(bytes), Err(LicencesError::NotJson));
    }
    let deep = "[".repeat(100_000);
    assert_eq!(parse(deep.as_bytes()), Err(LicencesError::NotJson));
}

#[test]
fn anything_of_another_kind_fails() {
    for other in [json!([]), json!(null), json!("text"), json!(1), json!({})] {
        assert_eq!(parsed(&other), Err(LicencesError::OtherShape), "{other}");
    }
    let another = [json!(7), json!({}), json!([[]]), json!(true)];
    for key in ["own", "parts", "texts"] {
        for value in &another {
            let mut file = file();
            file[key] = value.clone();
            assert_eq!(parsed(&file), Err(LicencesError::OtherShape), "{key}");
        }
    }
    for key in [
        "name", "version", "part_of", "licence", "authors", "source", "texts",
    ] {
        for value in &another {
            let mut file = file();
            file["parts"][0][key] = value.clone();
            assert_eq!(parsed(&file), Err(LicencesError::OtherShape), "{key}");
        }
    }
    for place in [json!(-1), json!(0.5), json!("0"), json!(null)] {
        let mut file = file();
        file["parts"][0]["texts"] = json!([place]);
        assert_eq!(parsed(&file), Err(LicencesError::OtherShape));
    }
    for key in ["name", "licence", "authors", "texts"] {
        let mut file = file();
        file["parts"][0].as_object_mut().unwrap().remove(key);
        assert_eq!(parsed(&file), Err(LicencesError::OtherShape), "{key}");
    }
}

/// `value` in the file at `at`, with as many as the bound allows and one
/// more.
fn at_the_bound(at: &str, most: usize, value: impl Fn(usize) -> Value) {
    for (count, is_read) in [(most, true), (most + 1, false)] {
        let mut file = file();
        *file.pointer_mut(at).unwrap() = value(count);
        let read = parsed(&file).map(|_| ());
        let wanted = if is_read {
            Ok(())
        } else {
            Err(LicencesError::TooMuch)
        };
        assert_eq!(read, wanted, "{count} at {at}");
    }
}

#[test]
fn more_than_a_bound_allows_fails() {
    let many = |value: Value| move |count| Value::Array(vec![value.clone(); count]);
    let part = file()["parts"][0].clone();
    at_the_bound("/parts", MAX_LICENCE_PARTS, many(part));
    at_the_bound("/texts", MAX_LICENCE_TEXTS, many(json!("text")));
    at_the_bound("/parts/0/authors", MAX_LICENCE_AUTHORS, many(json!("a")));
    at_the_bound("/parts/0/texts", MAX_TEXTS_OF_A_PART, many(json!(1)));
    let long = |length| json!("n".repeat(length));
    at_the_bound("/own", MAX_LICENCE_TEXT_BYTES, long);
    at_the_bound("/texts/0", MAX_LICENCE_TEXT_BYTES, long);
    for line in [
        "name",
        "version",
        "part_of",
        "licence",
        "authors/0",
        "source",
    ] {
        at_the_bound(&format!("/parts/0/{line}"), MAX_LICENCE_LINE_BYTES, long);
    }
}

/// The page of an entry is made by the thread of the window, a row for each
/// block, so the bounds of single texts do not do.
#[test]
fn the_page_of_an_entry_has_a_bound_of_its_own() {
    let blocks = |count: usize| "a\n\n".repeat(count);
    let long = |count| json!(blocks(count));
    at_the_bound("/own", MAX_LICENCE_BLOCKS, long);
    at_the_bound("/texts/1", MAX_LICENCE_BLOCKS, long);
    // Two texts together.
    let second = |count| json!(["a", "b", blocks(count)]);
    at_the_bound("/texts", MAX_LICENCE_BLOCKS - 1, second);
    // Named again and again it is not more.
    let mut same = file();
    same["texts"][0] = long(MAX_LICENCE_BLOCKS);
    same["parts"][0]["texts"] = vec![0; MAX_TEXTS_OF_A_PART].into();
    assert_eq!(parsed(&same).unwrap().parts[0].texts.len(), 1);

    // Five authors, with what stands between them.
    let authors = |bytes: usize| {
        let last = "n".repeat(bytes - 4 * (1000 + ", ".len()));
        let one = "n".repeat(1000);
        json!([one, one, one, one, last])
    };
    at_the_bound("/parts/0/authors", MAX_LICENCE_AUTHORS_BYTES, authors);
}

#[test]
fn a_file_that_is_too_long_is_not_looked_at() {
    let mut bytes = file().to_string().into_bytes();
    bytes.resize(MAX_LICENCE_FILE_BYTES, b' ');
    assert!(parse(&bytes).is_ok());
    bytes.push(b' ');
    assert_eq!(parse(&bytes), Err(LicencesError::TooLong));
}

#[test]
fn what_the_host_says_is_what_is_read() {
    let good: ReadLicences = Arc::new(|| Ok(file().to_string().into_bytes()));
    assert_eq!(read(&good), parsed(&file()));
    let bad: ReadLicences = Arc::new(|| Err(io::ErrorKind::NotFound.into()));
    assert_eq!(read(&bad), Err(LicencesError::NotRead));
}

#[test]
fn a_file_is_read_whole_and_no_further_than_shows_that_it_is_too_long() {
    let path = std::env::temp_dir().join(format!("parties-licences-{}", std::process::id()));
    std::fs::write(&path, file().to_string()).unwrap();
    let whole = read_file(&path);
    std::fs::write(&path, vec![b' '; MAX_LICENCE_FILE_BYTES + 100]).unwrap();
    let long = read_file(&path);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(whole.unwrap(), file().to_string().into_bytes());
    let long = long.unwrap();
    assert_eq!(long.len(), MAX_LICENCE_FILE_BYTES + 1);
    assert_eq!(parse(&long), Err(LicencesError::TooLong));
    assert!(read_file(&path).is_err(), "it is gone");
}

#[test]
fn what_never_ends_is_read_no_further_and_what_breaks_off_is_an_error() {
    let endless = read_from(io::repeat(b' ')).unwrap();
    assert_eq!(parse(&endless), Err(LicencesError::TooLong));

    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::InvalidData.into())
        }
    }
    let begins_well = file().to_string();
    let broken = read_from(begins_well.as_bytes().chain(Broken));
    assert_eq!(broken.unwrap_err().kind(), io::ErrorKind::InvalidData);
}
