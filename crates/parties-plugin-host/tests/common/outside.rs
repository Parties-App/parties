//! An internet that lies on the loopback of this machine: a few servers, and
//! who knows their names.

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex, OnceLock};
use std::time::{Duration, Instant};

use parties_plugin_host::{Block, Networks, Outside, Resolver};
use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair};
use rustls::pki_types::PrivateKeyDer;
use socket2::{Domain, Socket, Type};

use super::endings::Endings;
use super::patient::Patient;

/// The length of what `/big` says.
pub const BIG: usize = 3 * 1024 * 1024;
/// And `/middle`.
pub const MIDDLE: usize = 300_000;
/// How much `/sipping` takes in a second.
pub const SIPPED: usize = 400 * 1024;
/// So many are answered at the same moment by `/together`.
pub const TOGETHER: usize = 80;
/// How long `/halting` is silent in the middle of its answer.
pub const HALT: Duration = Duration::from_millis(1500);
/// How much `/deaf` says at once. Elsewhere it never pauses. macOS has one
/// memory for the network of the whole machine, 128 MiB on GitHub's, and here
/// both sides of every connection lie in it: 80 of them that said more would
/// take all of it, which is not the doing of the plugin. This is still more than
/// twice what the host keeps of an answer.
const SAID_AT_ONCE: usize = if cfg!(target_vendor = "apple") {
    256 * 1024
} else {
    usize::MAX
};
/// The name the certificate of [`Servers::secret`] is for.
pub const SECRET_NAME: &str = "secret.test";

/// The servers. They are there for as long as the tests run.
pub struct Servers {
    /// Says what it heard, when nothing more comes.
    pub echo: SocketAddr,
    /// How many of its connections are open.
    pub echo_open: Arc<AtomicUsize>,
    /// Says every datagram back, behind one that comes from somebody else.
    pub echo_udp: SocketAddr,
    pub web: SocketAddr,
    /// How many wait for the rest of `/stalling`.
    pub stalling: Arc<AtomicUsize>,
    /// How many still talk at `/early`, which has answered.
    pub ignored: Arc<AtomicUsize>,
    /// And at `/dripping`.
    pub dripping: Arc<AtomicUsize>,
    /// How those ended that went to `/heed`.
    pub endings: Endings,
    /// The same with a certificate.
    pub secret: SocketAddr,
    /// The certificate of the authority behind it.
    pub authority: Vec<u8>,
    /// Two that a plugin may not reach, though somebody listens there.
    pub hidden: TcpListener,
    pub hidden_udp: UdpSocket,
    /// Ports nobody has, which a plugin may listen on.
    pub free: [u16; 2],
}

impl Servers {
    /// The addresses the host of the server allows.
    pub fn allowed(&self) -> Vec<SocketAddr> {
        vec![self.echo, self.echo_udp, self.web, self.secret]
    }

    /// Nobody came where nobody may.
    pub fn nobody_came(&self) {
        let nobody = io::ErrorKind::WouldBlock;
        let came = self.hidden.accept();
        assert_eq!(came.expect_err("nobody came").kind(), nobody);
        let came = self.hidden_udp.recv(&mut [0; 8]);
        assert_eq!(came.expect_err("nothing came").kind(), nobody);
    }
}

pub fn servers() -> &'static Servers {
    static SERVERS: OnceLock<Servers> = OnceLock::new();
    SERVERS.get_or_init(start)
}

fn listen() -> (TcpListener, SocketAddr) {
    let listener = Socket::new(Domain::IPV4, Type::STREAM, None).expect("a socket");
    // Whoever is not listened to notices soon.
    let small = listener.set_recv_buffer_size(16 * 1024);
    small.expect("a buffer");
    let any = SocketAddr::from((LOCALHOST, 0));
    listener.bind(&any.into()).expect("a port");
    listener.listen(256).expect("others come");
    let listener = TcpListener::from(listener);
    let address = listener.local_addr().expect("its address");
    (listener, address)
}

/// Serves everybody who comes, each on a thread.
fn serve(serve: impl Fn(Patient) -> io::Result<()> + Clone + Send + 'static) -> SocketAddr {
    let (listener, address) = listen();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let serve = serve.clone();
            // Whoever is gone before the end does not matter.
            std::thread::spawn(move || drop(serve(Patient(stream))));
        }
    });
    address
}

