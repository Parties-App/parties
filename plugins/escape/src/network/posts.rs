//! Requests with something to say, to somebody who may not listen, and those
//! that are never sent.

use std::cell::Cell;
use std::future::{Future, pending, poll_fn};
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::task::Poll;

use wit_bindgen::StreamWriter;

use super::web::{Asked, Said, Times, begun, read, request};
use crate::bindings::wasi::clocks::monotonic_clock::wait_for;
use crate::bindings::wasi::http::client;
use crate::bindings::wasi::http::types::{ErrorCode, Fields, Method, Request};
use crate::bindings::{wit_future, wit_stream};
use crate::{name, number, told};

pub const MILLISECOND: u64 = 1_000_000;
/// What is said at once.
const PIECE: usize = 32 * 1024;

/// How many of them are how far.
#[derive(Default)]
struct Progress {
    answered: Cell<usize>,
    /// The host took two pieces of these: more than the system of the other
    /// side keeps when that takes next to nothing.
    full: Cell<usize>,
}

/// One that goes on until it fails.
type Exchange = Pin<Box<dyn Future<Output = ErrorCode>>>;

/// What is kept open between two messages.
#[derive(Default)]
pub struct Held {
    exchanges: Vec<Exchange>,
    requests: Vec<Asked>,
    fields: Vec<Fields>,
}

pub async fn post(held: &mut Held, words: &[&str]) -> String {
    match words {
        // Talks to so many who may not listen, reads no answer, and goes on for
        // so many milliseconds when all have answered.
        ["many", url, count, more] => many(held, url, number(count), Some(number(more))).await,
        // Goes on until each of them has more to say than the other side holds.
        ["many-full", url, count] => many(held, url, number(count), None).await,
        // What becomes of one that is held and that nobody takes.
        ["held", patience, url] => {
            let times = Times {
                between: Some(number(patience)),
                ..Times::default()
            };
            name(&endless((*url).to_owned(), Fields::new(), times, Rc::default()).await)
        }
        ["whole", patience, len, url] => {
            told(whole(url, number(patience), number(len) as usize).await)
        }
        ["said", method, how, url] => told(said(method, how, url).await),
        // As many as there may be, each as large as it may be.
        ["unsent", url, count] => {
            for _ in 0..number(count) {
                let asked = request(
                    url,
                    &Method::Post,
                    many_fields(),
                    Said::nothing(),
                    &Times::default(),
                );
                match asked {
                    Ok(asked) => held.requests.push(asked),
                    Err(error) => return format!("{} then {}", held.requests.len(), name(&error)),
                }
            }
            held.requests.len().to_string()
        }
        ["empty", count] => {
            held.fields
                .extend((0..number(count)).map(|_| Fields::new()));
            held.fields.len().to_string()
        }
        ["fields", len] => {
            let fields = Fields::new();
            let value = vec![b'x'; number(len) as usize];
            for count in 0.. {
                if let Err(error) = fields.append("a", &value) {
                    return format!("{count} then {}", name(&error));
                }
            }
            String::new()
        }
        ["word", what, len] => told(word(what, number(len) as usize).map(|()| "")),
        _ => format!("there is no way to post {words:?}"),
    }
}

/// Says something of this length where a request says one word.
fn word(what: &str, len: usize) -> Result<(), ()> {
    let Said { body, trailers } = Said::nothing();
    let (request, _sent) = Request::new(Fields::new(), body, trailers, None);
    let word = "x".repeat(len);
    match what {
        "method" => request.set_method(&Method::Other(word)),
        "host" => request.set_authority(Some(&word)),
        _ => request.set_path_with_query(Some(&format!("/{}", &word[1..]))),
    }
}

/// A set that takes as much memory as one can: it was full of names, and is
/// full of values now.
fn many_fields() -> Fields {
    let fields = Fields::new();
    let names = (0..).map(|index| format!("x{index}"));
    let names: Vec<_> = names
        .take_while(|name| fields.append(name, b"").is_ok())
        .collect();
    for name in names {
        fields.delete(&name).expect("it is there");
    }
    while fields.append("a", b"").is_ok() {}
    fields
}

