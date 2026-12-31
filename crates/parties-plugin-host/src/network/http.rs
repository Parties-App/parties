//! The client of `wasi:http` 0.3. wasmtime-wasi-http reads and writes the
//! interface; who is asked, and over what, is decided here, because the
//! connector it brings looks at nothing.
//!
//! Every request has a connection of its own, straight to an address that was
//! looked at: no proxy, whatever the environment of the server says, and no
//! redirect is followed. An answer that points elsewhere goes to the plugin,
//! and what it makes of it is another request.

mod course;
mod exchange;
mod guest;
mod heads;
mod tls;
mod wire;

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use http::header::HOST;
use http::uri::{Authority, PathAndQuery, Scheme};
use http::{HeaderValue, Method, Request, Response, Uri};
use parties_plugin_api::Host;
use tokio::sync::Mutex;
use tokio::task::yield_now;
use tokio::time::timeout;
use wasmtime_wasi_http::{Error, RequestOptions, WasiBody, WasiHttpHooks};

use course::Course;
use exchange::Order;
use guest::{Interest, Introduction};
pub(crate) use heads::add_to_linker;
pub(crate) use tls::Tls;
use wire::{Stream, Wire};

use super::errors::Fault;
use super::tcp;
use super::{Family, Reach};
use crate::limits::{WEB_CONNECTING, WEB_SILENCE};
use crate::open::Connection;

/// What goes on until the exchange is over.
type Driving = Box<dyn Future<Output = Result<(), Error>> + Send>;
type Answered = Result<(Response<WasiBody>, Driving), Error>;

/// Sends the requests of one plugin.
pub(crate) struct WebHooks {
    reach: Arc<Reach>,
    introduction: Introduction,
    /// Whose answer is handed over. While a plugin takes one it has more of
    /// [`MAX_TASK_ENTRIES`](crate::limits::MAX_TASK_ENTRIES) than a moment
    /// later. If many that came together were handed over at once, a plugin
    /// would be ended for what the servers did. An error waits for nobody, or
    /// the entries of all that are refused at once would come together.
    turn: Arc<Mutex<()>>,
}

impl WebHooks {
    pub(crate) fn new(reach: Arc<Reach>) -> Self {
        Self {
            reach,
            introduction: Introduction::default(),
            turn: Arc::default(),
        }
    }
}

impl WasiHttpHooks for WebHooks {
    /// It would count to what a plugin may say, and whoever said all of that
    /// would be ended.
    fn set_host_header(&mut self) -> bool {
        false
    }

    fn send_request(
        &mut self,
        mut request: Request<WasiBody>,
        options: Option<RequestOptions>,
        _taken: Driving,
    ) -> Box<dyn Future<Output = Answered> + Send> {
        let reach = Arc::clone(&self.reach);
        let options = options.unwrap_or_default();
        let interest = self.introduction.ask(request.body_mut());
        let turn = Arc::clone(&self.turn);
        Box::new(async move {
            let interest = interest.ok_or(Error::HttpProtocolError)?;
            let answer = send(&reach, request, options, interest).await?;
            let _turn = turn.lock().await;
            // The runtime comes back when the plugin has nothing left to do, or
            // gives the thread back in between, as at the end of each slice:
            // then one more answer is there while it still takes the last.
            yield_now().await;
            Ok(answer)
        })
    }
}

/// Whom a request goes to.
struct Target {
    host: Host,
    port: u16,
    is_secret: bool,
}

impl Target {
    fn of(uri: &Uri) -> Result<Self, Error> {
        let is_secret = match uri.scheme() {
            Some(scheme) if *scheme == Scheme::HTTPS => true,
            Some(scheme) if *scheme == Scheme::HTTP => false,
            _ => return Err(Error::HttpProtocolError),
        };
        let authority = uri.authority().ok_or(Error::HttpRequestUriInvalid)?;
        // A name of a user stands before the host and may look like one.
        if authority.as_str().contains('@') {
            return Err(Error::HttpRequestUriInvalid);
        }
        let host = Host::parse(authority.host()).map_err(|_| Error::HttpRequestUriInvalid)?;
        let default = if is_secret { 443 } else { 80 };
        let port = authority.port_u16().unwrap_or(default);
        Ok(Self {
            host,
            port,
            is_secret,
        })
    }
}

/// The shorter of what the plugin asks for and what there is at most.
fn patience(asked: Option<Duration>, most: Duration) -> Duration {
    asked.map_or(most, |asked| asked.min(most))
}