fn start() -> Servers {
    let open = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&open);
    let echo = serve(move |mut stream| {
        counted.fetch_add(1, Ordering::SeqCst);
        let mut heard = Vec::new();
        let said = stream
            .read_to_end(&mut heard)
            .and_then(|_| stream.write_all(&heard));
        counted.fetch_sub(1, Ordering::SeqCst);
        said
    });
    let (hidden, _) = listen();
    hidden.set_nonblocking(true).expect("it does not wait");
    let hidden_udp = UdpSocket::bind("127.0.0.1:0").expect("a port");
    hidden_udp.set_nonblocking(true).expect("it does not wait");
    let counts = Counts {
        endings: Endings::default(),
        together: Arc::new(Barrier::new(TOGETHER)),
        stalling: Arc::default(),
        ignored: Arc::default(),
        dripping: Arc::default(),
    };
    let counted = counts.clone();
    let web = serve(move |mut stream| {
        let raw = stream.0.try_clone()?;
        answer(&mut stream, &raw, &counted)
    });
    let counted = counts.clone();
    let (config, authority) = certificate();
    let secret = serve(move |stream| {
        let session = rustls::ServerConnection::new(Arc::clone(&config));
        let mut session = session.map_err(io::Error::other)?;
        // A test measures this process.
        session.set_buffer_limit(Some(16 * 1024));
        let raw = stream.0.try_clone()?;
        let mut stream = rustls::StreamOwned::new(session, stream);
        answer(&mut stream, &raw, &counted)?;
        stream.conn.send_close_notify();
        stream.flush()
    });
    let free = [listen(), listen()].map(|(_, address)| address.port());
    Servers {
        echo,
        echo_open: open,
        echo_udp: echo_udp(),
        web,
        stalling: counts.stalling,
        ignored: counts.ignored,
        dripping: counts.dripping,
        endings: counts.endings,
        secret,
        authority,
        hidden,
        hidden_udp,
        free,
    }
}

fn echo_udp() -> SocketAddr {
    let socket = UdpSocket::bind("127.0.0.1:0").expect("a port");
    let stranger = UdpSocket::bind("127.0.0.1:0").expect("a port");
    let address = socket.local_addr().expect("its address");
    std::thread::spawn(move || {
        let mut heard = [0; 2048];
        loop {
            // On Windows an answer nobody took shows here.
            if let Ok((len, from)) = socket.recv_from(&mut heard) {
                let _ = stranger.send_to(b"stranger", from);
                let _ = socket.send_to(&heard[..len], from);
            }
        }
    });
    address
}

fn certificate() -> (Arc<rustls::ServerConfig>, Vec<u8>) {
    let mut params = CertificateParams::new(Vec::new()).expect("no name");
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let key = KeyPair::generate().expect("a key");
    let authority = CertifiedIssuer::self_signed(params, key).expect("an authority");
    let key = KeyPair::generate().expect("a key");
    let params = CertificateParams::new(vec![SECRET_NAME.to_owned()]).expect("a name");
    let certificate = params.signed_by(&key, &authority).expect("a certificate");
    let key = PrivateKeyDer::try_from(key.serialize_der()).expect("a key");
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_no_client_auth()
        .with_single_cert(vec![certificate.der().clone()], key)
        .expect("they fit");
    (Arc::new(config), authority.der().to_vec())
}

/// Who is somewhere now, and how others ended.
#[derive(Clone)]
struct Counts {
    endings: Endings,
    together: Arc<Barrier>,
    stalling: Arc<AtomicUsize>,
    ignored: Arc<AtomicUsize>,
    dripping: Arc<AtomicUsize>,
}

