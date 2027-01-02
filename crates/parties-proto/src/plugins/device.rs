//! Names that Windows keeps for devices. No file and no folder can have one.

/// Whether Windows may take a file of this name for a device: it looks at the
/// letters before the first dot, in any case.
#[must_use]
pub fn is_device(name: &str) -> bool {
    let word = name.split('.').next().unwrap_or_default();
    let word = word.to_ascii_lowercase();
    let numbered = |name: &str| {
        word.strip_prefix(name)
            .is_some_and(|number| matches!(number.as_bytes(), [b'0'..=b'9']))
    };
    matches!(word.as_str(), "con" | "prn" | "aux" | "nul") || numbered("com") || numbered("lpt")
}
