//! `plugins/bell`, written with nothing but the SDK and packed as its author
//! packs it: both parts run, and two members have its page open.

use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime};

use parties_plugin_api::Package;
use parties_plugin_api::page::{Action, Element, Page, Size};
use parties_plugin_host::client::{
    Context, LoadError, Next, OpenPage, PageCode, PageHost, PageHostOptions, PageStart, Sending,
    Sounding,
};
use parties_plugin_host::world::View;
use parties_plugin_host::{Code, End};
use parties_proto::v2::plugin_argument::Value;
use parties_proto::v2::plugin_text::Kind;

use crate::common::{Done, Escape, FOREVER, host, member, new_activity};

const ACTIVITY: u64 = 1;

/// The package, built once for all tests here.
fn package() -> &'static Package {
    static MADE: OnceLock<Package> = OnceLock::new();
    MADE.get_or_init(|| {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent();
        let plugins = crates
            .expect("the folder of all crates")
            .with_file_name("plugins");
        let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("plugins");
        let made = parties_pack::build(&plugins.join("bell"), Some(&target));
        made.unwrap_or_else(|error| panic!("the bell is not packed: {error}"))
            .package
    })
}

/// The client part, as a client reads it from the part it fetched.
fn client() -> Vec<u8> {
    let part = package().parts().code.as_ref().expect("a client part");
    let part = parties_plugin_api::Code::read(part.bytes()).expect("a part that can be read");
    part.component
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.expect("after 1970").as_millis() as u64
}

/// The code of both parts.
struct Bell {
    server: Code,
    pages: PageHost,
    client: PageCode,
}

impl Bell {
    async fn compile() -> Self {
        let server = host().compile(package().server().to_vec()).await;
        let pages = PageHost::new(PageHostOptions::default()).expect("the engine starts");
        let client = client().to_vec();
        let client = loop {
            match pages.load(client.clone()).await {
                // Another test has the compiler.
                Err(LoadError::Busy | LoadError::TooSlow) => {}
                loaded => break loaded.expect("the client part compiles"),
            }
        };
        Self {
            server: server.expect("the server part compiles"),
            pages,
            client,
        }
    }

    /// Starts the server part in this folder, or in a new one.
    fn start(&self, last: Option<Escape>) -> Room<'_> {
        let manifest = include_str!("../../../../plugins/bell/package/plugin.toml");
        let folder = last.as_ref().map(Escape::folder);
        let mut plugin = Escape::start_in(host(), self.server.clone(), manifest, |start| {
            if let Some(folder) = folder {
                start.files = folder;
            }
        });
        if let Some(last) = last {
            plugin.files = last.files;
        }
        *plugin.party.now.lock().expect("the clock") = now();
        let activity = new_activity(ACTIVITY);
        plugin.run.line().activity_started(activity).expect("room");
        Room {
            bell: self,
            plugin,
            pages: Vec::new(),
        }
    }
}

/// An activity with the pages of two members, who are the members 1 and 2.
struct Room<'a> {
    bell: &'a Bell,
    plugin: Escape,
    pages: Vec<OpenPage>,
}

