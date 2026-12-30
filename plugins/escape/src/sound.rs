//! Plays into the room of an activity.

use std::future::Future;
use std::pin::pin;
use std::task::Poll;

use wit_bindgen::{StreamResult, StreamWriter};

use crate::bindings::parties::plugin::audio::{self, Layout, PlayError, Sound};
use crate::bindings::wasi::clocks::monotonic_clock::wait_for;
use crate::bindings::wit_stream;
use crate::{number, told};

const MILLISECOND: u64 = 1_000_000;

/// A sound that plays, and whoever has more of it.
pub struct Playing {
    sound: Sound,
    mouth: Option<StreamWriter<u8>>,
}

/// The sound that began last, and others that nobody writes to.
#[derive(Default)]
pub struct Held(Option<Playing>, Vec<Playing>);

fn play(activity: &str, layout: &str) -> Result<Playing, PlayError> {
    let layout = match layout {
        "mono" => Layout::Mono,
        _ => Layout::Stereo,
    };
    let (mouth, samples) = wit_stream::new();
    let sound = audio::play(number(activity), layout, samples)?;
    let mouth = Some(mouth);
    Ok(Playing { sound, mouth })
}

pub async fn play_with(held: &mut Held, words: &[&str]) -> String {
    match (words, &mut held.0) {
        (["play", activity, layout], _) => match play(activity, layout) {
            Ok(playing) => {
                let id = playing.sound.id();
                held.0 = Some(playing);
                format!("ok {id}")
            }
            Err(error) => told(Err::<u8, _>(error)),
        },
        // How often one can begin, when each is let go at once.
        (["play-many", activity, count], _) => {
            for done in 0..number(count) {
                if let Err(error) = play(activity, "mono") {
                    return format!("{done} then {}", crate::name(&error));
                }
            }
            (*count).to_owned()
        }
        (["keep", activity, layout], _) => {
            let playing = play(activity, layout);
            told(playing.map(|playing| {
                held.1.push(playing);
                ""
            }))
        }
        (["let-go"], _) => {
            held.1.clear();
            "ok".to_owned()
        }
        // Two frames, whose end nobody waits for.
        (["begin", activity], _) => {
            let mut playing = play(activity, "mono").expect("it plays");
            let mouth = playing.mouth.as_mut().expect("it is not closed");
            mouth.write_all(vec![1; 3840]).await;
            playing.mouth = None;
            held.0 = Some(playing);
            "ok".to_owned()
        }
        (["drop"], _) => {
            held.0 = None;
            "ok".to_owned()
        }
        (["position"], Some(playing)) => playing.sound.position().to_string(),
        (["pause"], Some(playing)) => {
            playing.sound.pause();
            "ok".to_owned()
        }
        (["resume"], Some(playing)) => {
            playing.sound.resume();
            "ok".to_owned()
        }
        (["close"], Some(playing)) => {
            playing.mouth = None;
            "ok".to_owned()
        }
        // How many of so many bytes are taken in so many milliseconds.
        (["write", count, patience], Some(playing)) => {
            let mouth = playing.mouth.as_mut().expect("it is not closed");
            write(mouth, number(count) as usize, number(patience)).await
        }
        _ => format!("no sound can {words:?}"),
    }
}

async fn write(mouth: &mut StreamWriter<u8>, count: usize, patience: u64) -> String {
    let mut written = 0;
    let mut time = pin!(wait_for(patience * MILLISECOND));
    while written < count {
        let mut part = pin!(mouth.write(vec![1; count - written]));
        let done = std::future::poll_fn(|context| {
            if let Poll::Ready((result, _)) = part.as_mut().poll(context) {
                return Poll::Ready(Some(result));
            }
            time.as_mut().poll(context).map(|()| None)
        });
        match done.await {
            Some(StreamResult::Complete(count)) => written += count,
            Some(_) => return format!("{written} then dropped"),
            None => {
                if let (StreamResult::Complete(count), _) = part.as_mut().cancel() {
                    written += count;
                }
                break;
            }
        }
    }
    written.to_string()
}
