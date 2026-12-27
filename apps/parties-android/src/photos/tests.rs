use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;

use super::*;

/// What the camera application does once it is opened.
#[derive(Clone, Copy)]
enum Does {
    /// It writes this and says that a photo was taken.
    Takes(&'static [u8]),
    /// It writes this, and the user goes back all the same.
    IsLeftAfter(&'static [u8]),
    /// There is none, which the main thread of Java finds out.
    IsMissing,
    /// Java does not even hear of it.
    IsNotAsked,
}

/// A phone whose user says these things to the question for the camera, one
/// each time it is looked for, and the last one from then on.
struct Phone {
    choices: Arc<Choices>,
    says: Mutex<VecDeque<Option<MayUseCamera>>>,
    does: Does,
    asked: AtomicUsize,
    forgotten: AtomicUsize,
    shown: Mutex<Vec<PathBuf>>,
}

impl CameraApplication for Phone {
    fn may_use_camera(&self) -> Option<MayUseCamera> {
        let mut says = self.says.lock().expect("no test panics");
        if says.len() > 1 {
            says.pop_front().expect("there are more")
        } else {
            says[0]
        }
    }

    fn ask(&self) {
        self.asked.fetch_add(1, Ordering::Relaxed);
    }

    fn forget(&self) {
        self.forgotten.fetch_add(1, Ordering::Relaxed);
    }

    fn take(&self, number: i32, photo: &Path) -> bool {
        assert!(!photo.exists(), "the file is a new one");
        self.shown
            .lock()
            .expect("no test panics")
            .push(photo.to_owned());
        let answer = match self.does {
            Does::Takes(content) => {
                fs::write(photo, content).expect("there is a directory for it");
                Some(vec!["taken".to_owned()])
            }
            Does::IsLeftAfter(content) => {
                fs::write(photo, content).expect("there is a directory for it");
                Some(Vec::new())
            }
            Does::IsMissing => None,
            Does::IsNotAsked => return false,
        };
        self.choices.answer(number, answer);
        true
    }
}

struct Bench {
    phone: Arc<Phone>,
    photos: Photos,
    place: tempfile::TempDir,
}

impl Bench {
    fn new(says: &[MayUseCamera], does: Does) -> Self {
        let says = says.iter().copied().map(Some).collect();
        Self::with(says, does)
    }

    fn with(says: VecDeque<Option<MayUseCamera>>, does: Does) -> Self {
        let place = tempfile::tempdir().expect("a directory");
        let phone = Arc::new(Phone {
            choices: Arc::default(),
            says: Mutex::new(says),
            does,
            asked: AtomicUsize::new(0),
            forgotten: AtomicUsize::new(0),
            shown: Mutex::default(),
        });
        let application = Arc::clone(&phone) as Arc<dyn CameraApplication>;
        Self {
            phone,
            photos: Photos::empty(Some(application), place.path().join("photo"))
                .expect("there is an application"),
            place,
        }
    }

    fn take(&self) -> Result<Option<PathBuf>, NoPhoto> {
        self.photos.take(&self.phone.choices)
    }

    fn asked(&self) -> usize {
        self.phone.asked.load(Ordering::Relaxed)
    }

    /// How often the camera application was opened.
    fn opened(&self) -> usize {
        self.phone.shown.lock().expect("no test panics").len()
    }

    /// How many photos are on the phone.
    fn left(&self) -> usize {
        fs::read_dir(self.place.path().join("photo")).map_or(0, Iterator::count)
    }
}

use MayUseCamera::{Asked, No, NotAskedAgain, Yes};

#[test]
fn a_photo_is_handed_over_in_a_file_of_its_own() {
    let bench = Bench::new(&[Yes], Does::Takes(b"a photo"));
    let first = bench.take().expect("it opened").expect("a photo");
    let second = bench.take().expect("it opened").expect("a photo");
    assert_ne!(first, second);
    assert_eq!(fs::read(&first).expect("it is there"), b"a photo");
    assert_eq!(first.parent(), Some(&*bench.place.path().join("photo")));
    // Who may use the camera is not asked whether they may.
    assert_eq!(bench.asked(), 0);
}

/// What the photo is worth is seen where it is read.
#[test]
fn an_empty_file_is_handed_over_as_well() {
    let bench = Bench::new(&[Yes], Does::Takes(b""));
    let photo = bench.take().expect("it opened").expect("a file");
    assert_eq!(fs::read(photo).expect("it is there"), b"");
}

#[test]
fn who_goes_back_has_taken_nothing_and_leaves_nothing() {
    let bench = Bench::new(&[Yes], Does::IsLeftAfter(b"half a photo"));
    assert_eq!(bench.take(), Ok(None));
    assert_eq!((bench.opened(), bench.left()), (1, 0));
}

#[test]
fn a_camera_application_that_does_not_open_is_told_from_no_photo() {
    for does in [Does::IsMissing, Does::IsNotAsked] {
        let bench = Bench::new(&[Yes], does);
        assert_eq!(bench.take(), Err(NoPhoto::NotOpened));
        assert_eq!(bench.opened(), 1);
        // The next try finds nothing in its way.
        assert_eq!(bench.take(), Err(NoPhoto::NotOpened));
        assert_eq!(bench.opened(), 2);
    }
}

#[test]
fn the_camera_is_asked_for_before_its_application_is_opened() {
    let bench = Bench::new(&[Asked, Asked, Asked, Yes], Does::Takes(b"a photo"));
    assert!(bench.take().expect("it opened").is_some());
    assert_eq!((bench.asked(), bench.opened()), (1, 1));
}

#[test]
fn a_no_to_the_question_takes_nothing_and_only_the_last_one_says_why() {
    for (last, wanted) in [(No, Ok(None)), (NotAskedAgain, Err(NoPhoto::NotAllowed))] {
        // What was said another time does not count: the user is asked again.
        let bench = Bench::new(&[last, Asked, last], Does::Takes(b"a photo"));
        for times in [1, 2] {
            assert_eq!(bench.take(), wanted);
            assert_eq!((bench.asked(), bench.opened()), (times, 0));
        }
    }
}

#[test]
fn a_phone_that_does_not_say_whether_it_may_opens_nothing() {
    let bench = Bench::with(VecDeque::from([None]), Does::Takes(b"a photo"));
    assert_eq!(bench.take(), Err(NoPhoto::NotOpened));
    assert_eq!((bench.asked(), bench.opened()), (0, 0));
}

#[test]
fn the_end_of_the_client_does_not_wait_for_the_question() {
    let bench = Arc::new(Bench::new(&[Asked], Does::Takes(b"a photo")));
    let waits = {
        let bench = Arc::clone(&bench);
        thread::spawn(move || bench.take())
    };
    while bench.asked() == 0 {
        thread::sleep(Duration::from_millis(1));
    }
    // While it is open the phone asks nothing else.
    let none = bench
        .phone
        .choices
        .ask(|_| panic!("a question is open"), &|| {});
    assert_eq!(none, Some(Vec::new()));
    bench.phone.choices.end();
    assert_eq!(waits.join().expect("no panic"), Ok(None));
    assert_eq!(bench.phone.forgotten.load(Ordering::Relaxed), 1);
    assert_eq!(bench.opened(), 0);
}

#[test]
fn what_an_earlier_run_left_is_deleted_at_the_start() {
    let bench = Bench::new(&[Yes], Does::Takes(b"a photo"));
    let directory = bench.place.path().join("photo");
    let application = Arc::clone(&bench.phone) as Arc<dyn CameraApplication>;
    let start = |application| {
        bench.take().expect("it opened").expect("a photo");
        assert_eq!(bench.left(), 1);
        let photos = Photos::empty(application, directory.clone());
        assert_eq!(bench.left(), 0);
        photos
    };
    // The camera application may be gone since.
    assert!(start(None).is_none());
    let photos = start(Some(application)).expect("there is one again");
    // And the first of this run is a new file all the same.
    assert!(
        photos
            .take(&bench.phone.choices)
            .expect("it opened")
            .is_some()
    );
}
