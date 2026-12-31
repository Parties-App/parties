//! Every bound for the files of a plugin, with the section of
//! docs/architecture/21-plugins.md it comes from. What a message of the
//! protocol is held to as well has its number there.

use parties_proto::limits as wire;

const KIB: usize = 1024;
const MIB: usize = 1024 * KIB;

// Section 7: the package and the parts of it that a client fetches.

/// The largest package, in bytes.
pub const MAX_PACKAGE_LEN: usize = wire::MAX_PLUGIN_PACKAGE_LEN;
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
pub const MAX_ACTIVITIES: u32 = wire::MAX_ACTIVITIES as u32;

// Section 4.3: what a server part may cost to compile and to keep. The
// numbers beside them are those of a component of 8.8 MB with a renderer of
// SVG, decoders of pictures, regular expressions and a Fourier transform.

/// The most functions of a server part, those that lead into it and out of it
/// included. That one has 6,200.
pub const MAX_SERVER_FUNCTIONS: usize = 30_000;
/// The largest one of them, in bytes, as in a client part. That one has 32,000.
pub const MAX_SERVER_FUNCTION_LEN: usize = MAX_CLIENT_FUNCTION_LEN;
/// The most bytes of all of them. That one has 4.4 MiB.
pub const MAX_SERVER_BODIES_LEN: usize = 8 * MIB;
/// The most a function weighs: where it begins and at every place where its
/// ways part or meet, as many as it has values then, and more for what gets
/// long in the machine, such as every instruction on several numbers at once
/// (SIMD). That one has 370,000.
pub const MAX_FUNCTION_WEIGHT: u64 = 1_000_000;
/// The most all functions weigh together. That one has 16,000,000, and
/// 22,000,000 when it is compiled with SIMD.
pub const MAX_CODE_WEIGHT: u64 = 40_000_000;
/// The most loops of a function that lie in each other. That one has 10.
pub const MAX_LOOP_DEPTH: usize = 64;
/// The most types of the modules in a server part. That one has 170.
pub const MAX_SERVER_TYPES: usize = 10_000;
/// The most values a function is given, and the most it gives.
pub const MAX_FUNCTION_VALUES: usize = 64;
/// The most globals, pieces of data and elements of tables that have to be
/// computed or put into their place at the start, a long expression for one of
/// them counting with each of its steps. That one has 130.
pub const MAX_SERVER_SETUP: usize = 10_000;
/// The most modules and components inside of a server part, the most memories
/// and the most tables they have. That one has 4, 1 and 2. The compiler lays
/// out the first contents of each memory and table, which can be a mebibyte or
/// four for a few bytes of data.
pub const MAX_SERVER_MODULES: usize = 16;
/// See [`MAX_SERVER_MODULES`]. It holds for those of all instances too.
pub const MAX_SERVER_MEMORIES: usize = 4;
/// See [`MAX_SERVER_MEMORIES`].
pub const MAX_SERVER_TABLES: usize = 8;
/// The most instances a server part makes of its modules and components. That
/// one has 4.
pub const MAX_SERVER_INSTANCES: usize = 16;
/// The most the host keeps for each function, import, global and piece of data
/// of an instance: two entries of 32 bytes for a function that is imported and
/// put into a table.
pub const INSTANCE_ITEM_LEN: usize = 64;
/// The most it keeps of that for all instances.
pub const MAX_INSTANCE_STATE_LEN: usize = 8 * MIB;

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
/// The most steps of putting one text together: the pieces of its messages, the
/// choices of its selections and the messages it names, as often as each is
/// looked at.
pub const MAX_TEXT_STEPS: usize = 1000;
/// How deep the messages, the selections and the brackets of one text may lie in
/// each other.
pub const MAX_TEXT_DEPTH: usize = 32;
/// The most characters of one text. Who shows it may take fewer.
pub const MAX_TEXT_CHARS: usize = 4096;
/// The most bytes of the messages that are read for one text, one that is named
/// twice counting twice.
pub const MAX_TEXT_SOURCE_LEN: usize = 4 * MAX_MESSAGE_LEN;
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
pub const MAX_ID_LEN: usize = wire::MAX_PLUGIN_ID_LEN;
/// The parts of an id between its dots.
pub const ID_PARTS: core::ops::RangeInclusive<usize> = 2..=8;
/// The most characters of the version of a plugin.
pub const MAX_VERSION_LEN: usize = wire::MAX_PLUGIN_VERSION_LEN;
/// The most characters of the key of a text.
pub const MAX_TEXT_KEY_LEN: usize = wire::MAX_PLUGIN_TEXT_KEY_CHARS;
/// The most characters of a text the manifest names.
pub const MAX_NAMED_TEXT_CHARS: usize = 200;
/// The most entries of `network`.
pub const MAX_NETWORK_RULES: usize = wire::MAX_PLUGIN_NETWORK_RULES;
/// The most settings.
pub const MAX_SETTINGS: usize = wire::MAX_PLUGIN_SETTINGS;
/// The most characters of the key of a setting and of the value of a choice.
pub const MAX_SETTING_KEY_LEN: usize = wire::MAX_PLUGIN_SETTING_KEY_LEN;
/// The most characters somebody may write into a setting.
pub const MAX_SETTING_CHARS: u32 = wire::MAX_PLUGIN_SETTING_CHARS as u32;
/// The most roles a setting of the kind `roles` names: as many as a server
/// has.
pub const MAX_SETTING_ROLES: usize = 250;
/// How many choices a setting has.
pub const CHOICES: core::ops::RangeInclusive<usize> = 2..=wire::MAX_PLUGIN_CHOICES;
/// The most commands.
pub const MAX_COMMANDS: usize = wire::MAX_PLUGIN_COMMANDS;
/// The most characters of the name of a command.
pub const MAX_COMMAND_LEN: usize = wire::MAX_PLUGIN_COMMAND_LEN;
