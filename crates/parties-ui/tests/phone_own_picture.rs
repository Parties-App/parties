//! Where the user's picture comes from on a phone: the sheet with the camera and
//! the photos, from each button that changes the picture, and what stands there
//! when the camera may not be used.

mod common;

use common::{
    entrance,
    looks::{SIZES, cut, look, safe_area, texts},
    own,
    phone::{Phone, SIZE},
};
use parties_ui::{
    Command,
    model::{OwnPictureMenu, ShellState},
    view_model::Abilities,
};

const SHEET: &str = "phone-picture-sheet";
const TAKE: &str = "phone-picture-take";
const CHOOSE: &str = "phone-picture-choose";
const REFUSED: &str = "phone-picture-refused";

/// A button that changes the picture.
struct Place {
    button: &'static str,
    state: fn() -> ShellState,
    goes_there: fn(&mut Phone),
    /// What the button asks for where no photo can be taken, and "Choose from
    /// photos" where one can.
    chooses: Command,
}

fn places() -> [Place; 3] {
    [
        Place {
            button: "phone-change-picture",
            state: own::me,
            goes_there: |phone| {
                phone.press("phone-tab-you");
                own::go_to(phone, "name");
            },
            chooses: Command::ChangePicture,
        },
        Place {
            button: "phone-choose-picture",
            state: || entrance::first_start("Mila"),
            goes_there: |_| {},
            chooses: Command::ChangePicture,
        },
        Place {
            button: "phone-picture-another",
            state: entrance::picture,
            goes_there: |_| {},
            chooses: Command::ChooseAnotherPicture,
        },
    ]
}

impl Place {
    /// A phone that is there, and takes photos or does not.
    fn phone(&self, size: (u32, u32), takes_photos: bool) -> Phone {
        let mut phone = Phone::sized(entrance::home(), size, safe_area(size));
        phone.window.model.set_abilities(Abilities {
            takes_photos,
            ..Abilities::ALL
        });
        phone.change(|shown| *shown = (self.state)());
        (self.goes_there)(&mut phone);
        phone.sent();
        phone
    }

    /// The same with the sheet open.
    fn sheet(&self, size: (u32, u32)) -> Phone {
        let mut phone = self.phone(size, true);
        phone.press(self.button);
        assert_eq!(phone.sent(), [Command::OpenOwnPictureMenu]);
        assert!(phone.exists(SHEET), "from {}", self.button);
        phone
    }
}

fn refuse(phone: &mut Phone) {
    phone.change(|state| state.profile.picture_menu = Some(OwnPictureMenu::CameraRefused));
    phone.sent();
}

#[test]
fn every_button_that_changes_the_picture_asks_where_it_comes_from() {
    for place in places() {
        let mut phone = place.sheet(SIZE);
        assert_eq!(
            texts(&phone, SHEET),
            ["Your picture", "Take a photo", "Choose from photos"]
        );
        for row in [TAKE, CHOOSE] {
            assert_eq!(phone.bounds(row).3, 52.0, "{row}");
        }
        phone.tap_in_sheet(TAKE);
        assert_eq!(phone.sent(), [Command::CloseMenus, Command::TakePicture]);
        assert!(!phone.exists(SHEET), "it goes with the tap");

        let mut phone = place.sheet(SIZE);
        phone.tap_in_sheet(CHOOSE);
        assert_eq!(phone.sent(), [Command::CloseMenus, place.chooses]);
        assert!(!phone.exists(SHEET));
    }
}

#[test]
fn a_phone_that_takes_no_photos_asks_for_a_file_at_once() {
    for place in places() {
        let mut phone = place.phone(SIZE, false);
        phone.press(place.button);
        assert_eq!(phone.sent(), [place.chooses]);
        assert!(!phone.exists("sheet"), "from {}", place.button);
    }
}

#[test]
fn the_picture_of_a_party_is_no_photo_of_the_user() {
    let [.., place] = places();
    let mut phone = place.phone(SIZE, true);
    phone.change(|state| state.crop.as_mut().expect("a picture").for_party = true);
    phone.press(place.button);
    assert_eq!(phone.sent(), [Command::ChooseAnotherPicture]);
}

