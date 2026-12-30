//! HTTP, which only WASI 0.3 has.

use wit_bindgen::{FutureReader, StreamReader};

use super::shown;
use crate::bindings::wasi::clocks::monotonic_clock::wait_for;
use crate::bindings::wasi::http::client;
use crate::bindings::wasi::http::types::{
    ErrorCode, Fields, Method, Request, RequestOptions, Response, Scheme,
};
use crate::bindings::wit_future;

/// The body of an answer that is not read.
pub type Answer = (
    StreamReader<u8>,
    FutureReader<Result<Option<Fields>, ErrorCode>>,
);

const MILLISECOND: u64 = 1_000_000;

/// How long the other side may be silent before the answer and in it, how long
/// it may take to connect, and how long the plugin does something else behind
/// the first byte, in milliseconds.
#[derive(Default)]
pub struct Times {
    pub first: Option<u64>,
    pub between: Option<u64>,
    pub connecting: Option<u64>,
    pub nap: u64,
}

/// What a request says behind its headers.
pub struct Said {
    pub body: Option<StreamReader<u8>>,
    pub trailers: FutureReader<Result<Option<Fields>, ErrorCode>>,
}

impl Said {
    pub fn nothing() -> Self {
        let (_, trailers) = wit_future::new(|| Ok(None));
        Self {
            body: None,
            trailers,
        }
    }
}

/// A request, and what becomes of it on its way.
pub type Asked = (Request, FutureReader<Result<(), ErrorCode>>);

async fn ask(url: &str, method: Method, times: &Times) -> Result<Response, ErrorCode> {
    let (request, _sent) = request(url, &method, Fields::new(), Said::nothing(), times)?;
    client::send(request).await
}

pub fn request(
    url: &str,
    method: &Method,
    headers: Fields,
    said: Said,
    times: &Times,
) -> Result<Asked, ErrorCode> {
    let (scheme, rest) = url.split_once("://").expect("a scheme");
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let scheme = match scheme {
        "http" => Scheme::Http,
        "https" => Scheme::Https,
        other => Scheme::Other(other.to_owned()),
    };
    let time = |time: Option<u64>| time.map(|time| time * MILLISECOND);
    let options = RequestOptions::new();
    let set = options
        .set_first_byte_timeout(time(times.first))
        .and_then(|()| options.set_between_bytes_timeout(time(times.between)))
        .and_then(|()| options.set_connect_timeout(time(times.connecting)));
    set.expect("times");
    let (request, sent) = Request::new(headers, said.body, said.trailers, Some(options));
    request.set_method(method).expect("a method");
    if request.set_scheme(Some(&scheme)).is_err()
        || request.set_authority(Some(authority)).is_err()
        || request
            .set_path_with_query(Some(&format!("/{path}")))
            .is_err()
    {
        return Err(ErrorCode::HttpRequestUriInvalid);
    }
    Ok((request, sent))
}

/// The status, where it points to, and what it says.
pub async fn get(url: &str, times: Times) -> Result<String, ErrorCode> {
    let answer = ask(url, Method::Get, &times).await?;
    read(answer, times.nap).await
}

/// The same of an answer that is there.
pub async fn read(answer: Response, nap: u64) -> Result<String, ErrorCode> {
    let status = answer.get_status_code();
    let places = answer.get_headers().get("location");
    let place = places.first().map(|place| shown(place));
    let (_, taken) = wit_future::new(|| Ok(()));
    let (mut stream, trailers) = Response::consume_body(answer, taken);
    let mut body = Vec::from_iter(stream.next().await);
    wait_for(nap * MILLISECOND).await;
    body.extend(stream.collect().await);
    trailers.await?;
    Ok(format!(
        "{status} {} {}",
        place.unwrap_or("-".to_owned()),
        shown(&body)
    ))
}

pub async fn begin(url: &str) -> Result<Answer, ErrorCode> {
    ask(url, Method::Get, &Times::default()).await.map(begun)
}

/// An answer nobody reads yet.
pub fn begun(answer: Response) -> Answer {
    let (_, taken) = wit_future::new(|| Ok(()));
    Response::consume_body(answer, taken)
}

pub async fn tunnel(url: &str) -> Result<String, ErrorCode> {
    let answer = ask(url, Method::Connect, &Times::default()).await?;
    Ok(answer.get_status_code().to_string())
}
