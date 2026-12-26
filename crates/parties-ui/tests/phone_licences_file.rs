//! The page "Licences" while its file is on its way, when that is there and
//! when it cannot be read.

mod common;

use common::{
    looks::{restless, texts},
    own::{me, page},
};
use parties_ui::{Command, fixtures::app::licences::brought, model::Licences};

#[test]
fn a_file_that_takes_long_is_said_to_be_on_its_way() {
    let mut phone = page(brought(me()), "about");
    phone.slow_core();
    phone.window.click("phone-about-licences");
    phone.window.pass();
    assert!(phone.exists("phone-licences"));
    phone.advance(500);
    assert!(!phone.exists("phone-licences-loading"), "too early");
    phone.advance(150);
    phone.window.pass();
    let words = phone.window.text("phone-licences-loading");
    assert_eq!(words, "The licences are on their way.");
    phone.settle();
    assert_eq!(restless(&mut phone), 0);
    assert!(phone.exists("phone-licences-loading"));
    phone.answer();
    phone.settle();
    assert!(!phone.exists("phone-licences-loading"));
    assert!(phone.exists("phone-licence-own"));
}

#[test]
fn the_list_fades_in_only_after_a_slow_file() {
    // Before the line that says so is due, and long after it came.
    for (millis, is_slow) in [(450, false), (3000, true)] {
        let mut phone = page(brought(me()), "about");
        phone.with_motion();
        phone.slow_core();
        phone.window.click("phone-about-licences");
        phone.window.pass();
        phone.advance(millis);
        // The line fades in as well.
        if is_slow {
            phone.advance(1000);
        }
        assert_eq!(phone.exists("phone-licences-loading"), is_slow);
        assert!(!phone.window.tree.has_active_timeline(), "{millis} ms");
        phone.answer();
        phone.advance(30);
        assert!(phone.exists("phone-licence-own"));
        let moves = phone.window.tree.has_active_timeline();
        assert_eq!(moves, is_slow, "{millis} ms");
        phone.settle();
        assert!(!phone.window.tree.has_active_timeline(), "it came");
    }
}

#[test]
fn a_file_that_cannot_be_read_can_be_tried_again() {
    let mut phone = page(brought(me()), "about");
    phone.slow_core();
    phone.press("phone-about-licences");
    phone.forget();
    phone.change(|state| state.app.licences = Some(Licences::Failed));
    assert!(!phone.exists("phone-licences"), "there is no panel");
    assert_eq!(
        texts(&phone, "phone-licences-failed")[..],
        [
            "The licences could not be opened",
            "Try again. If it does not help, install Parties again: a part of it is missing or \
             damaged."
        ]
    );
    phone.sent();
    phone.press("phone-licences-again");
    assert_eq!(phone.sent(), [Command::ReadLicences]);
    phone.change(|state| state.app.licences = Some(Licences::Reading));
    assert!(phone.exists("phone-licences"));
    assert!(!phone.exists("phone-licences-failed"));
    phone.answer();
    phone.settle();
    assert!(phone.exists("phone-licence-own"));
}
