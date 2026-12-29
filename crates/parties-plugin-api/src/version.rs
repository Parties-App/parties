//! The version of the interface `parties:plugin`.

use core::fmt;

/// A version of the interface, as `api` in a manifest gives it: `1.0`.
///
/// Within a major version functions and interfaces are added and nothing is
/// changed or removed, so a plugin runs wherever its major version is the
/// same and its minor one is known (section 9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ApiVersion {
    /// The major version.
    pub major: u64,
    /// The minor version.
    pub minor: u64,
}

impl ApiVersion {
    /// The version of `wit/`.
    pub const CURRENT: Self = Self { major: 1, minor: 0 };

    /// Reads `<major>.<minor>`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (major, minor) = text.split_once('.')?;
        let version = Self {
            major: major.parse().ok()?,
            minor: minor.parse().ok()?,
        };
        // One way to write it: no sign and no zero in front.
        (version.to_string() == text).then_some(version)
    }

    /// Whether what is made for `self` runs where `known` is the version.
    #[must_use]
    pub fn runs_on(self, known: Self) -> bool {
        self.major == known.major && self.minor <= known.minor
    }
}

impl fmt::Display for ApiVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}", self.major, self.minor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_has_one_way_to_write_it() {
        let version = |major, minor| ApiVersion { major, minor };
        assert_eq!(ApiVersion::parse("1.0"), Some(version(1, 0)));
        assert_eq!(ApiVersion::parse("12.34"), Some(version(12, 34)));
        for wrong in ["", "1", "1.", ".1", "1.0.0", "01.0", "+1.0", "1.-1", "1.0 "] {
            assert_eq!(ApiVersion::parse(wrong), None, "{wrong:?}");
        }
    }

    #[test]
    fn a_known_minor_version_of_the_same_major_one_runs() {
        let known = ApiVersion { major: 2, minor: 3 };
        for (major, minor, runs) in [
            (2, 0, true),
            (2, 3, true),
            (2, 4, false),
            (1, 3, false),
            (3, 0, false),
        ] {
            assert_eq!(
                ApiVersion { major, minor }.runs_on(known),
                runs,
                "{major}.{minor}"
            );
        }
    }
}
