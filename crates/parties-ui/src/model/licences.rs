//! The licences of the software of others that is in this copy of the
//! application, and its own: read from one file the host brings along.

mod setting;

use std::sync::Arc;

pub use self::setting::{Inset, LicenceBlock, LicenceText, SetWords};

/// How far the file with the licences is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Licences {
    /// Nobody asked for it yet.
    #[default]
    Unread,
    /// It is on its way.
    Reading,
    /// It could not be read, or is not what it has to be.
    Failed,
    Read(Arc<LicenceBook>),
}

impl Licences {
    /// What the file says, once it was read.
    #[must_use]
    pub const fn book(&self) -> Option<&Arc<LicenceBook>> {
        match self {
            Self::Read(book) => Some(book),
            Self::Unread | Self::Reading | Self::Failed => None,
        }
    }
}

/// What the file says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LicenceBook {
    /// The licence of the application itself.
    pub own: Arc<LicenceText>,
    /// What others made, in the order of the file.
    pub parts: Vec<LicencePart>,
}

/// Something others made, and what its authors ask to go with it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LicencePart {
    pub name: String,
    pub version: Option<String>,
    /// The name and the version of the part it came with.
    pub part_of: Option<String>,
    /// The licence in the words the part declares it with.
    pub licence: String,
    pub authors: Vec<String>,
    /// Where it is from.
    pub source: Option<String>,
    /// The texts that go with it. Several parts may share one.
    pub texts: Vec<Arc<LicenceText>>,
}

impl LicencePart {
    /// The authors as one line says them.
    #[must_use]
    pub fn all_authors(&self) -> String {
        self.authors.join(", ")
    }
}
