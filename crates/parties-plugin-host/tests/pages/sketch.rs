//! `plugins/sketch`, built and open.

#[path = "../common/building.rs"]
mod building;
#[path = "../common/program.rs"]
mod program;

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use parties_plugin_api::page::{Element, Page, Size, Text};
use parties_plugin_host::client::{
    Context, LoadError, Member, News, Next, OpenPage, PageCode, PageEnd, PageHost, PageHostOptions,
    PageStart, Sending, Sounding,
};
use parties_proto::v2::plugin_text::Kind;
use tokio::sync::OnceCell;
use wit_component::ComponentEncoder;

/// Nothing in these tests takes this long unless it hangs.
pub const FOREVER: Duration = Duration::from_secs(60);
/// What time it is in the party of the tests.
pub const NOW: u64 = 1_900_000_000_000;

/// The component `plugins/sketch`, made as the tools of an author make it.
pub fn sketch() -> &'static [u8] {
    static BUILT: OnceLock<Vec<u8>> = OnceLock::new();
    BUILT.get_or_init(|| {
        let module = building::build("sketch", "wasm32-unknown-unknown");
        ComponentEncoder::default()
            .module(&module)
            .and_then(|encoder| encoder.validate(true).encode())
            .expect("a component")
    })
}

/// The same plugin with the standard library of WASI.
pub fn sketch_with_wasi() -> Vec<u8> {
    building::build("sketch", "wasm32-wasip2")
}

pub fn new_host() -> PageHost {
    PageHost::new(PageHostOptions::default()).expect("the engine starts")
}

/// `plugins/sketch`, compiled in this host.
pub async fn load(host: &PageHost) -> PageCode {
    let loaded = load_code(host, sketch().to_vec()).await;
    loaded.expect("the plugin compiles")
}

/// What the host says of this code. That the compiler takes too long is said of
/// the machine and of the other tests, and is not what a test asks.
pub async fn load_code(host: &PageHost, code: Vec<u8>) -> Result<PageCode, LoadError> {
    let loaded = async {
        loop {
            match host.load(code.clone()).await {
                Err(LoadError::Busy | LoadError::TooSlow) => {}
                loaded => return loaded,
            }
        }
    };
    let loaded = tokio::time::timeout(3 * FOREVER, loaded).await;
    loaded.expect("in time")
}

pub fn context(language: &str) -> Context {
    Context {
        me: Member {
            id: 1,
            name: "Olena".to_owned(),
        },
        place: Size {
            width: 800.0,
            height: 600.0,
        },
        touch: false,
        dark: true,
        still: false,
        seen: true,
        language: language.to_owned(),
    }
}

pub fn start(code: PageCode, language: &str) -> PageStart {
    PageStart {
        code,
        context: context(language),
        now: Arc::new(|| NOW),
        sending: Sending::default(),
        sounding: Sounding::default(),
    }
}

/// A page, with what it said and no test has looked at yet.
pub struct Sketch {
    pub page: OpenPage,
    messages: Vec<String>,
    pub sounds: Vec<String>,
}

impl Sketch {
    /// One in the host that all tests of a kind share.
    pub async fn open() -> Self {
        static SHARED: OnceCell<(PageHost, PageCode)> = OnceCell::const_new();
        let shared = SHARED.get_or_init(|| async {
            let host = new_host();
            let code = load(&host).await;
            (host, code)
        });
        let (host, code) = shared.await;
        // Other tests have pages open, and there are only so many places.
        let a_place = async {
            loop {
                match host.open(start(code.clone(), "en")) {
                    Ok(page) => return Self::with(page),
                    Err(_) => tokio::time::sleep(Duration::from_millis(5)).await,
                }
            }
        };
        let opened = tokio::time::timeout(FOREVER, a_place).await;
        opened.expect("a place in time")
    }

    pub fn with(page: OpenPage) -> Self {
        Self {
            page,
            messages: Vec::new(),
            sounds: Vec::new(),
        }
    }

    pub fn tell(&self, text: &str) {
        let told = self.page.message(text.as_bytes());
        told.unwrap_or_else(|error| panic!("{text}: {error}"));
    }

    async fn next(&mut self) -> Next {
        let next = tokio::time::timeout(FOREVER, self.page.next()).await;
        next.expect("in time")
    }

    /// What it says next.
    pub async fn news(&mut self) -> News {
        match self.next().await {
            Next::News(mut news) => {
                let texts = news.messages.iter();
                let texts = texts.map(|data| String::from_utf8_lossy(data).into_owned());
                self.messages.extend(texts);
                self.sounds.append(&mut news.sounds);
                news
            }
            Next::Ended(end) => panic!("the page ended: {end}"),
        }
    }

    /// What it sends to its server part next.
    pub async fn message(&mut self) -> String {
        while self.messages.is_empty() {
            self.news().await;
        }
        self.messages.remove(0)
    }

    /// Asks for something it answers.
    pub async fn ask(&mut self, text: &str) -> String {
        self.tell(text);
        self.message().await
    }

    /// Waits for a page of which this is true.
    pub async fn until(&mut self, is_it: impl Fn(&Page) -> bool) {
        while !is_it(self.page.page()) {
            self.news().await;
        }
    }

    /// Waits until it took everything it was told.
    pub async fn settled(&mut self) {
        self.tell("answer settled");
        let is_settled = |page: &Page| text(page, "answer").as_deref() == Some("settled");
        self.until(is_settled).await;
    }

    /// How many messages it sent that no test has looked at.
    pub fn unread(&self) -> usize {
        self.messages.len()
    }

    /// Closes it and waits until nothing of it is left.
    pub async fn close(self) -> PageEnd {
        let closed = tokio::time::timeout(FOREVER, self.page.close()).await;
        closed.expect("in time")
    }

    /// Waits for its end.
    pub async fn ended(&mut self) -> PageEnd {
        loop {
            if let Next::Ended(end) = self.next().await {
                return end;
            }
        }
    }
}

/// A text a plugin wrote itself.
pub fn plain(text: &str) -> Text {
    Text {
        kind: Some(Kind::Plain(text.to_owned())),
    }
}

/// The text of the node with this key.
pub fn text(page: &Page, key: &str) -> Option<String> {
    let node = page.nodes().iter().find(|node| node.key == key)?;
    match &node.element {
        Element::Text(label) => match &label.text.kind {
            Some(Kind::Plain(text)) => Some(text.clone()),
            _ => None,
        },
        _ => None,
    }
}
