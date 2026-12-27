//! What a turn asks for goes into the queues of the runner.

use std::sync::atomic::Ordering;

use super::super::effect::{Effect, Outcome};
use super::super::route::settle;
use super::{Core, Shared};

impl Shared {
    /// Queues the effects of a turn, in their order. When a queue is full the
    /// rest is not done, and the window says so.
    pub(super) fn ask(&self, core: &mut Core, effects: Vec<Effect>, now_ms: i64) {
        // What the user says to a key does not wait in the queue.
        let mut effects = self.keys.hear(effects).into_iter();
        while let Some(effect) = effects.next() {
            let sets_audio = effect.sets_audio();
            if sets_audio {
                // Counted before it is queued: the effect may run at once.
                self.audio_asked.fetch_add(1, Ordering::AcqRel);
            }
            // Owed from before it is queued: the runner may take it at
            // once.
            self.effects_owed.fetch_add(1, Ordering::AcqRel);
            if let Err(refused) = self.effects.try_send(effect) {
                self.effects_owed.fetch_sub(1, Ordering::AcqRel);
                if sets_audio {
                    self.audio_asked.fetch_sub(1, Ordering::AcqRel);
                }
                // The engine was not told whether somebody looks at the
                // saved parties: the next turn tells it. It must not go on
                // asking them because a queue was full.
                let unsent = core::iter::once(*refused).chain(effects);
                let unsent: Vec<Effect> = unsent.collect();
                if (unsent.iter()).any(|effect| matches!(effect, Effect::WatchParties(_))) {
                    core.watching = !core.watching;
                }
                core.view.not_asked(&unsent);
                // The queue is full, or the driver has stopped: the rest of
                // what the turn asked for is not done, and the window says
                // so.
                let more = settle(&mut core.view, &core.sources, Outcome::Busy, now_ms);
                debug_assert!(more.is_empty());
                break;
            }
        }
    }
}

/// Whole turns whose effects nobody runs: what they ask for stays in the queue.
#[cfg(test)]
mod tests {
    use core::time::Duration;
    use std::sync::Arc;

    use parties_core::{CameraPreviewState, Engine, HeadlessPlatform, PlatformServices};
    use parties_store::{MemoryKeystore, Store};
    use parties_transport::handshake::client::ClientInfo;

    use super::super::super::limits::CAMERA_OFF_AGAIN;
    use super::super::super::project::project;
    use super::super::super::source::{AudioData, ClientData, Sources};
    use super::super::super::view::{CameraPick, Owned, ViewState};
    use super::super::super::{LiveOptions, diagnostics};
    use super::super::run::{QueueEnds, effect_queues};
    use super::super::{Apply, Input, lock};
    use super::*;
    use crate::model::OwnPicture;
    use crate::view_model::ShellModel;

    struct Phone {
        shared: Arc<Shared>,
        model: ShellModel,
        queue: QueueEnds,
    }

    impl Phone {
        /// The user sees themselves in the camera menu, and the engine has no
        /// session: the room is lost.
        async fn whose_room_is_lost() -> Self {
            let about = ClientInfo {
                name: "parties-ui tests".to_owned(),
                version: "0".to_owned(),
                platform: "test".to_owned(),
            };
            let headless = HeadlessPlatform::new(Arc::new(MemoryKeystore::new()), about);
            let platform: Arc<dyn PlatformServices> = Arc::new(headless);
            let store = Store::open_in_memory().expect("a database in memory");
            let engine = Engine::new(Arc::clone(&platform), store).expect("inside a runtime");
            let keystore = Arc::clone(&platform);
            let client = engine
                .with_store(move |store| ClientData::load(store, keystore.keystore()))
                .await
                .expect("the engine runs")
                .expect("the database is readable");
            let sources = Sources {
                client,
                sessions: Vec::new(),
                microphone: None,
                on_the_way: None,
                audio: AudioData::of(&engine.audio().state(), 0.0),
                reach: std::collections::BTreeMap::new(),
                kept: engine.picture_cache().usage(),
                diagnostics: Arc::<diagnostics::DiagnosticsData>::default(),
                camera_preview: CameraPreviewState::Running,
                encoders: None,
            };
            let mut view = ViewState::new(true, "Mila");
            view.camera = Some(CameraPick::default());
            view.own_camera.phone = true;
            view.own_camera.picture = OwnPicture::Running;
            let first = project(&sources, &view, 0);
            let (effects, queue) = effect_queues();
            let options = LiveOptions::default();
            let seen = Owned::of(&first);
            let shared = Shared::new(engine, platform, options, view, sources, seen, effects);
            Self {
                shared: Arc::new(shared),
                model: ShellModel::with_handler(first, Arc::new(|_, _| {})),
                queue,
            }
        }

        fn turn(&self) {
            let input = Input::Refresh;
            self.shared.turn(&self.model, input, Apply::OnWindowThread);
        }

        fn asked(&mut self) -> Vec<Effect> {
            core::iter::from_fn(|| self.queue.usual.try_recv().ok()).collect()
        }
    }

    #[tokio::test]
    async fn the_turn_that_loses_the_room_turns_the_camera_off() {
        let mut phone = Phone::whose_room_is_lost().await;
        phone.turn();
        assert!(lock(&phone.shared.core).view.camera.is_none());
        assert!(phone.asked().contains(&Effect::StopCameraPreview));
        // Once, as long as the engine may still do it.
        phone.turn();
        assert!(!phone.asked().contains(&Effect::StopCameraPreview));
    }

    #[tokio::test]
    async fn a_camera_the_full_queue_left_on_goes_off_a_little_later() {
        let mut phone = Phone::whose_room_is_lost().await;
        while phone
            .shared
            .effects
            .try_send(Effect::RefreshDevices)
            .is_ok()
        {}
        phone.turn();
        assert!(!phone.asked().contains(&Effect::StopCameraPreview));
        // A turn is due for it: nothing else need happen.
        let next = phone.shared.next_expiry().expect("a turn is due");
        assert!(next <= CAMERA_OFF_AGAIN, "{next:?}");
        tokio::time::sleep(next + Duration::from_millis(20)).await;
        phone.turn();
        assert!(phone.asked().contains(&Effect::StopCameraPreview));
    }
}