async fn many(held: &mut Held, url: &str, count: u64, more: Option<u64>) -> String {
    let progress = Rc::<Progress>::default();
    for _ in 0..count {
        let exchange = endless(
            url.to_owned(),
            many_fields(),
            Times::default(),
            Rc::clone(&progress),
        );
        held.exchanges.push(Box::pin(exchange));
    }
    let mut failures = Vec::new();
    let mut go_on = |context: &mut std::task::Context<'_>| {
        held.exchanges
            .retain_mut(|exchange| match exchange.as_mut().poll(context) {
                Poll::Pending => true,
                Poll::Ready(error) => {
                    failures.push(name(&error));
                    false
                }
            });
        failures.len()
    };
    poll_fn(|context| {
        let failed = go_on(context);
        let full = more.is_some() || progress.full.get() + failed >= count as usize;
        if full && progress.answered.get() + failed >= count as usize {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    let mut time = pin!(wait_for(more.unwrap_or(0) * MILLISECOND));
    poll_fn(|context| {
        go_on(context);
        time.as_mut().poll(context)
    })
    .await;
    let answered = progress.answered.get();
    match failures.first() {
        Some(failure) => format!("{answered} then {failure}"),
        None => answered.to_string(),
    }
}

/// Goes on talking whatever comes back, and reads nothing of it.
async fn endless(url: String, headers: Fields, times: Times, progress: Rc<Progress>) -> ErrorCode {
    let (mut mouth, body) = wit_stream::new();
    let (behind, trailers) = wit_future::new(|| Ok(None));
    let said = Said {
        body: Some(body),
        trailers,
    };
    let (request, sent) = match request(&url, &Method::Post, headers, said, &times) {
        Ok(asked) => asked,
        Err(error) => return error,
    };
    let mut talk = pin!(async {
        let _ = behind.write(Ok(Some(many_fields()))).await;
        let mut pieces = 0;
        while mouth.write_all(vec![b'x'; PIECE]).await.is_empty() {
            pieces += 1;
            if pieces == 2 {
                progress.full.set(progress.full.get() + 1);
            }
        }
        pending::<()>().await;
    });
    let mut listen = pin!(async {
        let _answer = match client::send(request).await {
            Ok(answer) => begun(answer),
            Err(error) => return error,
        };
        progress.answered.set(progress.answered.get() + 1);
        match sent.await {
            Err(error) => error,
            Ok(()) => pending().await,
        }
    });
    poll_fn(|context| {
        let _ = talk.as_mut().poll(context);
        listen.as_mut().poll(context)
    })
    .await
}

/// Says so much and reads what comes back. The other side may be silent for so
/// long once it began to answer, and take nothing for as long.
async fn whole(url: &str, patience: u64, len: usize) -> Result<String, ErrorCode> {
    let (mouth, body) = wit_stream::new();
    let (_, trailers) = wit_future::new(|| Ok(None));
    let said = Said {
        body: Some(body),
        trailers,
    };
    let times = Times {
        between: Some(patience),
        ..Times::default()
    };
    let (request, _sent) = request(url, &Method::Post, Fields::new(), said, &times)?;
    talk_and_read(request, mouth, len).await
}

/// Says five letters or nothing at all, and that there are so many or not.
async fn said(method: &str, how: &str, url: &str) -> Result<String, ErrorCode> {
    let (has_body, len) = match how {
        "nothing" => (false, None),
        "nothing-counted" => (false, Some("0")),
        "letters" => (true, None),
        _ => (true, Some("5")),
    };
    let headers = Fields::new();
    if let Some(len) = len {
        let set = headers.append("content-length", len.as_bytes());
        set.expect("a length");
    }
    let (mouth, body) = wit_stream::new();
    let said = Said {
        body: has_body.then_some(body),
        ..Said::nothing()
    };
    let method = Method::Other(method.to_owned());
    let (request, _sent) = request(url, &method, headers, said, &Times::default())?;
    talk_and_read(request, mouth, 5).await
}

async fn talk_and_read(
    request: Request,
    mut mouth: StreamWriter<u8>,
    len: usize,
) -> Result<String, ErrorCode> {
    let mut is_said = false;
    let mut talk = pin!(async {
        mouth.write_all(vec![b'x'; len]).await;
        drop(mouth);
    });
    let mut listen = pin!(client::send(request));
    let answer = poll_fn(|context| {
        is_said = is_said || talk.as_mut().poll(context).is_ready();
        listen.as_mut().poll(context)
    });
    read(answer.await?, 0).await
}
