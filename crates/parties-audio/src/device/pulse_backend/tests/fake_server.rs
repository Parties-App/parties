//! A stand-in for the sound server: it speaks as much of the protocol as the
//! backend asks for, and has no device behind it.

use core::time::Duration;
use std::collections::VecDeque;
use std::ffi::CString;
use std::io::{BufReader, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use pulseaudio::protocol::stream::StreamFlags;
use pulseaudio::protocol::{
    self, AuthReply, Command, CreatePlaybackStreamReply, CreateRecordStreamReply, Descriptor,
    ProtocolError, PulseError, Request, ServerInfo, SetClientNameReply, SinkInfo, SourceInfo,
};
use tempfile::TempDir;

const VERSION: u16 = protocol::MAX_VERSION;

/// What every stream is called. A connection has one at the most.
const CHANNEL: u32 = 3;

fn text(text: &str) -> CString {
    CString::new(text).unwrap()
}

pub(super) fn sink(index: u32, name: &str, description: &str) -> SinkInfo {
    SinkInfo {
        index,
        name: text(name),
        description: Some(text(description)),
        ..SinkInfo::default()
    }
}

pub(super) fn source(index: u32, name: &str, description: &str) -> SourceInfo {
    SourceInfo {
        index,
        name: text(name),
        description: Some(text(description)),
        ..SourceInfo::default()
    }
}

/// What happens at the moment a stream is asked for, or started.
#[derive(Clone, Copy, Debug)]
pub(super) enum Upset {
    Nothing,
    /// Every device goes and is back at once, with another index.
    BackInTime,
    /// The same, too late for the stream.
    BackTooLate,
    /// Every device goes for good.
    Gone,
    /// The server will not, though the device is there.
    Refused,
}

#[derive(Default)]
struct State {
    sinks: Vec<SinkInfo>,
    sources: Vec<SourceInfo>,
    default_sink: Option<CString>,
    default_source: Option<CString>,
    /// What the speakers were given.
    played: Vec<u8>,
    /// What the microphone hears when it is started.
    said: Vec<u8>,
    connections: Vec<UnixStream>,
    cookie: Option<[u8; 256]>,
    open: usize,
    /// How the streams were asked for, in the order they came.
    asked: Vec<StreamFlags>,
    /// Where every new stream goes, whatever was asked for.
    elsewhere: Option<u32>,
    upsets: VecDeque<Upset>,
    /// How long an answer takes.
    delay: Duration,
}

impl State {
    /// Lets the next upset happen, and says whether the request fails of it.
    fn upset(&mut self) -> bool {
        let upset = self.upsets.pop_front().unwrap_or(Upset::Nothing);
        match upset {
            Upset::Nothing | Upset::Refused => {}
            Upset::BackInTime | Upset::BackTooLate => {
                let sinks = self.sinks.iter_mut().map(|sink| &mut sink.index);
                let sources = self.sources.iter_mut().map(|source| &mut source.index);
                sinks.chain(sources).for_each(|index| *index += 100);
            }
            Upset::Gone => {
                self.sinks.clear();
                self.sources.clear();
            }
        }
        !matches!(upset, Upset::Nothing | Upset::BackInTime)
    }

    /// The device a new stream is on: `wanted` of `devices`, or the one the
    /// server prefers.
    fn place<'a>(
        &self,
        mut devices: impl Iterator<Item = (u32, &'a CString)>,
        wanted: Option<&CString>,
    ) -> u32 {
        let named = devices.find(|(_, name)| Some(*name) == wanted);
        self.elsewhere
            .unwrap_or_else(|| named.expect("the device was listed").0)
    }
}

pub(super) struct FakeServer {
    folder: TempDir,
    path: PathBuf,
    state: Arc<Mutex<State>>,
}

impl FakeServer {
    pub(super) fn start() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("native");
        Self::at(folder, path)
    }

    /// Listens at `path`, which is in `folder`. The thread ends with the
    /// tests.
    pub(super) fn at(folder: TempDir, path: PathBuf) -> Self {
        let listener = UnixListener::bind(&path).unwrap();
        let state = Arc::new(Mutex::new(State::default()));
        let shared = Arc::clone(&state);
        std::thread::spawn(move || {
            for socket in listener.incoming().map_while(Result::ok) {
                let shared = Arc::clone(&shared);
                {
                    let mut state = shared.lock().unwrap();
                    state.connections.push(socket.try_clone().unwrap());
                    state.open += 1;
                }
                std::thread::spawn(move || {
                    // It ends when the client goes.
                    let _ = serve(socket, &shared);
                    shared.lock().unwrap().open -= 1;
                });
            }
        });
        Self {
            folder,
            path,
            state,
        }
    }

    pub(super) fn path(&self) -> PathBuf {
        assert!(self.folder.path().exists());
        self.path.clone()
    }

    pub(super) fn set_sinks(&self, sinks: Vec<SinkInfo>, default: &str) {
        let mut state = self.state.lock().unwrap();
        state.sinks = sinks;
        state.default_sink = Some(text(default));
    }

    pub(super) fn set_sources(&self, sources: Vec<SourceInfo>, default: &str) {
        let mut state = self.state.lock().unwrap();
        state.sources = sources;
        state.default_source = Some(text(default));
    }

    pub(super) fn say(&self, samples: &[f32]) {
        let bytes = samples.iter().flat_map(|sample| sample.to_le_bytes());
        self.state.lock().unwrap().said = bytes.collect();
    }

    pub(super) fn played(&self) -> Vec<u8> {
        self.state.lock().unwrap().played.clone()
    }

    /// Lets in who shows this cookie alone. Before, anybody.
    pub(super) fn want_cookie(&self, cookie: [u8; 256]) {
        self.state.lock().unwrap().cookie = Some(cookie);
    }

    /// Puts every new stream on the device `index`, as a server does that has
    /// a filter in front of a device or remembers where a program was moved.
    pub(super) fn prefer(&self, index: u32) {
        self.state.lock().unwrap().elsewhere = Some(index);
    }

    /// What happens at the next requests for a stream or its start, one at
    /// each.
    pub(super) fn upset(&self, upsets: &[Upset]) {
        self.state.lock().unwrap().upsets = upsets.iter().copied().collect();
    }

    pub(super) fn be_slow(&self, delay: Duration) {
        self.state.lock().unwrap().delay = delay;
    }

    pub(super) fn asked(&self) -> Vec<StreamFlags> {
        self.state.lock().unwrap().asked.clone()
    }

    pub(super) fn connections(&self) -> usize {
        self.state.lock().unwrap().open
    }

    /// Asks the clients for `frames` frames more to play.
    pub(super) fn ask(&self, frames: u32) {
        let more = Command::Request(Request {
            channel: CHANNEL,
            length: frames * 8,
        });
        for connection in &mut self.state.lock().unwrap().connections {
            protocol::write_command_message(connection, u32::MAX, &more, VERSION).unwrap();
        }
    }

    /// Closes every connection, as a server that ends does.
    pub(super) fn hang_up(&self) {
        for connection in self.state.lock().unwrap().connections.drain(..) {
            let _ = connection.shutdown(Shutdown::Both);
        }
    }
}

