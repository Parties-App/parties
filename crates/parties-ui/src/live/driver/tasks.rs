//! The tasks a live core runs for as long as it lives.

use std::sync::Arc;

use lurq::core::effect::Effect as Watch;
use tokio::task::JoinHandle;

use super::follow::{follow, follow_kept, keep_rows};
use super::run::{Places, QueueEnds, run_effects};
use super::{
    Shared, follow_audio, follow_camera_cells, follow_encoders, follow_queries,
    keep_camera_preview, keep_chat, keep_diagnostics, keep_lookup, keep_page, keep_pictures,
    keep_previews, keep_stills, keep_streams, keep_thumbnails, keep_viewer, watch_camera_cells,
    watch_page_look,
};
use crate::view_model::ShellModel;

/// Hears from the window what it drew and how: which cells of the canvas have
/// room for a camera, and how the page of an activity is shown.
pub(in crate::live) fn watch_drawn(shared: &Arc<Shared>, model: &ShellModel) -> [Watch; 2] {
    [
        watch_camera_cells(shared, model),
        watch_page_look(shared, model),
    ]
}

/// Starts all of them on the runtime this is called in: the one that runs
/// the effects of `queues`, and those that follow the engine or a wish of
/// the window.
pub(in crate::live) fn start_tasks(
    shared: &Arc<Shared>,
    model: &ShellModel,
    queues: QueueEnds,
    places: &Places,
) -> Vec<JoinHandle<()>> {
    vec![
        tokio::spawn(run_effects(
            Arc::clone(shared),
            model.clone(),
            queues,
            places.clone(),
        )),
        tokio::spawn(follow(Arc::clone(shared), model.clone())),
        tokio::spawn(keep_rows(Arc::clone(shared), model.clone())),
        tokio::spawn(follow_audio(Arc::clone(shared), model.clone())),
        tokio::spawn(keep_chat(Arc::clone(shared), model.clone())),
        tokio::spawn(keep_streams(Arc::clone(shared), model.clone())),
        tokio::spawn(follow_camera_cells(Arc::clone(shared), model.clone())),
        tokio::spawn(keep_page(Arc::clone(shared), model.clone())),
        tokio::spawn(keep_stills(Arc::clone(shared))),
        tokio::spawn(keep_pictures(Arc::clone(shared), model.clone())),
        tokio::spawn(keep_thumbnails(Arc::clone(shared), model.clone())),
        tokio::spawn(keep_camera_preview(Arc::clone(shared), model.clone())),
        tokio::spawn(follow_encoders(Arc::clone(shared), model.clone())),
        tokio::spawn(keep_diagnostics(Arc::clone(shared), model.clone())),
        tokio::spawn(keep_previews(Arc::clone(shared))),
        tokio::spawn(keep_viewer(Arc::clone(shared), model.clone())),
        tokio::spawn(follow_queries(Arc::clone(shared), model.clone())),
        tokio::spawn(follow_kept(Arc::clone(shared), model.clone())),
        tokio::spawn(keep_lookup(Arc::clone(shared), model.clone())),
    ]
}