#[test]
fn every_way_out_of_the_sheet_leaves_the_page_as_it_was() {
    type Leaves = fn(&mut Phone, &str);
    let ways: [(&str, Leaves); 3] = [
        ("back", |phone, _| assert!(phone.back())),
        ("beside", |phone, _| phone.tap((195.0, 60.0))),
        ("drag", |phone, sheet| {
            let (x, y, width, _) = phone.in_sheet(sheet);
            let from = (x + width / 2.0, y + 10.0);
            phone.swipe(from, (from.0, from.1 + 500.0));
        }),
    ];
    for place in places() {
        for (way, leaves) in ways {
            let mut phone = place.phone(SIZE, true);
            let before = phone.window.model.snapshot();
            phone.press(place.button);
            phone.sent();
            leaves(&mut phone, SHEET);
            assert_eq!(phone.sent(), [Command::CloseMenus], "{way}");
            assert!(!phone.exists(SHEET) && phone.exists(place.button), "{way}");
            assert_eq!(phone.window.model.snapshot(), before, "{way}");

            refuse(&mut phone);
            leaves(&mut phone, REFUSED);
            assert_eq!(phone.sent(), [Command::CloseMenus], "{way}");
            assert_eq!(phone.window.model.snapshot(), before, "{way}");
        }
    }
}

#[test]
fn a_camera_that_may_not_be_used_leads_to_the_settings_or_away() {
    for place in places() {
        for (button, command) in [
            ("phone-picture-settings", Command::OpenPhoneSettings),
            ("phone-picture-cancel", Command::CloseMenus),
        ] {
            let mut phone = place.phone(SIZE, true);
            refuse(&mut phone);
            assert_eq!(
                texts(&phone, REFUSED),
                [
                    "Parties may not use the camera",
                    "Allow the camera in the settings of your phone. Until then everything else \
                     goes on as before.",
                    "Open settings",
                    "Cancel",
                ]
            );
            phone.tap_in_sheet(button);
            assert_eq!(phone.sent(), [command]);
            assert!(!phone.exists("sheet") && phone.exists(place.button));
        }
    }
}

#[test]
fn both_sheets_fit_every_window() {
    for size in SIZES {
        for is_wide in [false, true] {
            for place in places() {
                let mut phone = place.phone(size, true);
                if is_wide {
                    phone.wider_texts();
                }
                for menu in [OwnPictureMenu::New, OwnPictureMenu::CameraRefused] {
                    phone.change(|state| state.profile.picture_menu = Some(menu));
                    assert!(phone.exists("sheet"));
                    look(&mut phone, &format!("{menu:?} at {size:?}"), is_wide);
                    assert_eq!(cut(&phone), [] as [String; 0], "{menu:?} at {size:?}");
                }
            }
        }
    }
}

/// The second tap of two on the button would take a photo.
#[test]
fn the_sheet_hears_a_tap_only_once_it_was_on_show() {
    let [place, ..] = places();
    for (gap, hears) in [(60, false), (390, false), (410, true)] {
        let mut phone = place.phone(SIZE, true);
        let (x, y, width, height) = phone.bounds(place.button);
        phone.touch((x + width / 2.0, y + height / 2.0));
        phone.window.pass();
        phone.advance(gap);
        phone.sent();
        let (x, y, width, height) = phone.in_sheet(TAKE);
        phone.touch((x + width / 2.0, y + height / 2.0));
        phone.window.pass();
        let heard = [Command::CloseMenus, Command::TakePicture];
        let expected: &[Command] = if hears { &heard } else { &[] };
        assert_eq!(phone.sent(), expected, "after {gap} ms");
    }
}

#[test]
fn the_keyboard_goes_through_the_sheet_and_back_to_the_button() {
    for place in places() {
        let mut phone = place.phone(SIZE, true);
        for _ in 0..30 {
            if phone.window.focused().as_deref() == Some(place.button) {
                break;
            }
            phone.window.key("Tab");
        }
        phone.window.key("Enter");
        phone.settle();
        assert!(phone.exists(SHEET), "from {}", place.button);
        let mut order: Vec<_> = (0..2)
            .map(|_| {
                phone.window.key("Tab");
                phone.window.focused().unwrap_or_default()
            })
            .collect();
        order.sort();
        assert_eq!(order, [CHOOSE, TAKE]);
        phone.window.key("Escape");
        phone.settle();
        assert!(!phone.exists(SHEET));
        assert_eq!(phone.window.focused().as_deref(), Some(place.button));
    }
}