fn serve(socket: UnixStream, state: &Mutex<State>) -> Result<(), ProtocolError> {
    let mut to = socket.try_clone()?;
    let mut from = BufReader::new(socket);
    loop {
        let Descriptor {
            length, channel, ..
        } = protocol::read_descriptor(&mut from)?;
        let mut message = vec![0; length as usize];
        from.read_exact(&mut message)?;
        if channel == u32::MAX {
            let (seq, command) = Command::read_tag_prefixed(&mut &message[..], VERSION)?;
            let delay = state.lock().unwrap().delay;
            std::thread::sleep(delay);
            answer(&mut to, seq, &command, &mut state.lock().unwrap())?;
        } else {
            state.lock().unwrap().played.extend(message);
        }
    }
}

fn answer(
    to: &mut impl Write,
    seq: u32,
    command: &Command,
    state: &mut State,
) -> Result<(), ProtocolError> {
    macro_rules! reply {
        ($reply:expr) => {
            protocol::write_reply_message(to, seq, $reply, VERSION)
        };
    }
    match command {
        Command::Auth(auth) if state.cookie.is_some_and(|cookie| auth.cookie != cookie) => {
            protocol::write_error(to, seq, &PulseError::AccessDenied)
        }
        // As PipeWire does it.
        Command::Auth(auth) if auth.cookie.len() != 256 => {
            protocol::write_error(to, seq, &PulseError::Invalid)
        }
        Command::Auth(_) => reply!(&AuthReply {
            version: VERSION,
            use_memfd: false,
            use_shm: false,
        }),
        Command::SetClientName(_) => reply!(&SetClientNameReply { client_id: 1 }),
        Command::GetServerInfo => reply!(&ServerInfo {
            default_sink_name: state.default_sink.clone(),
            default_source_name: state.default_source.clone(),
            ..ServerInfo::default()
        }),
        Command::GetSinkInfoList => reply!(&state.sinks),
        Command::GetSourceInfoList => reply!(&state.sources),
        Command::CreatePlaybackStream(params) => {
            state.asked.push(params.flags);
            if state.upset() {
                return protocol::write_error(to, seq, &PulseError::Io);
            }
            let sinks = state.sinks.iter().map(|sink| (sink.index, &sink.name));
            reply!(&CreatePlaybackStreamReply {
                channel: CHANNEL,
                sink_index: state.place(sinks, params.sink_name.as_ref()),
                requested_bytes: params.buffer_attr.target_length,
                buffer_attr: params.buffer_attr,
                sample_spec: params.sample_spec,
                channel_map: params.channel_map,
                ..CreatePlaybackStreamReply::default()
            })
        }
        Command::CreateRecordStream(params) => {
            state.asked.push(params.flags);
            if state.upset() {
                return protocol::write_error(to, seq, &PulseError::Io);
            }
            let sources = state.sources.iter();
            let sources = sources.map(|source| (source.index, &source.name));
            reply!(&CreateRecordStreamReply {
                channel: CHANNEL,
                sink_index: state.place(sources, params.source_name.as_ref()),
                buffer_attr: params.buffer_attr,
                sample_spec: params.sample_spec,
                channel_map: params.channel_map,
                ..CreateRecordStreamReply::default()
            })
        }
        Command::CorkRecordStream(_) | Command::CorkPlaybackStream(_) if state.upset() => {
            protocol::write_error(to, seq, &PulseError::NoEntity)
        }
        Command::CorkRecordStream(params) => {
            protocol::write_ack_message(to, seq)?;
            if params.cork {
                return Ok(());
            }
            protocol::write_memblock(to, CHANNEL, &state.said, 0)
        }
        _ => protocol::write_ack_message(to, seq),
    }
}
