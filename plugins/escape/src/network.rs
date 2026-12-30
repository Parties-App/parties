//! Tries to reach something, in both versions of WASI.

mod leaving;
mod newer;
mod older;
mod posts;
mod web;

use std::net::{TcpStream, UdpSocket};

use crate::bindings::wasi::sockets::types::{TcpSocket, UdpSocket as NewerUdpSocket};
use crate::told;

/// What is kept open between two messages.
#[derive(Default)]
pub struct Held {
    older: Vec<TcpStream>,
    older_udp: Vec<UdpSocket>,
    newer: Vec<TcpSocket>,
    newer_udp: Vec<NewerUdpSocket>,
    answers: Vec<web::Answer>,
    datagrams: Vec<newer::Sending>,
    posts: posts::Held,
    leaving: leaving::Held,
}

pub async fn reach(held: &mut Held, words: &[&str]) -> String {
    match words {
        ["let-go"] => {
            *held = Held::default();
            "ok".to_owned()
        }
        ["2", words @ ..] => older::reach(held, words),
        ["3", words @ ..] => newer::reach(held, words).await,
        ["get", url] => told(web::get(url, web::Times::default()).await),
        ["get-slowly", patience, nap, url] => {
            let times = web::Times {
                first: Some(crate::number(patience)),
                between: Some(crate::number(patience)),
                nap: crate::number(nap),
                ..web::Times::default()
            };
            told(web::get(url, times).await)
        }
        ["get-connected-in", patience, url] => {
            let times = web::Times {
                connecting: Some(crate::number(patience)),
                ..web::Times::default()
            };
            told(web::get(url, times).await)
        }
        ["post", words @ ..] => posts::post(&mut held.posts, words).await,
        ["leave", words @ ..] => leaving::leave(&mut held.leaving, words).await,
        ["tunnel", url] => told(web::tunnel(url).await),
        ["get-together", url, count] => {
            let count = crate::number(count);
            let failure = web::begin_together(url, count, &mut held.answers).await;
            let failure = failure.map(|error| crate::name(&error));
            let failure = failure.unwrap_or_else(|| "no failure".to_owned());
            format!("{} then {failure}", held.answers.len())
        }
        // How many answers begin, whose bodies nobody reads.
        ["get-many", url, count] => {
            for _ in 0..crate::number(count) {
                match web::begin(url).await {
                    Ok(answer) => held.answers.push(answer),
                    Err(error) => {
                        return format!("{} then {}", held.answers.len(), crate::name(&error));
                    }
                }
            }
            held.answers.len().to_string()
        }
        _ => format!("there is no way to {words:?}"),
    }
}

/// What was said, or how much of it when it is long.
fn shown(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) if text.len() <= 100 => text.to_owned(),
        _ => bytes.len().to_string(),
    }
}