async fn send(
    reach: &Reach,
    mut request: Request<WasiBody>,
    options: RequestOptions,
    interest: Interest,
) -> Answered {
    let target = Target::of(request.uri())?;
    // It would make a tunnel of the connection.
    if request.method() == Method::CONNECT {
        return Err(Error::HttpRequestMethodInvalid);
    }
    let host = request.uri().authority().map(Authority::as_str);
    let host = HeaderValue::from_str(host.unwrap_or_default());
    let host = host.map_err(|_| Error::HttpRequestUriInvalid)?;
    let told = request.headers_mut().try_insert(HOST, host);
    told.map_err(|_| Error::HttpRequestHeaderSectionSize(None))?;
    // Whom it is for is known by the connection and stands in `host`. Only a
    // proxy is told more.
    let path = request.uri().path_and_query().cloned();
    *request.uri_mut() = Uri::from(path.unwrap_or(PathAndQuery::from_static("/")));

    let between = patience(options.between_bytes_timeout, WEB_SILENCE);
    let connecting = patience(options.connect_timeout, WEB_CONNECTING);
    let course = Course::new();
    let opened = timeout(connecting, reach.open_web(&target, &course, between)).await;
    let (stream, place) = opened.map_err(|_| Error::ConnectionTimeout)??;
    let order = Order {
        stream,
        course,
        place,
        request,
        first: patience(options.first_byte_timeout, WEB_SILENCE),
        between,
        interest,
    };
    order.send().await
}

/// A connection for one request, and the place it takes.
type Opened = (Box<dyn Stream>, Arc<Connection>);

impl Reach {
    /// A connection to a host that `network` lets HTTP go to. The host may
    /// take nothing for so long.
    async fn open_web(
        &self,
        target: &Target,
        course: &Arc<Course>,
        patience: Duration,
    ) -> Result<Opened, Error> {
        if !self.rules.iter().any(|rule| rule.allows_http(&target.host)) {
            return Err(Error::HttpRequestDenied);
        }
        let Host::Name(name) = &target.host else {
            return Err(Error::HttpRequestDenied);
        };
        // Whoever waits for the name has a place already, for it has all of
        // its request.
        let place = self.place().map_err(unresolved)?;
        let addresses = self.resolve(name.clone(), Arc::clone(&place)).await;
        let addresses = addresses.map_err(unresolved)?;
        let mut failure = Error::DestinationIpProhibited;
        let mut connected = None;
        for address in addresses {
            let address = SocketAddr::new(address, target.port);
            match self.connect_web(address).await {
                Ok(stream) => {
                    connected = Some(stream);
                    break;
                }
                Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {}
                Err(error) => failure = Error::Connect(error),
            }
        }
        let stream = connected.ok_or(failure)?;
        let wire = Wire::new(stream, &self.traffic, &place, course, patience);
        let stream = if target.is_secret {
            self.all.tls.connect(name, wire).await?
        } else {
            Box::new(wire)
        };
        Ok((stream, place))
    }

    async fn connect_web(&self, address: SocketAddr) -> io::Result<tokio::net::TcpStream> {
        let family = if address.is_ipv4() {
            Family::V4
        } else {
            Family::V6
        };
        let socket = tcp::new_socket(family)?;
        let may = |address| self.is_reachable(address);
        let stream = tcp::connect(socket, address, &self.traffic, may).await?;
        stream.set_nodelay(true)?;
        Ok(stream)
    }
}

fn unresolved(fault: Fault) -> Error {
    match fault {
        Fault::Denied => Error::DestinationIpProhibited,
        Fault::NoPlace => Error::ConnectionLimitReached,
        _ => Error::DnsError {
            rcode: None,
            info_code: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_goes_to_the_host_it_names() {
        for (uri, expected) in [
            (
                "https://a.example.org/x",
                Some(("a.example.org", 443, true)),
            ),
            (
                "http://A.Example.org./x",
                Some(("a.example.org", 80, false)),
            ),
            (
                "http://a.example.org:8080",
                Some(("a.example.org", 8080, false)),
            ),
            ("http://[::ffff:10.0.0.1]/", Some(("10.0.0.1", 80, false))),
            // Other ways to write 127.0.0.1.
            ("http://2130706433/", None),
            ("http://0x7f.1/", None),
            ("http://127.1/", None),
            ("http://a.example.org@127.0.0.1/", None),
            ("http://127.0.0.1@a.example.org/", None),
            ("ftp://a.example.org/", None),
            ("/only/a/path", None),
        ] {
            let target = Target::of(&uri.parse().expect(uri));
            let target = target.ok().map(|target| {
                let host = target.host.to_string();
                (host, target.port, target.is_secret)
            });
            let expected = expected.map(|(host, port, secret)| (host.to_owned(), port, secret));
            assert_eq!(target, expected, "{uri}");
        }
    }

    #[test]
    fn nobody_waits_longer_than_there_is_time() {
        let second = Duration::from_secs(1);
        assert_eq!(patience(None, second), second);
        assert_eq!(patience(Some(second * 2), second), second);
        assert_eq!(patience(Some(second / 2), second), second / 2);
    }
}