impl Room<'_> {
    /// Opens the page of the next member. Its view has their number.
    fn open(&mut self) {
        let id = self.pages.len() as u64 + 1;
        let me = member(id);
        let page = self.bell.pages.open(PageStart {
            code: self.bell.client.clone(),
            context: Context {
                me: parties_plugin_host::client::Member {
                    id,
                    name: me.name.clone(),
                },
                place: Size {
                    width: 800.0,
                    height: 600.0,
                },
                touch: false,
                dark: true,
                still: false,
                seen: true,
                language: "en".to_owned(),
            },
            now: Arc::new(now),
            sending: Sending::default(),
            sounding: Sounding::default(),
        });
        self.pages.push(page.expect("a page"));
        let view = View {
            id,
            activity: ACTIVITY,
            member: me,
            language: "en".to_owned(),
        };
        self.plugin.run.line().view_opened(view).expect("room");
    }

    /// A member presses the only button there is, when they have looked at it: one
    /// that is pressed as it comes means nothing (`PRESS_MEANT_BEFORE_MS`).
    async fn press(&self, member: usize) {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let page = &self.pages[member - 1];
        let buttons = page.page().nodes().iter();
        let mut buttons = buttons.filter(|node| matches!(node.element, Element::Button(_)));
        let button = buttons.next().expect("a button");
        assert!(page.act(Action::Pressed(button.key.clone())));
    }

    /// Carries what the parts say to each other until this is true of every
    /// page.
    async fn until(&mut self, what: &str, is_it: impl Fn(&Page) -> bool) {
        let carry = async {
            while !self.pages.iter().all(|page| is_it(page.page())) {
                *self.plugin.party.now.lock().expect("the clock") = now();
                let [first, second] = self.pages.as_mut_slice() else {
                    panic!("two pages");
                };
                let (from, said) = tokio::select! {
                    done = self.plugin.next() => {
                        if let Done::Sent { views, data } = done {
                            for view in views {
                                self.pages[view as usize - 1].message(&data).expect("room");
                            }
                        }
                        continue;
                    }
                    said = first.next() => (1, said),
                    said = second.next() => (2, said),
                    // The clock of the party goes on.
                    () = tokio::time::sleep(Duration::from_millis(20)) => continue,
                };
                let Next::News(news) = said else {
                    panic!("the page of {from} ended");
                };
                assert_eq!(news.fault, None, "a page that breaks a rule");
                for data in news.messages {
                    let line = self.plugin.run.line();
                    line.view_message(from, from, data.into()).expect("room");
                }
            }
        };
        // Before the wait for the plugin gives up, which could not say for what.
        let carried = tokio::time::timeout(FOREVER / 2, carry).await;
        carried.unwrap_or_else(|_| panic!("{what} does not come: {:?}", self.plugin.lines()));
    }

    /// Stops the plugin as the server does, and starts it again.
    async fn restart(mut self) -> Self {
        self.plugin.run.stop();
        let (end, _) = self.plugin.ended().await;
        assert!(matches!(end, End::Finished), "{end:?}");
        assert_eq!(
            self.plugin.lines(),
            Vec::<String>::new(),
            "nothing went wrong"
        );
        self.bell.start(Some(self.plugin))
    }
}

/// Who rang last and how often it rang, as the page says it.
fn rang(page: &Page) -> Option<(u64, f64)> {
    page.nodes().iter().find_map(|node| {
        let Element::Text(label) = &node.element else {
            return None;
        };
        let Some(Kind::Message(message)) = &label.text.kind else {
            return None;
        };
        let value = |name: &str| {
            let mut arguments = message.arguments.iter();
            let argument = arguments.find(|argument| argument.name == name);
            argument.and_then(|argument| argument.value.clone())
        };
        match (value("who"), value("count")) {
            (Some(Value::MemberId(who)), Some(Value::Number(count))) => Some((who, count)),
            _ => None,
        }
    })
}

/// Where the symbol in the scene is.
fn hangs_at(page: &Page) -> Option<f32> {
    let mut nodes = page.nodes().iter();
    nodes.find_map(|node| node.style.place.map(|place| place.x))
}

fn can_be_rung(page: &Page) -> bool {
    let mut nodes = page.nodes().iter();
    nodes.any(|node| matches!(&node.element, Element::Button(button) if button.enabled))
}

#[tokio::test]
async fn two_members_ring_and_the_count_outlives_the_plugin() {
    let bell = Bell::compile().await;
    let mut room = bell.start(None);
    room.open();
    room.open();
    room.until("a page for both", can_be_rung).await;

    room.press(1).await;
    let is_first = |page: &Page| rang(page) == Some((1, 1.0)) && !can_be_rung(page);
    room.until("the first ring", is_first).await;
    let before = hangs_at(room.pages[1].page());
    let begun = std::time::Instant::now();
    // The alarm of the server part, by the clock of WASI.
    room.until("a bell that is still", can_be_rung).await;
    assert!(begun.elapsed() > Duration::from_secs(2), "too early");

    room.press(2).await;
    room.until("the second ring", |page| rang(page) == Some((2, 2.0)))
        .await;
    assert_ne!(
        hangs_at(room.pages[1].page()),
        before,
        "it swings to the other side"
    );

    let mut room = room.restart().await;
    room.open();
    room.open();
    // It hangs still at once, and what it was told before it is told again.
    let is_kept = |page: &Page| rang(page) == Some((2, 2.0)) && can_be_rung(page);
    room.until("the count of the run before", is_kept).await;
    room.press(1).await;
    room.until("the third ring", |page| rang(page) == Some((1, 3.0)))
        .await;
    assert!(room.plugin.folder().join("bell").is_file());
}
