//! Which fonts may draw a text of one weight, and in which order they are
//! asked. The toolkit has cosmic-text tell, of which this workspace builds a
//! corrected copy (`vendor/cosmic-text`, why: the root `Cargo.toml`): it
//! keeps the range of weights of each font, where the released one opens every
//! font of the system again for every style of text. What it answers has to
//! stay what it is without that. The next release of cosmic-text is held to
//! this too before the copy goes.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use cosmic_text::{
    Attrs, FontMatchKey, FontSystem, Weight,
    fontdb::{Database, ID, Source},
};

/// A font of every weight from 100 to 900 whose tables name it Regular.
const VARIABLE_FONT: &[u8] = include_bytes!("../fonts/Inter.ttf");

/// The axis `wght` of [`VARIABLE_FONT`]: both ends, a weight between them,
/// and one beyond.
const WEIGHTS: [u16; 4] = [100, 650, 900, 950];

/// A font in a folder for temporary files, which goes with this.
struct FontFile(PathBuf);

impl FontFile {
    fn new(name: &str) -> Self {
        let name = format!("font-matches-{name}-{}.ttf", std::process::id());
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        fs::write(&path, VARIABLE_FONT).expect("the font can be written");
        Self(path)
    }

    fn database(&self) -> Database {
        let mut fonts = Database::new();
        fonts.load_font_file(&self.0).expect("the font can be read");
        assert_eq!(fonts.len(), 1);
        fonts
    }

    fn take_away(&self) {
        fs::remove_file(&self.0).expect("nothing holds the font");
    }
}

impl Drop for FontFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// [`VARIABLE_FONT`] without its axes: their table under a name nobody asks for.
fn font_of_one_weight() -> Vec<u8> {
    let mut font = VARIABLE_FONT.to_vec();
    let tables = usize::from(u16::from_be_bytes([font[4], font[5]]));
    let axes = font[12..]
        .chunks_exact_mut(16)
        .take(tables)
        .find(|table| table.starts_with(b"fvar"))
        .expect("a variable font has axes");
    axes[..4].copy_from_slice(b"fvaq");
    font
}

fn matches(fonts: &mut FontSystem, weight: u16) -> Arc<Vec<FontMatchKey>> {
    fonts.get_font_matches(&Attrs::new().weight(Weight(weight)))
}

/// What a system with these `fonts` answers that has not looked into any yet.
fn matches_anew(fonts: &Database, weight: u16) -> Arc<Vec<FontMatchKey>> {
    let mut fonts = FontSystem::new_with_locale_and_db("en-US".into(), fonts.clone());
    matches(&mut fonts, weight)
}

fn add(fonts: &mut FontSystem, font: Vec<u8>) -> ID {
    let added = fonts
        .db_mut()
        .load_font_source(Source::Binary(Arc::new(font)));
    assert_eq!(added.len(), 1);
    added[0]
}

#[test]
fn a_font_is_looked_into_once_for_all_weights() {
    let file = FontFile::new("once");
    let fonts = file.database();
    let expected = WEIGHTS.map(|weight| matches_anew(&fonts, weight));
    let mut system = FontSystem::new_with_locale_and_db("en-US".into(), fonts.clone());
    matches(&mut system, 700);

    file.take_away();

    for (weight, expected) in WEIGHTS.into_iter().zip(expected) {
        assert_eq!(matches(&mut system, weight), expected, "weight {weight}");
    }
    assert_ne!(
        matches_anew(&fonts, 650),
        matches(&mut system, 650),
        "a system that never saw the file cannot know its weights"
    );
}

#[test]
fn a_font_that_could_not_be_read_is_looked_into_again() {
    let file = FontFile::new("again");
    let fonts = file.database();
    let expected = matches_anew(&fonts, 650);
    let mut system = FontSystem::new_with_locale_and_db("en-US".into(), fonts.clone());

    file.take_away();
    assert_eq!(matches(&mut system, 700), matches_anew(&fonts, 700));
    fs::write(&file.0, VARIABLE_FONT).expect("the font can be written");

    assert_eq!(matches(&mut system, 650), expected);
}

/// Two applications of one process share what is known of the fonts of the
/// system in a debug build. The next font of each has the same number.
#[test]
fn a_font_added_to_one_system_is_nothing_to_another() {
    let mut one = FontSystem::new();
    let mut made_before = FontSystem::new();
    let of_the_system = one.db().len();
    let variable = add(&mut one, VARIABLE_FONT.to_vec());
    matches(&mut one, 650);
    let mut made_after = FontSystem::new();

    for other in [&mut made_before, &mut made_after] {
        assert_eq!(other.db().len(), of_the_system);
        assert!(other.db().face(variable).is_none());
        let single = add(other, font_of_one_weight());
        assert_eq!(single, variable, "else this shows nothing");
    }

    for weight in WEIGHTS {
        for system in [&mut one, &mut made_before, &mut made_after] {
            let expected = matches_anew(system.db(), weight);
            assert!(matches(system, weight) == expected, "weight {weight}");
        }
    }
    let [variable, single] = [VARIABLE_FONT.to_vec(), font_of_one_weight()].map(|font| {
        let mut fonts = Database::new();
        fonts.load_font_data(font);
        matches_anew(&fonts, 650)
    });
    assert_ne!(variable, single, "the two fonts can be told apart");
}
