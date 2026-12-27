//! The start of a share: its source is opened and its pipeline started, on
//! the blocking pool.

use std::sync::Arc;

use parties_video::{SendConfig, SendPipeline, StartError, VideoSource};
use tokio::sync::Notify;

use super::Egress;
use crate::video::camera::RunningCamera;
use crate::video::preview::PreviewTee;
use crate::video::turning::{Turn, TurningCamera};
use crate::video::{PreviewSlot, ShareKind, ShareSource, VideoError, VideoHost};

/// A share that runs: what the start job made.
pub(crate) struct Running {
    pub(super) pipeline: SendPipeline,
    pub(super) preview: Arc<PreviewSlot>,
    /// How a camera is told to go over to another; none for a screen.
    pub(super) turn: Option<Arc<Turn>>,
}

/// What a start job needs.
pub(super) struct StartJob {
    pub(super) host: Arc<VideoHost>,
    pub(super) source: ShareSource,
    /// The camera of the preview before the share, if there was one.
    pub(super) camera: Option<RunningCamera>,
    pub(super) config: SendConfig,
    pub(super) egress: Egress,
    /// Told when the camera has turned, or could not.
    pub(super) wake: Arc<Notify>,
}

impl StartJob {
    /// Opens the source and starts the pipeline. Runs on the blocking
    /// pool: a capture may take seconds to open.
    pub(super) fn run(self) -> Result<Running, VideoError> {
        let request = self.config.source_request();
        // One that runs otherwise is let go of before it is opened again.
        let runs = self
            .camera
            .filter(|camera| camera.runs_as(&self.source, &request))
            .and_then(RunningCamera::take);
        let running = runs.is_some();
        let opened = match runs {
            Some(opened) => opened,
            None => self.host.sources.open(&self.source)?,
        };
        let (captured, turn) = match self.source.kind() {
            ShareKind::Screen => (opened.source, None),
            ShareKind::Camera => {
                let turn = Arc::new(Turn::new(self.wake));
                let camera = TurningCamera::new(
                    Arc::clone(&self.host),
                    self.source.clone(),
                    opened.source,
                    running.then_some(request),
                    Arc::clone(&turn),
                );
                (Box::new(camera) as Box<dyn VideoSource>, Some(turn))
            }
        };
        let (source, preview) = PreviewTee::new(captured, opened.preview);
        let config = SendConfig {
            // A camera, whose pictures are in memory, is encoded on a
            // device like a screen's, or no hardware encoder takes it.
            device: self.host.share_device(&self.source, opened.device),
            scaler: opened.scaler,
            ..self.config
        };
        let pipeline = SendPipeline::start(
            config,
            Box::new(source),
            self.host.codecs.clone(),
            Box::new(self.egress),
        )
        .map_err(|error| match error {
            StartError::Source(error) => VideoError::Source(error),
            StartError::Thread(error) => VideoError::Pipeline(error.to_string()),
        })?;
        Ok(Running {
            pipeline,
            preview,
            turn,
        })
    }
}
