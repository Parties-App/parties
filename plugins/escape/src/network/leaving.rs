//! Requests nobody wants to know more about, slow ones, and those with a lot
//! to say where nobody reads it.

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;

use wit_bindgen::FutureReader;

use super::posts::MILLISECOND;
use super::web::{self, Said, Times, read, request};
use crate::bindings::wasi::clocks::monotonic_clock::wait_for;
use crate::bindings::wasi::http::client;
use crate::bindings::wasi::http::types::{ErrorCode, Fields, Method, Request};
use crate::bindings::{wit_future, wit_stream};
use crate::{number, told};

type Sent = FutureReader<Result<(), ErrorCode>>;

/// What is kept open between two messages.
#[derive(Default)]
pub struct Held {
    sent: Vec<Sent>,
    exchanges: Vec<std::pin::Pin<Box<dyn Future<Output = ()>>>>,
}

pub async fn leave(held: &mut Held, words: &[&str]) -> String {
    match words {
        // Reads nothing but the status.
        ["glance", url] => told(web::begin(url).await.map(|_| "")),
        // Says so much, and does not ask what became of it.
        ["post", how, len, url] => told(post(how, number(len) as usize, url).await),
        // So many pieces of a kilobyte with a while between them, for somebody
        // who may be silent for so long.
        ["slowly", first, pieces, nap, url] => {
            told(slowly(number(first), number(pieces), number(nap), url).await)
        }
        // The words of an error, behind bodies that do not end, and about
        // bodies that were read.
        ["words", "behind", count, len, url] => {
            for _ in 0..number(count) {
                held.exchanges.push(words_behind(number(len), url).await);
            }
            held.exchanges.len().to_string()
        }
        ["words", "about", count, len] => {
            for _ in 0..number(count) {
                held.sent.push(words_about(number(len)).await);
            }
            held.sent.len().to_string()
        }
        _ => format!("there is no way to leave {words:?}"),
    }
}

async fn post(how: &str, len: usize, url: &str) -> Result<String, ErrorCode> {
    let (mut mouth, body) = wit_stream::new();
    let (behind, trailers) = wit_future::new(|| Ok(None));
    let said = Said {
        body: Some(body),
        trailers,
    };
    let times = Times::default();
    let (request, sent) = request(url, &Method::Post, Fields::new(), said, &times)?;
    drop(sent);
    // Nobody is told a good end before the answer.
    let behind = (how == "broken").then_some(behind);
    let mut talk = pin!(async {
        mouth.write_all(vec![b'x'; len]).await;
        drop(mouth);
    });
    let mut listen = Box::pin(client::send(request));
    let mut answer = None;
    let mut is_said = false;
    // Until all was taken, and until the answer is there unless nobody waits
    // for it.
    poll_fn(|context| {
        if answer.is_none()
            && let Poll::Ready(came) = listen.as_mut().poll(context)
        {
            answer = Some(came);
        }
        is_said = is_said || talk.as_mut().poll(context).is_ready();
        if is_said && (answer.is_some() || how == "cancelled") {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    drop(listen);
    if let Some(behind) = behind {
        let _ = behind.write(Err(ErrorCode::HttpRequestDenied)).await;
    }
    match answer {
        Some(answer) if how == "read" => read(answer?, 0).await,
        _ => Ok(String::new()),
    }
}

async fn slowly(first: u64, pieces: u64, nap: u64, url: &str) -> Result<String, ErrorCode> {
    let (mut mouth, body) = wit_stream::new();
    let said = Said {
        body: Some(body),
        ..Said::nothing()
    };
    let times = Times {
        first: Some(first),
        ..Times::default()
    };
    let (request, _sent) = request(url, &Method::Post, Fields::new(), said, &times)?;
    let mut talk = pin!(async {
        for _ in 0..pieces {
            mouth.write_all(vec![b'x'; 1024]).await;
            wait_for(nap * MILLISECOND).await;
        }
        drop(mouth);
    });
    let mut listen = pin!(client::send(request));
    let mut is_said = false;
    let answer = poll_fn(|context| {
        is_said = is_said || talk.as_mut().poll(context).is_ready();
        listen.as_mut().poll(context)
    });
    read(answer.await?, 0).await
}

fn long_error(len: u64) -> ErrorCode {
    ErrorCode::InternalError(Some("w".repeat(len as usize)))
}

/// A request that goes on. The words behind it were taken.
async fn words_behind(len: u64, url: &str) -> std::pin::Pin<Box<dyn Future<Output = ()>>> {
    let (mouth, body) = wit_stream::new();
    let (behind, trailers) = wit_future::new(|| Ok(None));
    let said = Said {
        body: Some(body),
        trailers,
    };
    let times = Times::default();
    let (request, sent) =
        request(url, &Method::Post, Fields::new(), said, &times).expect("a good address");
    let mut exchange = Box::pin(async move {
        let _answer = client::send(request).await;
        let _ = sent.await;
        drop(mouth);
    });
    let mut say = pin!(behind.write(Err(long_error(len))));
    poll_fn(|context| {
        let _ = exchange.as_mut().poll(context);
        say.as_mut().poll(context).map(drop)
    })
    .await;
    exchange
}

/// What is left of a request whose body was read, with a bad end.
async fn words_about(len: u64) -> Sent {
    let Said { body, trailers } = Said::nothing();
    let (request, sent) = Request::new(Fields::new(), body, trailers, None);
    let (verdict, told) = wit_future::new(|| Ok(()));
    let _body = Request::consume_body(request, told);
    let _ = verdict.write(Err(long_error(len))).await;
    sent
}
