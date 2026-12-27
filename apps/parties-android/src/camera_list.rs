//! The cameras of the phone as `Camera.java` tells them: which of them are
//! offered, and what one is opened with. Nothing here calls the system, so it
//! is tested without a phone.

use parties_video::SourceRequest;
use parties_video::source::camera_format::{CameraMode, CameraPixelFormat, choose_camera_mode};
use parties_video::source::targets::{CameraSide, MAX_CAMERA_MODES};

use crate::l10n::msg;

/// How many lines `Camera.list` has for each camera: its id, its side, how far
/// its sensor is turned, its sizes and its rates.
const LINES_PER_CAMERA: usize = 5;

/// The most cameras that are read. A phone lists a handful.
const MAX_CAMERAS: usize = 32;

/// The most ranges of rates of one camera that are read.
const MAX_RATES: usize = 64;

/// The box and the rate of a camera nobody asked for more of.
const USUAL: (u32, u32) = (1280, 720);

/// A camera of the phone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneCamera {
    /// The system's name for it, the same after a restart.
    pub id: String,
    /// Which side of the phone it is on. `None`: it is no part of the phone.
    pub side: Option<CameraSide>,
    /// By how many quarters the picture of the sensor is turned to stand
    /// upright on the phone as it is meant to be held.
    pub sensor_quarters: u8,
    /// What it offers.
    pub modes: Vec<CameraMode>,
    /// The rates it can hold itself to, each with a slowest and a fastest.
    rates: Vec<(u32, u32)>,
}

/// What a camera is opened with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    pub width: u32,
    pub height: u32,
    /// The rate may fall so low in the dark, for longer exposures.
    pub slowest: u32,
    pub fastest: u32,
}

/// The cameras that are offered, of what `Camera.list` returns: the first at
/// the front and the first at the back, in this order. The system lists the
/// one an application takes by itself first; the others of a side are further
/// lenses. One that is no part of the phone is offered where there is no other.
#[must_use]
pub fn offered(lines: &[String]) -> Vec<PhoneCamera> {
    let listed: Vec<PhoneCamera> = lines
        .chunks_exact(LINES_PER_CAMERA)
        .take(MAX_CAMERAS)
        .filter_map(read)
        .collect();
    let first = |side| listed.iter().find(|camera| camera.side == side).cloned();
    let own: Vec<PhoneCamera> = [CameraSide::Front, CameraSide::Back]
        .into_iter()
        .filter_map(|side| first(Some(side)))
        .collect();
    if own.is_empty() {
        first(None).into_iter().collect()
    } else {
        own
    }
}

/// The modes whose pictures are 16:9, to 2 %, or all where there is none: of
/// 960 x 720 and 1280 x 720 the smaller one would be chosen else, and a sensor
/// of 4:3 lists both.
fn wide(modes: Vec<CameraMode>) -> Vec<CameraMode> {
    let is_wide = |mode: &CameraMode| {
        let (width, height) = (u64::from(mode.width) * 9, u64::from(mode.height) * 16);
        width.abs_diff(height) * 50 <= height
    };
    if modes.iter().any(is_wide) {
        modes.into_iter().filter(is_wide).collect()
    } else {
        modes
    }
}

/// What a camera on this side is called.
#[must_use]
pub fn name(side: Option<CameraSide>) -> &'static str {
    match side {
        Some(CameraSide::Front) => msg::camera_front(),
        Some(CameraSide::Back) => msg::camera_back(),
        None => msg::camera_external(),
    }
}

fn read(lines: &[String]) -> Option<PhoneCamera> {
    let [id, side, sensor, sizes, rates] = lines else {
        return None;
    };
    let side = match side.as_str() {
        // CameraMetadata.LENS_FACING_FRONT, _BACK and _EXTERNAL
        "0" => Some(CameraSide::Front),
        "1" => Some(CameraSide::Back),
        "2" => None,
        _ => return None,
    };
    let rates: Vec<(u32, u32)> = rates.split(',').take(MAX_RATES).filter_map(rate).collect();
    let fastest = rates.iter().map(|&(_, fastest)| fastest).max()?;
    let modes: Vec<CameraMode> = sizes
        .split(',')
        .take(MAX_CAMERA_MODES)
        .filter_map(|size| mode(size, fastest))
        .collect();
    let modes = wide(modes);
    let sensor: u32 = sensor.parse().ok()?;
    (!modes.is_empty()).then_some(PhoneCamera {
        id: id.clone(),
        side,
        sensor_quarters: u8::try_from(sensor / 90 % 4).ok()?,
        modes,
        rates,
    })
}

