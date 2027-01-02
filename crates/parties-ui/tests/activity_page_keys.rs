//! Who has the keyboard while the page of an activity is in its frame: the bar, the
//! page, the frame itself while nothing in it takes a key, and the page again.

mod activity_frame;
mod common;

use activity_frame::{LARGE, SMALL, drawn, focus, page, stand, stands, taken};
use common::Harness;
use parties_plugin_api::page::{Action, Weight};
use parties_ui::{
    ShellModel,
    fixtures::{activities::POKER, plugin_pages::Thing},
    model::PageStands,
};

/// What a page is in order: the bar first, then what the plugin drew, then the
/// rest of the window.
#[test]
fn tab_goes_from_the_bar_into_the_page_and_out() {
    let mut shell = Harness::with(page(PageStands::Open));
    drawn(&mut shell);
    let element = shell.tree.get_element_by_id_mut("activity-page-close");
    element.expect("the cross").focus();
    shell.pass();
    let mut stops = Vec::new();
    for _ in 0..3 {
        shell.key("Tab");
        stops.extend(shell.focused());
    }
    assert_eq!(stops[..2], ["page:go", "in page:say-field"], "{stops:?}");
    assert!(
        !stops[2].contains("say") && !stops[2].contains("go"),
        "{stops:?}"
    );
}

/// A question that came after a key was pressed takes the keyboard, on the way
/// out.
#[test]
fn the_question_after_an_unexpected_end_starts_on_the_way_out() {
    for by_key in [true, false] {
        let mut shell = Harness::with(page(PageStands::Opening));
        let line = format!("activity-{}", POKER.id);
        if by_key {
            let element = shell.tree.get_element_by_id_mut(&line);
            element.expect("its line").focus();
            shell.pass();
            shell.key("Enter");
        } else {
            shell.click(&line);
        }
        let mut state = shell.model.snapshot();
        state.activities.page.as_mut().expect("a page").stands = stand("again");
        shell.model.apply(state);
        shell.pass();
        shell.pass();
        let on_the_way_out = shell.focused().as_deref() == Some("activity-page-leave");
        assert_eq!(on_the_way_out, by_key, "{:?}", shell.focused());
        shell.click("activity-page-again");
        let page = shell.model.snapshot().activities.page.expect("it is open");
        assert_eq!(page.stands, PageStands::Open);
    }
}

/// Nobody hears of what is done on a page whose party is away: neither a press
/// reaches it, nor a letter into the field the user was writing in, nor Tab.
#[test]
fn a_page_without_its_party_takes_nothing() {
    let mut shell = Harness::with(page(PageStands::Open));
    let acted = drawn(&mut shell);
    shell.click("page:say");
    shell.key("a");
    assert_eq!(taken(&acted).len(), 1);

    stands(&mut shell, PageStands::Lost);
    for key in ["b", "Enter", "Space"] {
        shell.key(key);
    }
    let at = shell.bounds("page:go");
    shell.click_at((at.0 + at.2 / 2.0, at.1 + at.3 / 2.0));
    focus(&mut shell, "activity-page-close");
    shell.key("Tab");
    let next = shell.focused().expect("something has it");
    assert!(!next.contains("page:"), "{next}");
    shell.key("Enter");
    assert_eq!(taken(&acted), []);

    let (mut shell, acted) = (Harness::with(page(PageStands::Lost)), acted);
    let again = drawn(&mut shell);
    stands(&mut shell, PageStands::Open);
    shell.click("page:go");
    assert_eq!((taken(&acted), taken(&again).len()), (vec![], 1));
    focus(&mut shell, "activity-page-close");
    shell.key("Tab");
    assert_eq!(shell.focused().as_deref(), Some("page:go"));
}

/// The button that was pressed by a key goes with what it did, and so does the
/// field of a page that is over. Tab goes on in the bar over it, and no key that
/// is pressed meanwhile does anything.
#[test]
fn the_keyboard_stays_with_the_page_when_what_had_it_is_gone() {
    let asks = || {
        let mut shell = Harness::with(page(PageStands::Open));
        drawn(&mut shell);
        shell.click("page:say");
        stands(&mut shell, stand("silent"));
        shell
    };
    let mut shells = vec![("a field", asks())];
    for name in ["silent", "not-sent", "updated", "again"] {
        let mut shell = Harness::with(page(stand(name)));
        focus(&mut shell, "activity-page-again");
        shell.key("Enter");
        shell.pass();
        assert!(!shell.exists("activity-page-again"), "{name}");
        shells.push((name, shell));
    }
    for (name, mut shell) in shells {
        let before = shell.model.snapshot().activities.page;
        let is_over = matches!(&before, Some(page) if matches!(page.stands, PageStands::Over(_)));
        assert_eq!(shell.focused().as_deref(), Some("activity-page"), "{name}");
        for key in ["Enter", "Space"] {
            shell.key(key);
        }
        assert_eq!(shell.model.snapshot().activities.page, before, "{name}");
        shell.key("Tab");
        let next = shell.focused().expect("something has it");
        let first = ["activity-page-screen", "activity-page-end"][usize::from(is_over)];
        assert_eq!(next, first, "{name}");
    }
}

