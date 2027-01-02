//! Runs the server part, and does one step after the other.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use parties_core::PluginFace;
use parties_plugin_api::{
    Assets, Code as PagePart, Face, Manifest, Package, manifest::SettingKind,
    page::Size as PlaceSize,
};
use parties_plugin_host::{
    HostOptions, Line, Log, PluginHost, Run, Start,
    client::{Context, Member, PageCode, PageHost, PageHostOptions, PageStart, Sending, Sounding},
    world::{Activity, Value, View},
};
use parties_proto::bytes::Bytes;
use parties_ui::{
    components::plugin_page::PagePerson,
    fixtures::plugin_pages::cover,
    live::project::PluginTexts,
    model::{Avatar, Picture},
};
use tokio::{
    sync::mpsc,
    task::JoinHandle,
    time::{Instant, error::Elapsed, sleep, sleep_until, timeout},
};

use crate::{
    WindowSlot, Work,
    pages::{Open, Opened, Place},
    party::{CHANNEL, Party, ToPage},
    steps::{Deed, Size, Step, Steps, Who},
};

const ACTIVITY: u64 = 1;
const LANGUAGE: &str = "en";
/// A button that does not come in this time does not come at all.
const WAITS: Duration = Duration::from_secs(20);
const LOOKS_AGAIN: Duration = Duration::from_millis(10);
/// The place of a page that is not in the window.
const UNSEEN: Size = (960, 640);

/// Where it is played.
pub struct Stage {
    pub places: Vec<Place>,
    /// The width of the window.
    pub width: u32,
    pub window: WindowSlot,
    /// The folder of the pictures.
    pub shots: PathBuf,
    pub work: Arc<Mutex<Work>>,
    pub touch: bool,
    pub still: bool,
}

/// The ways of the pages to hear the server part, by their views.
type Ears = Arc<Mutex<HashMap<u64, mpsc::UnboundedSender<ToPage>>>>;

/// Plays all of it. An error is for whoever reads it.
pub async fn play(stage: Stage, package: &[u8], steps: Steps) -> Result<(), String> {
    let package = Package::read(package).map_err(told)?;
    let parts = package.parts();
    let face = Face::read(parts.face.bytes()).map_err(told)?;
    let face = Arc::new(PluginFace::new(face, *parts.face.sha512()));
    let code = parts.code.as_ref().ok_or("the package has no page")?;
    let code = PagePart::read(code.bytes()).map_err(told)?;
    let assets = parts.assets.as_ref().map(|part| Assets::read(part.bytes()));
    let assets = assets.transpose().map_err(told)?;
    let pictures = assets.into_iter().flat_map(|assets| assets.files);
    let pictures: BTreeMap<_, _> = pictures
        .map(|(name, file)| (name, Bytes::from(file)))
        .collect();

    let names = names(&steps);
    let (to_pages, from_server) = mpsc::unbounded_channel();
    let settings = settings(package.manifest(), &steps.settings)?;
    let party = Arc::new(Party::new(names, settings, to_pages));
    let ears = Ears::default();
    tokio::spawn(carry(from_server, Arc::clone(&ears)));

    let server = PluginHost::new(&HostOptions::default()).map_err(told)?;
    let compiled = server
        .compile(package.server().to_vec())
        .await
        .map_err(told)?;
    let files = std::env::temp_dir().join(format!("plugin-play-{}", std::process::id()));
    let world: Arc<Party> = Arc::clone(&party);
    let start = Start::new(compiled, package.manifest().clone(), files.clone(), world);
    let log = Arc::clone(&start.log);
    let mut run = server.start(start).map_err(told)?;
    let activity = Activity {
        id: ACTIVITY,
        channel: CHANNEL,
        started_by: 1,
        resumed: false,
    };
    run.line().activity_started(activity).map_err(told)?;
    let pages = PageHost::new(PageHostOptions::default()).map_err(told)?;
    let mut play = Play {
        code: pages.load(code.component).await.map_err(told)?,
        pages,
        party,
        ears,
        pictures: Arc::new(pictures),
        open: Vec::new(),
        views: 0,
        shown: 0,
        at: Instant::now(),
        done_at: Instant::now(),
        cuts: Vec::new(),
        stage,
    };
    play.dress(&face);
    let played = play.all(steps.all, &mut run).await;
    for line in lines(&log) {
        eprintln!("{line}");
    }
    run.stop();
    run.ended().await;
    // What the plugin keeps is for nobody.
    let _ = std::fs::remove_dir_all(files);
    played
}

