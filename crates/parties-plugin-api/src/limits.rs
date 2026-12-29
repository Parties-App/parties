//! Every bound for the files of a plugin, with the section of
//! docs/architecture/21-plugins.md it comes from.

const KIB: usize = 1024;
const MIB: usize = 1024 * KIB;

// Section 7: the package and the parts of it that a client fetches.

/// The largest package, in bytes.
pub const MAX_PACKAGE_LEN: usize = 64 * MIB;
/// The largest face, as it is sent and unpacked.
pub const MAX_FACE_LEN: usize = MIB;
/// The most languages of one plugin.
pub const MAX_LANGUAGES: usize = 64;
/// The largest assets, as they are sent.
pub const MAX_ASSETS_LEN: usize = 16 * MIB;
/// The largest assets, unpacked and together.
pub const MAX_ASSETS_UNPACKED_LEN: usize = 64 * MIB;
/// The most files of the assets.
pub const MAX_ASSET_FILES: usize = 512;
/// The largest code of a client part, as it is sent and unpacked.
pub const MAX_CODE_LEN: usize = 4 * MIB;

// Section 4.3.

/// The largest `server.wasm`, unpacked.
pub const MAX_SERVER_CODE_LEN: usize = 16 * MIB;
/// The most memory a manifest asks for, in MiB, and what it has without.
pub const MAX_MEMORY_MB: u32 = 256;
/// See [`MAX_MEMORY_MB`].
pub const DEFAULT_MEMORY_MB: u32 = 64;
/// The most room for files a manifest asks for, in MiB, and what it has
/// without.
pub const MAX_DISK_MB: u32 = 1024;
/// See [`MAX_DISK_MB`].
pub const DEFAULT_DISK_MB: u32 = 64;
/// The most of one processor core a manifest asks for, in percent, and what
/// it has without.
pub const MAX_PROCESSOR_PERCENT: u32 = 100;
/// See [`MAX_PROCESSOR_PERCENT`].
pub const DEFAULT_PROCESSOR_PERCENT: u32 = 25;
/// The most connections and lookups open at a time a manifest asks for, and
/// what it has without.
pub const MAX_CONNECTIONS: u32 = 128;
/// See [`MAX_CONNECTIONS`].
pub const DEFAULT_CONNECTIONS: u32 = 32;
/// The most activities on a server, and so the most of one plugin in one
/// channel.
pub const MAX_ACTIVITIES: u32 = 64;

// Section 5.2: what a client looks at before it compiles anything.

/// The most functions of a client part, in all of its modules.
pub const MAX_CLIENT_FUNCTIONS: u32 = 20_000;
/// The most modules and components inside of a client part, together.
pub const MAX_CLIENT_MODULES: usize = 64;
/// How many modules and components of a part, of the server or a client, may
/// lie in each other. Whoever reads one keeps a place in each of them.
pub const MAX_COMPONENT_DEPTH: usize = 64;
/// The largest function of a client part, in bytes.
pub const MAX_CLIENT_FUNCTION_LEN: usize = 128 * KIB;
/// The most pixels on a side of a packed picture.
pub const MAX_PICTURE_SIDE: u32 = 4096;

// Section 3: the places of a package.

/// The most characters of the path of a file.
pub const MAX_NAME_LEN: usize = 128;
/// The largest `plugin.toml`.
pub const MAX_MANIFEST_LEN: usize = 64 * KIB;
/// How many tables and lists of a manifest may lie in each other. What there
/// is today needs four, `[[setting]]` with its `choices`. A dotted key counts
/// for each of its dots and a header for two at each of its parts.
pub const MAX_MANIFEST_DEPTH: usize = 8;
/// The largest `LICENSES.txt`.
pub const MAX_LICENCES_LEN: usize = MIB;
/// The largest `icon.png`.
pub const MAX_ICON_LEN: usize = 512 * KIB;
/// The pixels on each side of the icon.
pub const ICON_SIDE: u32 = 256;
/// The largest file of texts.
pub const MAX_TEXTS_LEN: usize = 256 * KIB;
/// The largest message of such a file with everything that belongs to it.
pub const MAX_MESSAGE_LEN: usize = 16 * KIB;
/// The most opening brackets, `{` and `(`, of one message. They can stand in
/// each other, and the parser of Fluent calls itself for each.
pub const MAX_MESSAGE_BRACKETS: usize = 64;
/// How long a sound lasts at most.
pub const MAX_SOUND_SECONDS: u32 = 3;
/// The most files of a package: the texts, the assets and the five others.
pub const MAX_PACKAGE_FILES: usize = MAX_LANGUAGES + MAX_ASSET_FILES + 5;

/// The most bytes of all files of a package, unpacked: each place at its
/// limit. The icon and the texts are part of the face.
pub const MAX_UNPACKED_LEN: usize = MAX_MANIFEST_LEN
    + MAX_SERVER_CODE_LEN
    + MAX_CODE_LEN
    + MAX_LICENCES_LEN
    + MAX_FACE_LEN
    + MAX_ASSETS_UNPACKED_LEN;

// Section 3: the manifest.

/// The most characters of the id of a plugin.
pub const MAX_ID_LEN: usize = 64;
/// The parts of an id between its dots.
pub const ID_PARTS: core::ops::RangeInclusive<usize> = 2..=8;
/// The most characters of the version of a plugin.
pub const MAX_VERSION_LEN: usize = 64;
/// The most characters of the key of a text.
pub const MAX_TEXT_KEY_LEN: usize = 64;
/// The most characters of a text the manifest names.
pub const MAX_NAMED_TEXT_CHARS: usize = 200;
/// The most entries of `network`.
pub const MAX_NETWORK_RULES: usize = 32;
/// The most settings.
pub const MAX_SETTINGS: usize = 32;
/// The most characters of the key of a setting and of the value of a choice.
pub const MAX_SETTING_KEY_LEN: usize = 32;
/// The most characters somebody may write into a setting.
pub const MAX_SETTING_CHARS: u32 = 1024;
/// How many choices a setting has.
pub const CHOICES: core::ops::RangeInclusive<usize> = 2..=32;
/// The most commands.
pub const MAX_COMMANDS: usize = 16;
/// The most characters of the name of a command.
pub const MAX_COMMAND_LEN: usize = 32;
