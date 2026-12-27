//! The numbers the library and its own Java agree on: the buttons of the
//! notification of a call (`CallService.java`), the kinds and the channels of
//! the others (`Notices.java`), the answers of a camera (`Camera.java`), and
//! whether it may be used for a photo (`Photo.java`). A number that changes here
//! changes there.
//!
//! Nothing here calls Java, so it is tested without a phone.

use parties_core::video::SourceError;
use parties_phone::notices::{Channel, Kind};
use parties_phone::orders::Order;
use parties_video::SourceKind;

use crate::photos::MayUseCamera;

/// What Java reads as no button.
pub const NO_BUTTON: i32 = 0;

/// The number of a button.
#[must_use]
pub const fn of_order(order: Order) -> i32 {
    match order {
        Order::Mute => 1,
        Order::Unmute => 2,
        Order::Leave => 3,
    }
}

/// The button Java names by its number.
#[must_use]
pub const fn order(number: i32) -> Option<Order> {
    match number {
        1 => Some(Order::Mute),
        2 => Some(Order::Unmute),
        3 => Some(Order::Leave),
        _ => None,
    }
}

/// The number Android tells the notifications of one party apart by. 1 is the
/// notification of a call.
#[must_use]
pub const fn of_kind(kind: Kind) -> i32 {
    match kind {
        Kind::Mention => 2,
        Kind::Joined => 3,
        Kind::Stream => 4,
    }
}

/// The number of a channel.
#[must_use]
pub const fn of_channel(channel: Channel) -> i32 {
    match channel {
        Channel::Mentions => 1,
        Channel::Room => 2,
    }
}

/// What a camera answers when it is asked for the next picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CameraAnswer {
    /// There was none in time: the user is being asked whether the camera may
    /// be used, or it is on its way.
    Nothing,
    Picture,
    /// There will be none any more.
    Ended(SourceError),
}

/// The answer of `Camera.next`.
#[must_use]
pub const fn camera_answer(number: i32) -> CameraAnswer {
    let camera = SourceKind::Camera;
    CameraAnswer::Ended(match number {
        0 => return CameraAnswer::Nothing,
        1 => return CameraAnswer::Picture,
        2 => SourceError::NotAllowed(camera),
        3 => SourceError::NotAskedAgain(camera),
        4 => SourceError::InUse(camera),
        5 => SourceError::Disabled(camera),
        6 => SourceError::Closed(camera),
        _ => SourceError::Unavailable("the camera failed"),
    })
}

/// The answer of `Photo.mayUseCamera`.
#[must_use]
pub const fn may_use_camera(number: i32) -> Option<MayUseCamera> {
    match number {
        0 => Some(MayUseCamera::Yes),
        1 => Some(MayUseCamera::Asked),
        2 => Some(MayUseCamera::No),
        3 => Some(MayUseCamera::NotAskedAgain),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_numbers_of_java_say_whether_the_camera_may_be_used() {
        let answers = [
            MayUseCamera::Yes,
            MayUseCamera::Asked,
            MayUseCamera::No,
            MayUseCamera::NotAskedAgain,
        ];
        assert_eq!([0, 1, 2, 3].map(may_use_camera), answers.map(Some));
        assert_eq!([-1, 4].map(may_use_camera), [None, None]);
    }

    #[test]
    fn the_numbers_of_java_are_the_answers_of_a_camera() {
        let camera = SourceKind::Camera;
        let answers = [
            CameraAnswer::Nothing,
            CameraAnswer::Picture,
            CameraAnswer::Ended(SourceError::NotAllowed(camera)),
            CameraAnswer::Ended(SourceError::NotAskedAgain(camera)),
            CameraAnswer::Ended(SourceError::InUse(camera)),
            CameraAnswer::Ended(SourceError::Disabled(camera)),
            CameraAnswer::Ended(SourceError::Closed(camera)),
        ];
        assert_eq!([0, 1, 2, 3, 4, 5, 6].map(camera_answer), answers);
        for number in [7, 8, -1] {
            let failed = CameraAnswer::Ended(SourceError::Unavailable("the camera failed"));
            assert_eq!(camera_answer(number), failed);
        }
    }

    #[test]
    fn the_numbers_of_java_are_the_buttons() {
        for (button, number) in [(Order::Mute, 1), (Order::Unmute, 2), (Order::Leave, 3)] {
            assert_eq!(of_order(button), number);
            assert_eq!(order(number), Some(button));
        }
        for number in [-1, NO_BUTTON, 4] {
            assert_eq!(order(number), None);
        }
    }

    #[test]
    fn the_numbers_of_java_are_the_kinds_and_the_channels() {
        let kinds = [Kind::Mention, Kind::Joined, Kind::Stream].map(of_kind);
        assert_eq!(kinds, [2, 3, 4]);
        let channels = [Channel::Mentions, Channel::Room].map(of_channel);
        assert_eq!(channels, [1, 2]);
    }
}