fn told(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn lines(log: &Log) -> impl Iterator<Item = String> {
    log.lines().into_iter().map(|line| line.text)
}

fn names(steps: &Steps) -> BTreeMap<u64, String> {
    let members: BTreeSet<u64> = steps.members().collect();
    let named = members.into_iter().map(|id| {
        let name = steps.names.get(&id).cloned();
        (id, name.unwrap_or_else(|| format!("Member {id}")))
    });
    named.collect()
}

/// The settings as the steps say them, and the defaults of the manifest.
fn settings(
    manifest: &Manifest,
    set: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, Value>, String> {
    let unknown = |key: &&String| !manifest.settings.iter().any(|one| one.key == **key);
    if let Some(key) = set.keys().find(unknown) {
        return Err(format!("the plugin has no setting {key}"));
    }
    let settings = manifest.settings.iter().filter_map(|setting| {
        let written = set.get(&setting.key).cloned();
        let written = written.or_else(|| setting.kind.default_value())?;
        let value = match &setting.kind {
            SettingKind::Number { .. } => Value::Number(written.parse().ok()?),
            SettingKind::Toggle { .. } => Value::Toggle(written == "true"),
            SettingKind::Choice { .. } => Value::Choice(written),
            _ => Value::Text(written),
        };
        Some((setting.key.clone(), value))
    });
    Ok(settings.collect())
}

/// Brings each page what the server part says to it.
async fn carry(mut from_server: mpsc::UnboundedReceiver<(u64, ToPage)>, ears: Ears) {
    while let Some((view, what)) = from_server.recv().await {
        let ears = ears.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(ear) = ears.get(&view) {
            // A page that is over hears nothing.
            let _ = ear.send(what);
        }
    }
}

/// A picture that is on its way.
type Cutting = JoinHandle<Result<Result<(), String>, Elapsed>>;

struct Play {
    stage: Stage,
    code: PageCode,
    pages: PageHost,
    party: Arc<Party>,
    ears: Ears,
    pictures: Arc<BTreeMap<String, Bytes>>,
    open: Vec<Open>,
    /// How many pages were opened, and how many of them in the window.
    views: u64,
    shown: usize,
    /// How far the steps are.
    at: Instant,
    /// When somebody did something last.
    done_at: Instant,
    cuts: Vec<Cutting>,
}

impl Play {
    /// Gives the pages in the window the texts of the plugin and the people of
    /// the party.
    fn dress(&self, face: &Arc<PluginFace>) {
        let names = self.party.names();
        let people = names.iter().map(|(id, name)| PagePerson {
            user_id: *id,
            name: name.clone(),
            avatar: avatar(*id, name),
        });
        let people: Vec<_> = people.collect();
        for place in &self.stage.places {
            place.board.set_texts(Arc::new(PluginTexts {
                face: Arc::clone(face),
                language: LANGUAGE.to_owned(),
                members: names.clone().into_iter().collect(),
            }));
            place.board.set_people(people.clone());
        }
    }

    async fn all(&mut self, steps: Vec<Step>, run: &mut Run) -> Result<(), String> {
        let line = run.line();
        for step in steps {
            let skips = matches!(step, Step::Skip(_));
            tokio::select! {
                end = run.ended() => return Err(format!("the plugin ended: {end:?}")),
                done = self.one(step, &line) => done?,
            }
            if skips {
                // The plugin sleeps by another clock. It looks at that of the
                // party when it hears something.
                run.configured();
            }
        }
        for cut in self.cuts.drain(..) {
            cut.await.map_err(told)?.map_err(told)??;
        }
        Ok(())
    }

    async fn one(&mut self, step: Step, line: &Line) -> Result<(), String> {
        match step {
            Step::Open(member, size) => self.opens(member, size, line)?,
            Step::Close(member) => {
                let (gone, stay) = self.open.drain(..).partition(|page| page.member == member);
                self.open = stay;
                for page in gone {
                    let mut ears = self.ears.lock().unwrap_or_else(PoisonError::into_inner);
                    ears.remove(&page.view);
                    line.view_closed(page.view);
                }
            }
            Step::Does(who, deed, keys) => {
                let does = self.does(who, deed, &keys);
                if timeout(WAITS, does).await.is_err() {
                    let there = self
                        .open
                        .iter()
                        .map(|page| format!("\n{}: {}", page.member, page.keys()));
                    let there: String = there.collect();
                    return Err(format!("nobody can use {keys:?}, but:{there}"));
                }
                self.at = Instant::now();
                self.done_at = self.at;
            }
            Step::Sees(member, key) => {
                let sees = self.sees(member, &key);
                if timeout(WAITS, sees).await.is_err() {
                    return Err(format!("member {member} sees nothing with {key:?}"));
                }
                self.at = Instant::now();
                self.done_at = self.at;
            }
            Step::Speak(members) => {
                for place in &self.stage.places {
                    place.board.set_speaking(members.iter().copied().collect());
                }
            }
            Step::Wait(ms) => {
                self.at += Duration::from_millis(ms);
                sleep_until(self.at).await;
            }
            Step::Skip(ms) => self.party.skip(ms),
            Step::Shot(name) => self.shoots(&name)?,
            Step::Measure(name) => {
                let work = self.stage.work.lock();
                println!(
                    "{name}: {}",
                    work.unwrap_or_else(PoisonError::into_inner).take()
                );
            }
        }
        Ok(())
    }

    fn opens(&mut self, member: u64, size: Option<Size>, line: &Line) -> Result<(), String> {
        self.views += 1;
        let view = self.views;
        let place = size
            .is_some()
            .then(|| self.stage.places[self.shown].clone());
        self.shown += place.iter().count();
        let (width, height) = size.unwrap_or(UNSEEN);
        let me = self.party.member(member);
        let clock = Arc::clone(&self.party);
        let start = PageStart {
            code: self.code.clone(),
            context: Context {
                me: Member {
                    id: member,
                    name: me.name.clone(),
                },
                place: PlaceSize {
                    width: width as f32,
                    height: height as f32,
                },
                touch: self.stage.touch,
                dark: true,
                still: self.stage.still,
                seen: true,
                language: LANGUAGE.to_owned(),
            },
            now: Arc::new(move || clock.now()),
            sending: Sending::default(),
            sounding: Sounding::default(),
        };
        let page = self.pages.open(start).map_err(told)?;
        if let Some(place) = &place {
            place.opens(&self.party, page.hand());
        }
        let (ear, hears) = mpsc::unbounded_channel();
        self.ears
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(view, ear);
        let opened = Opened {
            view,
            member,
            page,
            board: place.map(|place| place.board),
            party: Arc::clone(&self.party),
            line: line.clone(),
            pictures: Arc::clone(&self.pictures),
            hears,
        };
        self.open.push(opened.runs());
        let view = View {
            id: view,
            activity: ACTIVITY,
            member: me,
            language: LANGUAGE.to_owned(),
        };
        line.view_opened(view).map_err(told)
    }

    /// Waits for somebody who can do it, and has them do it.
    async fn does(&self, who: Who, deed: Deed, keys: &[String]) {
        let is_meant = |page: &&Open| match who {
            Who::Member(member) => page.member == member,
            Who::Any => true,
        };
        while !self
            .open
            .iter()
            .filter(is_meant)
            .any(|page| page.does(deed, keys))
        {
            sleep(LOOKS_AGAIN).await;
        }
    }

    async fn sees(&self, member: u64, key: &str) {
        let sees = |page: &Open| page.member == member && page.has(key);
        while !self.open.iter().any(sees) {
            sleep(LOOKS_AGAIN).await;
        }
    }

    /// Takes a picture of the window. The steps go on while the pages are cut out
    /// of it.
    fn shoots(&mut self, name: &str) -> Result<(), String> {
        let window = self.stage.window.get().ok_or("there is no window")?;
        let whole = self.stage.shots.join(format!("{name}.whole.png"));
        let _ = std::fs::remove_file(&whole);
        window.screenshot(whole.clone());
        let moment = self.done_at.elapsed().as_millis();
        println!("{name}: {moment} ms after what was done last");
        let places = self.stage.places.iter();
        let cut = Cut {
            whole,
            to: self.stage.shots.join(name),
            width: self.stage.width,
            pages: places.map(|place| (place.member, place.size)).collect(),
        };
        self.cuts.push(tokio::spawn(timeout(WAITS, cut.goes())));
        Ok(())
    }
}

/// A picture of the window that is to become one of each page in it.
struct Cut {
    whole: PathBuf,
    /// What the names of the pictures begin with.
    to: PathBuf,
    /// Of the window, in logical pixels.
    width: u32,
    pages: Vec<(u64, Size)>,
}

impl Cut {
    async fn goes(self) -> Result<(), String> {
        let picture = loop {
            // It is there for a moment before all of it is.
            match image::open(&self.whole) {
                Ok(picture) => break picture,
                Err(_) => sleep(LOOKS_AGAIN).await,
            }
        };
        let scale = picture.width() as f32 / self.width as f32;
        let pixels = |length: f32| (length * scale).round() as u32;
        let mut left = 0.0;
        for (member, (width, height)) in self.pages {
            let size = (pixels(width as f32), pixels(height as f32));
            let page = picture.crop_imm(pixels(left), 0, size.0, size.1);
            let file = format!("{}-{member}-{width}x{height}.png", self.to.display());
            page.save(file).map_err(told)?;
            left += width as f32 + crate::GAP;
        }
        std::fs::remove_file(&self.whole).map_err(told)
    }
}

/// Every second member has a picture, a colour that runs into another.
fn avatar(id: u64, name: &str) -> Avatar {
    let shade = (id * 47 % 200) as u8;
    let picture = id
        .is_multiple_of(2)
        .then(|| cover(96, [shade, 90, 200], [250, 200 - shade, 70]));
    let picture = picture.map(|file| Picture::from_bytes(file.to_vec()));
    Avatar::monogram(name).with_picture(picture)
}
