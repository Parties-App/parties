//! A server part that calls the host straight from its own code: see
//! `straight.wat`.

/// What the code can call: the name there and the type.
const FUNCTIONS: [(&str, &str); 30] = [
    ("now", "(result i64)"),
    ("send", "(param i64 i32 i32 i32)"),
    ("post", "(param i64 i32 i32 i32)"),
    ("post-async", "(param i64 i32 i32 i32) (result i32)"),
    ("listen", "(param i64 i32)"),
    ("clock2", "(result i64)"),
    ("stdout", "(result i32)"),
    ("write", "(param i32 i32 i32 i32)"),
    ("folders2", "(param i32)"),
    ("same2", "(param i32 i32) (result i32)"),
    ("network", "(result i32)"),
    ("network-drop", "(param i32)"),
    ("clock3", "(result i64)"),
    ("wait-for", "(param i64)"),
    ("folders3", "(param i32)"),
    ("same3", "(param i32 i32) (result i32)"),
    ("socket", "(param i32 i32)"),
    ("listening", "(param i32) (result i32)"),
    ("fields", "(result i32)"),
    ("has", "(param i32 i32 i32) (result i32)"),
    ("fields-drop", "(param i32)"),
    ("pipe", "(result i64)"),
    ("pipe-write", "(param i32 i32 i32) (result i32)"),
    ("pipe-read", "(param i32 i32 i32) (result i32)"),
    ("pipe-cancel", "(param i32) (result i32)"),
    ("set", "(result i32)"),
    ("set-drop", "(param i32)"),
    ("join", "(param i32 i32)"),
    ("event", "(param i32 i32 i32) (result i32)"),
    ("return", "(param i32 i32 i32)"),
];

/// When it calls the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Starting,
    Running,
    Hearing,
}

/// Something it calls.
#[derive(Clone, Copy, Debug)]
pub struct Call {
    pub name: &'static str,
    /// What it needs before.
    pub ready: &'static str,
    pub call: &'static str,
    /// Whether it can be called in the start: nothing that may wait can.
    pub starts: bool,
}

const fn call(name: &'static str, call: &'static str) -> Call {
    with("", name, call)
}

const fn with(ready: &'static str, name: &'static str, call: &'static str) -> Call {
    Call {
        name,
        ready,
        call,
        starts: true,
    }
}

const fn waits(ready: &'static str, name: &'static str, call: &'static str) -> Call {
    Call {
        starts: false,
        ..with(ready, name, call)
    }
}

/// One of each kind: ours and those of both versions of WASI, those that
/// answer at once and those that may wait, called either way, with as much as
/// one call hands over or with nothing, and what wasmtime itself does.
pub const CALLS: [Call; 18] = [
    call("our time", "(drop (call $now))"),
    call(
        "our pages",
        "(call $send (i64.const 1) (i32.const 0) (i32.const 2097088) (i32.const 0))",
    ),
    call("our sound", "(call $listen (i64.const 1) (i32.const 0))"),
    waits(
        "",
        "our chat",
        "(call $post (i64.const 3) (i32.const 0) (i32.const 2097088) (i32.const 0))",
    ),
    call(
        "our chat, not waited for",
        "(drop (call $post-async (i64.const 3) (i32.const 0) (i32.const 2097088) (i32.const 0)))",
    ),
    call("clock 0.2", "(drop (call $clock2))"),
    with(
        "(local.set $one (call $stdout))",
        "output 0.2",
        "(call $write (local.get $one) (i32.const 0) (i32.const 2097088) (i32.const 0))",
    ),
    with(
        "(call $folders2 (i32.const 0)) (local.set $one (i32.load (i32.load (i32.const 0))))",
        "files 0.2",
        "(drop (call $same2 (local.get $one) (local.get $one)))",
    ),
    call("network 0.2", "(call $network-drop (call $network))"),
    call("clock 0.3", "(drop (call $clock3))"),
    waits("", "waiting 0.3", "(call $wait-for (i64.const 0))"),
    waits(
        "(call $folders3 (i32.const 0)) (local.set $one (i32.load (i32.load (i32.const 0))))",
        "files 0.3",
        "(drop (call $same3 (local.get $one) (local.get $one)))",
    ),
    with(
        "(call $socket (i32.const 0) (i32.const 0)) (local.set $one (i32.load (i32.const 4)))",
        "sockets 0.3",
        "(drop (call $listening (local.get $one)))",
    ),
    call("things of HTTP", "(call $fields-drop (call $fields))"),
    with(
        "(local.set $one (call $fields))",
        "HTTP",
        "(drop (call $has (local.get $one) (i32.const 0) (i32.const 2097088)))",
    ),
    call("sets of wasmtime", "(call $set-drop (call $set))"),
    waits(
        "(local.set $both (call $pipe)) (local.set $one (i32.wrap_i64 (local.get $both)))
        (local.set $two (i32.wrap_i64 (i64.shr_u (local.get $both) (i64.const 32))))",
        "a stream to itself",
        "(drop (call $pipe-write (local.get $two) (i32.const 0) (i32.const 2097088)))
        (drop (call $pipe-read (local.get $one) (i32.const 0) (i32.const 2097088)))
        (drop (call $pipe-cancel (local.get $two)))",
    ),
    call("memory", "(drop (memory.grow (i32.const 0)))"),
];

/// The component that does this so many times in a row, in one function.
pub fn component(what: &Call, times: usize, when: When) -> Vec<u8> {
    assert!(what.starts || when != When::Starting, "{}", what.name);
    let list = |line: fn(&(&str, &str)) -> String| FUNCTIONS.iter().map(line).collect::<String>();
    let imports =
        list(|(name, takes)| format!("(import \"host\" \"{name}\" (func ${name} {takes}))\n"));
    let exports = list(|(name, _)| format!("(export \"{name}\" (func ${name}))\n"));
    let (run, hears, start) = match when {
        When::Starting => ("(call $end)", "(call $end)", "(start $all)"),
        When::Running => ("(call $all) (call $end)", "(call $end)", ""),
        When::Hearing => (
            "(call $wait (local.get $events))",
            "(call $all) (call $end)",
            "",
        ),
    };
    let text = include_str!("straight.wat")
        .replace("{IMPORTS}", &imports)
        .replace("{EXPORTS}", &exports)
        .replace("{READY}", what.ready)
        .replace("{CALLS}", &what.call.repeat(times))
        .replace("{RUN}", run)
        .replace("{HEARS}", hears)
        .replace("{START}", start);
    wat::parse_str(&text).unwrap_or_else(|error| panic!("{}: {error}", what.name))
}
