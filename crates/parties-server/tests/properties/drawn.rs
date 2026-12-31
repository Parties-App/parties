//! What the generator draws the parts of its requests from.

use parties_perm::Permissions;

/// The masks requests draw from: single bits, combinations, the bit that
/// bypasses everything, a server-scope bit that an overwrite refuses.
pub const MASKS: [Permissions; 17] = [
    Permissions::EMPTY,
    Permissions::VIEW_CHANNEL,
    Permissions::CONNECT,
    Permissions::SPEAK,
    Permissions::VIEW_CHANNEL.union(Permissions::CONNECT),
    Permissions::STREAM_SCREEN,
    Permissions::USE_ACTIVITIES,
    Permissions::STREAM_CAMERA.union(Permissions::USE_AUX_AUDIO),
    Permissions::SEND_MESSAGES,
    Permissions::MANAGE_CHANNELS,
    Permissions::MANAGE_ROLES,
    Permissions::MANAGE_ROLES.union(Permissions::MANAGE_CHANNELS),
    Permissions::MANAGE_SERVER,
    Permissions::CREATE_JOIN_CODES.union(Permissions::MANAGE_JOIN_CODES),
    Permissions::KICK_MEMBERS.union(Permissions::MANAGE_REPORTS),
    Permissions::ADMINISTRATOR,
    Permissions::BYPASS_USER_LIMIT.union(Permissions::SPEAK),
];

/// The seeds of the keys that sign in, besides the owner's.
pub const MEMBER_SEEDS: std::ops::RangeInclusive<u8> = 2..=7;

/// The seeds of the keys members link to their accounts.
pub const SPARE_SEEDS: [u8; 3] = [60, 61, 62];

/// The emoji reactions draw from; the last one is not an emoji.
pub const EMOJI: [&str; 4] = ["\u{1F44D}", "\u{1F389}", "\u{2764}\u{FE0F}", "abc"];

/// The words searches draw from; the last one is not a query.
pub const WORDS: [&str; 4] = ["alpha", "hello", "nowhere", ""];
