//! "Storage" on a phone: what the kept pictures and plugins take, and the
//! button that lets go of them.

mod common;

use common::{
    looks::{SIZES, cut, look, restless, texts},
    own::{me, page_at},
    phone::{Phone, SIZE},
};
use parties_ui::{Command, fixtures};

fn in_state(name: &str, size: (u32, u32)) -> Phone {
    let mut state = me();
    state.storage = fixtures::glass_storage(name).expect("a state");
    let mut phone = page_at(state, "storage", size);
    phone.sent();
    phone
}

#[test]
fn the_page_says_what_there_is_and_offers_what_it_can_do() {
    let both = "96.0 MB in 412 pictures, 23.4 MB for plugins";
    for size in SIZES {
        for (name, says, clears) in [
            ("both", both, true),
            ("pictures", "96.0 MB in 412 pictures", true),
            ("plugins", "23.4 MB for plugins", true),
            ("nothing", "Nothing kept right now", false),
        ] {
            let mut phone = in_state(name, size);
            let what = format!("{name} at {size:?}");
            assert_eq!(texts(&phone, "phone-storage-kept"), ["In use", says]);
            look(&mut phone, &what, false);
            assert_eq!(cut(&phone), [""; 0], "{what}");
            assert_eq!(phone.bounds("phone-storage-clear").3, 52.0, "{what}");
            let is_dim = phone.window.has_class("phone-storage-clear", "dim");
            assert_eq!(is_dim, !clears, "{what}");
            phone.press("phone-storage-clear");
            let sent = phone.sent();
            assert_eq!(sent.contains(&Command::ClearStorage), clears, "{what}");
            assert_eq!(restless(&mut phone), 0, "{what}");
        }
        // Where nothing can be kept the line is alone.
        let mut phone = in_state("no-place", size);
        let says = texts(&phone, "phone-storage-kept");
        assert_eq!(says, ["Nothing is kept on this phone."]);
        assert!(!phone.exists("phone-storage-clear"));
        assert_eq!(cut(&phone), [""; 0], "{size:?}");
    }
}

#[test]
fn clear_lets_go_of_all_of_it_once() {
    let mut phone = in_state("both", SIZE);
    phone.press("phone-storage-clear");
    assert_eq!(phone.sent(), [Command::ClearStorage]);
    let says = texts(&phone, "phone-storage-kept");
    assert_eq!(says, ["In use", "Nothing kept right now"]);
    phone.press("phone-storage-clear");
    assert_eq!(phone.sent(), []);
}

/// The toolkit keeps what is said for its tools alone.
#[cfg(feature = "mcp")]
#[test]
fn the_button_says_what_it_clears_and_the_line_that_nothing_is_left() {
    let mut phone = in_state("plugins", SIZE);
    let says = |phone: &mut Phone, id: &str, what: &str| {
        let element = phone.window.tree.get_element_by_id_mut(id);
        element.expect("an element").description(what)
    };
    assert_eq!(
        says(&mut phone, "phone-storage-clear", "a11y_name").as_deref(),
        Some("Clear pictures and plugins")
    );
    assert_eq!(says(&mut phone, "phone-storage-kept", "a11y_role"), None);
    phone.press("phone-storage-clear");
    assert_eq!(
        says(&mut phone, "phone-storage-kept", "a11y_role").as_deref(),
        Some("status")
    );
}
