use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::IntoResponse;
use axum::routing::get;
use tokio::net::TcpListener;
use tower_http::services::ServeFile;

pub const SHORT: &str = "video_3min.mkv";
pub const FULL: &str = "video_45min.mkv";
/// Its length is past the first 64 KB, as in an MP4 not made for streaming.
pub const FULL_INDEX_LAST: &str = "video_45min_index_last.mp4";
/// A 24 fps pan captured at 30 fps, with every fourth frame lost on the way.
pub const LOST_FRAMES: &str = "video_lost_frames.mkv";
/// The same pan carried in 30 fps whole.
pub const PULLDOWN: &str = "video_pulldown.mkv";

pub fn fixture(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(file)
}

/// Serves the fixture videos with range support: `{url}/{file}`, and anything below it.
pub struct VideoHost {
    url: String,
    requests: Arc<AtomicUsize>,
}

async fn serve(
    State(requests): State<Arc<AtomicUsize>>,
    Path(params): Path<Vec<(String, String)>>,
    request: Request,
) -> impl IntoResponse {
    requests.fetch_add(1, Ordering::SeqCst);
    ServeFile::new(fixture(&params[0].1))
        .try_call(request)
        .await
        .unwrap()
}

impl VideoHost {
    pub async fn start() -> Self {
        let requests = Arc::new(AtomicUsize::new(0));
        let app = Router::new()
            .route("/{file}", get(serve))
            .route("/{file}/{*rest}", get(serve))
            .with_state(requests.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.ok() });
        Self { url, requests }
    }

    pub fn url(&self, file: &str) -> String {
        format!("{}/{file}", self.url)
    }

    pub fn requests(&self) -> usize {
        self.requests.load(Ordering::SeqCst)
    }
}