/// "15-30".
fn rate(text: &str) -> Option<(u32, u32)> {
    let (slowest, fastest) = text.split_once('-')?;
    let (slowest, fastest) = (slowest.parse().ok()?, fastest.parse().ok()?);
    (slowest <= fastest && fastest > 0).then_some((slowest, fastest))
}

/// "1280x720x33333333", where the last is the shortest time from one picture
/// to the next in nanoseconds, or 0 where the system does not know it.
fn mode(text: &str, fastest: u32) -> Option<CameraMode> {
    let mut numbers = text.split('x').map(str::parse::<u64>);
    let mut next = || numbers.next()?.ok();
    let (width, height, shortest) = (next()?, next()?, next()?);
    let reached = 1_000_000_000_u64
        .checked_div(shortest)
        .and_then(|rate| u32::try_from(rate).ok())
        .map_or(fastest, |rate| rate.min(fastest));
    let mode = CameraMode {
        width: u32::try_from(width).ok()?,
        height: u32::try_from(height).ok()?,
        rate_num: reached,
        rate_den: 1,
        format: CameraPixelFormat::Other,
    };
    (mode.width > 0 && mode.height > 0 && reached > 0).then_some(mode)
}

impl PhoneCamera {
    /// What to open it with for `request`: 1280 x 720 where that says no size,
    /// or the nearest there is.
    #[must_use]
    pub fn opening(&self, request: &SourceRequest) -> Option<Opening> {
        let (width, height) = request.max_size.unwrap_or(USUAL);
        let chosen = choose_camera_mode(&self.modes, width, height, request.fps)?;
        let mode = self.modes.get(chosen)?;
        let (slowest, fastest) = self.rate(request.fps)?;
        Some(Opening {
            width: mode.width,
            height: mode.height,
            slowest,
            fastest,
        })
    }

    /// The range that ends nearest to `fps`; of those the one that lets the
    /// camera take the most time in the dark, but not less than half the rate.
    fn rate(&self, fps: u32) -> Option<(u32, u32)> {
        let rank = |&(slowest, fastest): &(u32, u32)| {
            let too_slow = slowest * 2 < fastest;
            let depth = if too_slow { fastest - slowest } else { slowest };
            (fastest.abs_diff(fps), too_slow, depth)
        };
        self.rates.iter().copied().min_by_key(rank)
    }

    /// By how many quarters a picture of it is turned clockwise to stand
    /// upright, on a display the system has turned by `display_quarters`
    /// (`Display.getRotation`). A camera at the front looks the other way, so
    /// that the display turns against it.
    #[must_use]
    pub const fn upright_quarters(&self, display_quarters: u8) -> u8 {
        let display = display_quarters % 4;
        match self.side {
            Some(CameraSide::Front) => (self.sensor_quarters + display) % 4,
            Some(CameraSide::Back) | None => (self.sensor_quarters + 4 - display) % 4,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: &str = "4032x3024x33333333,3840x2160x33333333,1920x1080x16666666,\
                         1280x720x16666666,960x720x16666666,640x480x0,640x360x0";
    const RATES: &str = "15-15,7-30,15-30,24-24,30-30,60-60";

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|&line| line.to_owned()).collect()
    }

    fn camera(side: &str, sensor: &str) -> PhoneCamera {
        let listed = lines(&["7", side, sensor, SIZES, RATES]);
        offered(&listed).pop().expect("a camera")
    }

    fn asked(max_size: Option<(u32, u32)>, fps: u32) -> SourceRequest {
        SourceRequest { fps, max_size }
    }

    #[test]
    fn one_at_the_front_and_one_at_the_back_are_offered() {
        let mut listed = Vec::new();
        // The wide one, the front, a second lens of each, and a webcam.
        for (id, side) in [("0", "1"), ("1", "0"), ("2", "1"), ("3", "0"), ("9", "2")] {
            listed.extend(lines(&[id, side, "90", SIZES, RATES]));
        }
        let cameras = offered(&listed);
        let ids: Vec<_> = cameras
            .iter()
            .map(|camera| (camera.id.as_str(), camera.side))
            .collect();
        let own = [
            ("1", Some(CameraSide::Front)),
            ("0", Some(CameraSide::Back)),
        ];
        assert_eq!(ids, own);
        // The one used last is found by its name again.
        assert_ne!(name(cameras[0].side), name(cameras[1].side));

        // The webcam where there is no other.
        let alone = offered(&listed[4 * LINES_PER_CAMERA..]);
        assert_eq!(alone.len(), 1);
        assert_eq!((alone[0].id.as_str(), alone[0].side), ("9", None));
    }