/// Who has the keyboard in the bar keeps it, whatever becomes of the page, and who
/// presses by hand is given none.
#[test]
fn a_page_takes_the_keyboard_from_nothing_else() {
    let bar = [
        (LARGE, "activity-page-close"),
        (LARGE, "activity-page-end"),
        (SMALL, "activity-page-close"),
        (SMALL, "activity-page-more"),
    ];
    for (size, id) in bar {
        let model = ShellModel::new(page(PageStands::Open));
        let mut shell = Harness::on_model_in(model, false, size);
        drawn(&mut shell);
        focus(&mut shell, id);
        for now in [stand("silent"), PageStands::Opening, PageStands::Lost] {
            stands(&mut shell, now.clone());
            assert_eq!(shell.focused().as_deref(), Some(id), "{now:?}");
        }
    }
    let mut shell = Harness::with(page(stand("silent")));
    shell.click("activity-page-again");
    shell.pass();
    assert_eq!(shell.focused(), None);
}

/// What may come between a page that is live and the same one live again.
fn breaks() -> [Vec<PageStands>; 3] {
    let (lost, starts) = (PageStands::Lost, PageStands::StartingAgain);
    [vec![lost.clone()], vec![starts.clone()], vec![lost, starts]]
}

fn breaks_off(shell: &mut Harness, breaks: &[PageStands]) {
    for now in breaks {
        stands(shell, now.clone());
        assert_eq!(shell.focused().as_deref(), Some("activity-page"), "{now:?}");
    }
}

/// Who is typing when the connection goes types on when it is back, at the letter
/// where they were.
#[test]
fn a_field_has_the_keyboard_back_when_its_page_is_live_again() {
    for breaks in breaks() {
        let mut shell = Harness::with(page(PageStands::Open));
        let acted = drawn(&mut shell);
        shell.click("page:say");
        for key in ["a", "b", "ArrowLeft"] {
            shell.key(key);
        }
        taken(&acted);
        for _ in 0..2 {
            breaks_off(&mut shell, &breaks);
            shell.key("x");
            assert_eq!(taken(&acted), [], "{breaks:?}");
            stands(&mut shell, PageStands::Open);
            let has = shell.focused();
            assert_eq!(has.as_deref(), Some("in page:say-field"), "{breaks:?}");
        }
        shell.key("c");
        let typed = Action::Typed("say".to_owned(), "acb".to_owned());
        assert_eq!(taken(&acted), [typed], "{breaks:?}");
    }
}

/// So does a button that was reached by Tab.
#[test]
fn a_button_has_the_keyboard_back_too() {
    for breaks in breaks() {
        let mut shell = Harness::with(page(PageStands::Open));
        drawn(&mut shell);
        focus(&mut shell, "activity-page-close");
        shell.key("Tab");
        assert_eq!(shell.focused().as_deref(), Some("page:go"));
        breaks_off(&mut shell, &breaks);
        stands(&mut shell, PageStands::Open);
        let has = shell.focused();
        assert_eq!(has.as_deref(), Some("page:go"), "{breaks:?}");
    }
}

/// Whoever went on with the keyboard keeps it, and what is not on the page any more
/// gets nothing: then the frame has it, as before.
#[test]
fn the_keyboard_goes_back_to_nothing_that_is_gone_and_from_nobody() {
    for breaks in breaks() {
        let writes = || {
            let mut shell = Harness::with(page(PageStands::Open));
            drawn(&mut shell);
            shell.click("page:say");
            breaks_off(&mut shell, &breaks);
            shell
        };
        let mut shell = writes();
        shell.key("Tab");
        let went = shell.focused();
        assert_ne!(went.as_deref(), Some("activity-page"));
        stands(&mut shell, PageStands::Open);
        assert_eq!(shell.focused(), went, "{breaks:?}");

        let mut shell = writes();
        let page = shell.model.snapshot().activities.page.expect("a page");
        let board = shell.model.page_board(page.number).expect("its board");
        board.show(&Thing::button("go", Weight::Primary, "Go").page());
        stands(&mut shell, PageStands::Open);
        assert_eq!(
            shell.focused().as_deref(),
            Some("activity-page"),
            "{breaks:?}"
        );
    }
}
