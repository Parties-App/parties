//! The open pages of the activities, as whoever serves one hears of it.

use core::fmt;
use std::sync::Arc;

use parties_proto::bytes::Bytes;
use parties_proto::v2::PageEndReason;

/// Something the page of a client is told of.
#[derive(Clone, Debug)]
pub enum PageNews {
    /// The plugin said something to it.
    Message(Bytes),
    /// The plugin took a message of it with this many bytes.
    Taken(usize),
    /// What the picture of the activity with this name is from now on; none
    /// when there is none.
    Picture(String, Option<Bytes>),
    /// It is over, and the plugin has been told.
    Ended(PageEndReason),
}

/// Tells a page of a client something, without waiting for it.
#[derive(Clone)]
pub struct PageEar(Arc<dyn Fn(PageNews) + Send + Sync>);

impl PageEar {
    /// One that passes it on to this.
    pub fn new(hear: impl Fn(PageNews) + Send + Sync + 'static) -> Self {
        Self(Arc::new(hear))
    }

    /// Tells it.
    pub fn hear(&self, news: PageNews) {
        (self.0)(news);
    }
}

impl fmt::Debug for PageEar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PageEar(..)")
    }
}