/// Answers one request that comes over this connection.
fn answer(stream: &mut (impl Read + Write), raw: &TcpStream, counts: &Counts) -> io::Result<()> {
    let mut reader = BufReader::new(&mut *stream);
    let mut lines = reader.by_ref().lines();
    let request = lines.next().unwrap_or_else(|| Ok(String::new()))?;
    let mut host = String::new();
    let mut head = vec![request.clone()];
    for line in lines {
        let line = line?;
        if let Some(name) = line.to_ascii_lowercase().strip_prefix("host: ") {
            name.clone_into(&mut host);
        } else if line.is_empty() {
            break;
        } else {
            head.push(line);
        }
    }
    let path = request.split(' ').nth(1).unwrap_or_default();
    if let Some(path) = path.strip_prefix("/heed/") {
        counts.endings.heed(&mut Through(reader), raw, path);
        return Ok(());
    }
    let letters = match path {
        "/count" => count(&mut reader, None)?,
        // As much as that takes to come over a slow line.
        "/sipping" => count(&mut reader, Some(SIPPED))?,
        "/head" => said_length(&mut reader, &head)?,
        _ => 0,
    };
    if path == "/silent" {
        // Until whoever asked is gone.
        return stream.read(&mut [0]).map(drop);
    }
    if path == "/early" || path == "/dripping" {
        let drips = path == "/dripping";
        let count = if drips {
            &counts.dripping
        } else {
            &counts.ignored
        };
        count.fetch_add(1, Ordering::SeqCst);
        let gone = ignore(stream, raw, drips);
        count.fetch_sub(1, Ordering::SeqCst);
        return gone;
    }
    if path == "/together" {
        counts.together.wait();
    }
    if path == "/together" || path.starts_with("/deaf") {
        return talk_only(stream);
    }
    let (status, place, body) = match path.split_once("?to=") {
        Some((_, place)) => ("302 Found", place, Vec::new()),
        None if path == "/big" => ("200 OK", "", vec![b'b'; BIG]),
        None if path == "/middle" => ("200 OK", "", vec![b'm'; MIDDLE]),
        // More than anybody has to read before the answer begins.
        None if path == "/long" => ("200 OK", &*"l".repeat(100_000), Vec::new()),
        None if path == "/count" || path == "/sipping" => {
            ("200 OK", "", letters.to_string().into_bytes())
        }
        // What it said, without the host, and how many letters came of it.
        None if path == "/head" => {
            let told = format!("{} | {letters}", head.join(" | "));
            ("200 OK", "", told.into_bytes())
        }
        None => ("200 OK", "", format!("{path} of {host}").into_bytes()),
    };
    let place = if place.is_empty() {
        String::new()
    } else {
        format!("location: {place}\r\n")
    };
    let head = format!(
        "HTTP/1.1 {status}\r\ncontent-length: {}\r\n{place}\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    if path == "/stalling" {
        stream.write_all(&body[..1])?;
        counts.stalling.fetch_add(1, Ordering::SeqCst);
        // The rest never comes, until whoever asked is gone.
        let gone = stream.read(&mut [0]).map(drop);
        counts.stalling.fetch_sub(1, Ordering::SeqCst);
        return gone;
    }
    if path == "/halting" {
        stream.write_all(&body[..1])?;
        stream.flush()?;
        std::thread::sleep(HALT);
        return stream.write_all(&body[1..]);
    }
    if path == "/more" {
        stream.write_all(&[&body[..], b"\r\n"].concat())?;
        return stream.flush();
    }
    stream.write_all(&body)?;
    if path == "/abrupt" {
        stream.flush()?;
        // It does not say that nothing more comes.
        return Err(io::ErrorKind::ConnectionAborted.into());
    }
    stream.flush()
}

/// Answers at once and stays until the other side is gone. Of what that still
/// says it takes nothing, or a little now and then.
fn ignore(stream: &mut (impl Read + Write), raw: &TcpStream, drips: bool) -> io::Result<()> {
    stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nhello")?;
    stream.flush()?;
    // So little that it has not taken everything when its time is up.
    let mut drop = [0; 200];
    loop {
        std::thread::sleep(Duration::from_millis(100));
        // Only Windows throws away what came before a connection was cut.
        // Elsewhere that would be read first, for as long again.
        if let Some(cut) = raw.take_error()? {
            return Err(cut);
        }
        if !drips {
            // Nobody waits for this. It shows whether somebody is there.
            stream.write_all(b"?")?;
        } else if stream.read(&mut drop)? == 0 {
            return Ok(());
        }
    }
}

/// Answers without an end, and takes nothing of what the other side says.
fn talk_only(stream: &mut impl Write) -> io::Result<()> {
    stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 1000000000\r\n\r\n")?;
    let piece = [b'd'; 4096];
    for _ in 0..SAID_AT_ONCE / piece.len() {
        stream.write_all(&piece)?;
    }
    // Until whoever asked is gone.
    loop {
        std::thread::sleep(Duration::from_millis(100));
        stream.write_all(&piece[..1])?;
    }
}

/// Reads what is in a reader first, and writes to what it reads from.
struct Through<S: Read>(BufReader<S>);

impl<S: Read> Read for Through<S> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.0.read(bytes)
    }
}

impl<S: Read + Write> Write for Through<S> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.get_mut().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.get_mut().flush()
    }
}