    #[test]
    fn what_cannot_be_read_is_left_out() {
        assert_eq!(offered(&[]), []);
        for broken in [
            ["0", "5", "90", SIZES, RATES],
            ["0", "null", "90", SIZES, RATES],
            ["0", "1", "null", SIZES, RATES],
            ["0", "1", "90", "", RATES],
            ["0", "1", "90", "0x720x1,1280,ax1x1,-1x2x3", RATES],
            ["0", "1", "90", SIZES, "30,30-15,0-0"],
        ] {
            assert_eq!(offered(&lines(&broken)), [], "{broken:?}");
        }
        // A camera whose lines were cut off, after a whole one.
        let cut = lines(&["0", "1", "90", SIZES, RATES, "1", "0"]);
        assert_eq!(offered(&cut).len(), 1);
    }

    #[test]
    fn a_size_is_as_fast_as_both_it_and_the_camera_are() {
        let rates: Vec<_> = camera("1", "90")
            .modes
            .iter()
            .map(|mode| mode.rate_num)
            .collect();
        // 60 a second at 1/60 s; 30 at 1/30 s; what the camera can at most
        // where the size says nothing.
        assert_eq!(rates, [30, 60, 60, 60]);
        let slow = lines(&["0", "1", "90", SIZES, "15-30"]);
        let slow = offered(&slow).pop().expect("a camera");
        assert!(slow.modes.iter().all(|mode| mode.rate_num == 30));
    }

    #[test]
    fn it_is_opened_at_720_and_30_unless_more_is_asked() {
        let camera = camera("1", "90");
        let usual = Opening {
            width: 1280,
            height: 720,
            slowest: 15,
            fastest: 30,
        };
        assert_eq!(camera.opening(&asked(None, 30)), Some(usual));
        assert_eq!(camera.opening(&asked(Some((1280, 720)), 30)), Some(usual));
        let more = Opening {
            width: 1920,
            height: 1080,
            slowest: 60,
            fastest: 60,
        };
        assert_eq!(camera.opening(&asked(Some((1920, 1080)), 60)), Some(more));
        let rates: Vec<_> = [15, 24, 50]
            .into_iter()
            .map(|fps| camera.opening(&asked(None, fps)).expect("it opens"))
            .map(|opening| (opening.slowest, opening.fastest))
            .collect();
        assert_eq!(rates, [(15, 15), (24, 24), (60, 60)]);
    }

    #[test]
    fn a_picture_is_wide_where_the_camera_has_such_a_one() {
        let sizes = |listed: &str| -> Vec<(u32, u32)> {
            let listed = lines(&["0", "1", "90", listed, RATES]);
            let camera = offered(&listed).pop().expect("a camera");
            let modes = camera.modes.iter();
            modes.map(|mode| (mode.width, mode.height)).collect()
        };
        // A height of whole blocks, 1088 for 1080, is as good.
        let mixed = "960x720x0,1024x768x0,1280x720x0,1920x1088x0,1920x1200x0";
        assert_eq!(sizes(mixed), [(1280, 720), (1920, 1088)]);
        let narrow = "960x720x0,1440x1080x0";
        assert_eq!(sizes(narrow), [(960, 720), (1440, 1080)]);
    }

    /// Of ranges that all go very low, the one that goes the least.
    #[test]
    fn it_does_not_get_slower_in_the_dark_than_it_has_to() {
        let listed = lines(&["0", "1", "90", SIZES, "1-30,7-30"]);
        let camera = offered(&listed).pop().expect("a camera");
        let opening = camera.opening(&asked(None, 30)).expect("it opens");
        assert_eq!((opening.slowest, opening.fastest), (7, 30));
    }

    /// The angles are those of Android's reference for a phone whose sensors
    /// lie as in nearly all: 90 degrees at the back, 270 at the front.
    #[test]
    fn a_picture_stands_upright_however_the_phone_is_held() {
        let turned = |side, sensor| {
            let camera = camera(side, sensor);
            [0, 1, 2, 3].map(|display| camera.upright_quarters(display))
        };
        // Upright, on its left side, upside down, on its right side.
        assert_eq!(turned("1", "90"), [1, 0, 3, 2]);
        assert_eq!(turned("0", "270"), [3, 0, 1, 2]);
        assert_eq!(turned("2", "0"), [0, 3, 2, 1]);
    }
}
