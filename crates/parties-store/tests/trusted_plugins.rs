//! What the user answered about the plugins of parties: what an answer is
//! about, how many are kept, and a row that somebody else wrote.

mod common;

use common::dir;
use parties_identity::SigningKey;
use parties_store::Store;
use parties_store::settings::{MAX_TRUSTED_PLUGINS, PluginSettings, TrustedPlugin};
use rusqlite::Connection;

fn plugin(party: u8, plugin: &str, publisher: &str) -> TrustedPlugin {
    TrustedPlugin {
        party: SigningKey::from_seed(&[party; 32]).public_key(),
        plugin: plugin.to_owned(),
        publisher: publisher.to_owned(),
    }
}

/// An answer is about a plugin of one maker in one party, in the next run too.
#[test]
fn an_answer_is_about_one_party_one_plugin_and_one_maker() {
    let dir = dir();
    let path = dir.path().join("client.sqlite");
    let cards = plugin(1, "org.example.cards", "Harbour  Works & Sons");
    let mut store = Store::open(&path).expect("a store");
    let mut settings = PluginSettings::default();
    assert!(!settings.trusts(&cards));
    settings.trust(cards.clone());
    store.set_plugin_settings(&settings).expect("written");
    drop(store);

    let read = Store::open(&path).and_then(|store| store.plugin_settings());
    let mut settings = read.expect("read");
    assert!(settings.trusts(&cards));
    for other in [
        plugin(2, &cards.plugin, &cards.publisher),
        plugin(1, "org.example.chess", &cards.publisher),
        plugin(1, &cards.plugin, "Somebody Else"),
    ] {
        assert!(!settings.trusts(&other), "{other:?}");
    }
    // The maker of it is another now. The one before is one more stranger.
    let other = plugin(1, &cards.plugin, "Somebody Else");
    settings.trust(other.clone());
    assert!(settings.trusts(&other));
    assert!(!settings.trusts(&cards));
}

#[test]
fn for_one_answer_too_many_the_oldest_goes() {
    let mut settings = PluginSettings::default();
    let one = |number: usize| plugin(1, &format!("org.example.p{number}"), "Harbour Works");
    for number in 0..=MAX_TRUSTED_PLUGINS {
        settings.trust(one(number));
    }
    // An answer that is given again is a new one and no second one.
    settings.trust(one(1));
    assert_eq!(settings.trusted().len(), MAX_TRUSTED_PLUGINS);
    assert!(!settings.trusts(&one(0)));
    assert_eq!(settings.trusted().last(), Some(&one(1)));

    let mut store = Store::open_in_memory().expect("a store");
    store.set_plugin_settings(&settings).expect("written");
    assert_eq!(store.plugin_settings().expect("read"), settings);
}

/// A row is read whatever it holds, and only whole lines of it count.
#[test]
fn a_line_that_cannot_be_right_is_no_answer() {
    let dir = dir();
    let path = dir.path().join("client.sqlite");
    let cards = plugin(1, "org.example.cards", "Harbour Works");
    let mut store = Store::open(&path).expect("a store");
    let mut settings = PluginSettings::default();
    settings.trust(cards.clone());
    // What would be two lines, or too long, is not written.
    settings.trust(plugin(2, "org.example.cards", "A\nB"));
    settings.trust(plugin(3, "org example", "A"));
    settings.trust(plugin(4, &"x".repeat(65), "A"));
    store.set_plugin_settings(&settings).expect("written");
    assert_eq!(
        store.plugin_settings().expect("read").trusted(),
        std::slice::from_ref(&cards)
    );

    let key = cards.party;
    let text = format!("\nnonsense\n{key}\n{key} \nx org.example.a B\n{key} org.example.b B\n");
    Connection::open(&path)
        .and_then(|conn| conn.execute("UPDATE settings SET value = ?1", [text]))
        .expect("another program writes it");
    let read = store.plugin_settings().expect("read");
    assert_eq!(read.trusted(), [plugin(1, "org.example.b", "B")]);
}