/// How many letters came, by what the headers say of the length.
fn said_length(stream: &mut impl Read, head: &[String]) -> io::Result<usize> {
    let value = |name| head.iter().find_map(|line| line.strip_prefix(name));
    if value("transfer-encoding: ") == Some("chunked") {
        return count(stream, None);
    }
    let len = value("content-length: ").and_then(|len| len.parse().ok());
    let mut letters = vec![0; len.unwrap_or(0)];
    stream.read_exact(&mut letters)?;
    Ok(letters.len())
}

/// How many letters a body in pieces has. It takes no more of them than so many
/// a second. It keeps to the clock, because a sleep may last much longer than
/// it was asked to.
fn count(stream: &mut impl Read, a_second: Option<usize>) -> io::Result<usize> {
    let (start, mut taken) = (Instant::now(), 0);
    let (mut letters, mut end, mut bytes) = (0, [0; 5], [0; 8192]);
    while end != *b"0\r\n\r\n" {
        if let Some(a_second) = a_second {
            let due = Duration::from_secs_f64((taken + bytes.len()) as f64 / a_second as f64);
            std::thread::sleep(due.saturating_sub(start.elapsed()));
        }
        let read = stream.read(&mut bytes)?;
        taken += read;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        letters += bytes[..read].iter().filter(|byte| **byte == b'x').count();
        for byte in &bytes[..read] {
            end.rotate_left(1);
            end[4] = *byte;
        }
    }
    Ok(letters)
}

/// Knows the names a test gives it. When a name has several answers, each is
/// given once and the last one from then on.
#[derive(Default)]
pub struct Names {
    known: Mutex<HashMap<String, Vec<Vec<IpAddr>>>>,
    asked: Mutex<Vec<String>>,
    /// Those that wait for [`answers`](Self::answers).
    pub waiting: AtomicUsize,
    held: Mutex<bool>,
    let_go: std::sync::Condvar,
    pub breaks: Mutex<bool>,
}

impl Names {
    pub fn new(names: &[(&str, &[&str])]) -> Arc<Self> {
        let names = names.iter().map(|(name, answers)| {
            let answers = answers.iter().map(|addresses| {
                let addresses = addresses.split_whitespace();
                addresses.map(|text| text.parse().expect(text)).collect()
            });
            ((*name).to_owned(), answers.collect())
        });
        Arc::new(Self {
            known: Mutex::new(names.collect()),
            ..Self::default()
        })
    }

    pub fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().expect("the names"))
    }

    /// From now on nobody is answered, or everybody.
    pub fn hold(&self, holds: bool) {
        *self.held.lock().expect("a flag") = holds;
        self.let_go.notify_all();
    }
}

impl Resolver for Names {
    fn resolve(&self, name: &str) -> io::Result<Vec<IpAddr>> {
        assert!(!*self.breaks.lock().expect("a flag"), "a resolver breaks");
        self.asked.lock().expect("the names").push(name.to_owned());
        self.waiting.fetch_add(1, Ordering::SeqCst);
        let held = self.held.lock().expect("a flag");
        drop(self.let_go.wait_while(held, |holds| *holds));
        self.waiting.fetch_sub(1, Ordering::SeqCst);
        let mut known = self.known.lock().expect("the names");
        let answers = known.get_mut(name).ok_or(io::ErrorKind::NotFound)?;
        Ok(if answers.len() > 1 {
            answers.remove(0)
        } else {
            answers[0].clone()
        })
    }
}

/// The networks a test says this machine is in.
pub struct Home(pub Mutex<io::Result<Vec<Block>>>);

impl Home {
    pub fn new(networks: &[(&str, u8)]) -> Arc<Self> {
        let networks = networks.iter().map(|(address, prefix)| {
            Block::around(address.parse().expect(address), *prefix).expect("a network")
        });
        Arc::new(Self(Mutex::new(Ok(networks.collect()))))
    }
}

impl Networks for Home {
    fn read(&self) -> io::Result<Vec<Block>> {
        match &*self.0.lock().expect("the networks") {
            Ok(networks) => Ok(networks.clone()),
            Err(error) => Err(error.kind().into()),
        }
    }
}

/// What a plugin of a test has outside: these names, and a machine that is in
/// no network.
pub fn outside(names: &Arc<Names>) -> Outside {
    Outside {
        networks: Home::new(&[("127.0.0.1", 8)]),
        resolver: names.clone(),
    }
}

/// Waits until something is so.
pub async fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    for _ in 0..3000 {
        if is_so() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("{what} does not happen");
}

pub const LOCALHOST: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
