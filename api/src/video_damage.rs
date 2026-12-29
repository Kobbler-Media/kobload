//! A 24 fps show captured at 30 fps can lose a frame in every four before it is encoded. It then
//! stutters in every player, and no release name says so.

use std::path::PathBuf;

use kob_ffmpeg::dropped_frames::detect_dropped_frames;
use kob_ffmpeg::progress::RunContext;
use tokio_util::sync::CancellationToken;

/// Why this video is not worth importing. One that cannot be read is not turned away for it.
pub async fn dropped_frames(path: &str, cancel: &CancellationToken) -> Option<String> {
    let input = PathBuf::from(path);
    let run = RunContext::cancellable(cancel.clone());
    let found = tokio::task::spawn_blocking(move || detect_dropped_frames(&input, Some(&run)))
        .await
        .inspect_err(|e| tracing::error!(path, error = %e, "Dropped frame check panicked"))
        .ok()?
        .inspect_err(|e| tracing::warn!(path, error = %e, "Could not check for dropped frames"))
        .ok()?;
    found.is_lossy().then(|| {
        format!(
            "Broken video: frames are missing in {:.0}% of the moving picture sampled",
            found.share() * 100.0
        )
    })
}
