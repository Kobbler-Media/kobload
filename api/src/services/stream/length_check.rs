//! Turns away a stream that plays a fraction of its listed length. Opening a file costs a
//! second or two, so only one that is small for what it claims to be is opened.

use std::io::Write;
use std::sync::LazyLock;
use std::time::Duration;

use dashmap::DashMap;
use futures::StreamExt;
use reqwest::header::RANGE;
use sqlx::PgPool;
use tracing::{debug, info, warn};
use uuid::Uuid;

use crate::quality::{parse_quality, parse_resolution};
use crate::repositories::app_settings;
use crate::video_length::Expected;

/// A Matroska file gives its length in here; an MP4 often does not.
const HEADER_BYTES: usize = 64 * 1024;
const HEADER_WAIT: Duration = Duration::from_secs(4);
const PROBE_WAIT: Duration = Duration::from_secs(12);
const REMEMBERED: usize = 1000;

type FileKey = (String, String, i64);
static LENGTHS: LazyLock<DashMap<FileKey, f64>> = LazyLock::new(DashMap::new);

#[derive(Debug, Clone)]
struct Awaited {
    release_key: String,
    release_title: Option<String>,
    expected: Expected,
}

type TorrentKey = (Uuid, String);
static AWAITED: LazyLock<DashMap<TorrentKey, Awaited>> = LazyLock::new(DashMap::new);

pub struct Served<'a> {
    pub release_key: &'a str,
    pub release_title: Option<&'a str>,
    pub url: &'a str,
    pub filename: &'a str,
    pub filesize: i64,
}

impl Served<'_> {
    fn height(&self) -> Option<i32> {
        [self.release_title, Some(self.filename)]
            .into_iter()
            .flatten()
            .find_map(|name| parse_resolution(&parse_quality(name).resolution?))
    }
}

/// Why this file is a fake, worded so kobbler's `classify` reads it as dead: keep
/// "not a video" in it. `None` lets it play, as does a length that cannot be read.
pub async fn refusal(
    pool: &PgPool,
    http: &reqwest::Client,
    expected: Expected,
    served: &Served<'_>,
) -> Option<String> {
    if !expected.worth_opening(served.filesize, served.height()) {
        return None;
    }
    let unlisted_minutes = app_settings::get_min_video_minutes(pool)
        .await
        .unwrap_or(app_settings::DEFAULT_MIN_VIDEO_MINUTES);
    let shortest = expected.shortest_seconds(unlisted_minutes)?;
    let seconds = length(http, served, shortest).await?;
    let why = expected.too_short(seconds, unlisted_minutes)?;
    info!(release_key = served.release_key, filename = served.filename, %why, "Refusing a fake stream");
    Some(format!("Fake release, not a video of this title: {why}"))
}

async fn length(http: &reqwest::Client, served: &Served<'_>, shortest: f64) -> Option<f64> {
    let key = (
        served.release_key.to_string(),
        served.filename.to_string(),
        served.filesize,
    );
    if let Some(known) = LENGTHS.get(&key) {
        return Some(*known);
    }
    // A header that gives no length has one guessed from the bytes at hand, which reads far
    // too short, so only a long enough answer is taken from it.
    let head = header(http, served.url).await?;
    let seconds = match probe_header(head).await {
        Some(s) if s >= shortest => s,
        _ => from_url(served.url).await?,
    };
    if LENGTHS.len() >= REMEMBERED {
        LENGTHS.clear();
    }
    LENGTHS.insert(key, seconds);
    Some(seconds)
}

async fn header(http: &reqwest::Client, url: &str) -> Option<Vec<u8>> {
    tokio::time::timeout(HEADER_WAIT, read_header(http, url))
        .await
        .ok()?
        .map_err(|e| debug!(error = %e.without_url(), "Stream header unreadable"))
        .ok()
}

async fn probe_header(head: Vec<u8>) -> Option<f64> {
    tokio::task::spawn_blocking(move || {
        let mut file = tempfile::NamedTempFile::new().ok()?;
        file.write_all(&head).ok()?;
        kob_ffmpeg::probe::probe(file.path())
            .ok()?
            .format
            .duration_seconds
    })
    .await
    .ok()?
}

async fn read_header(http: &reqwest::Client, url: &str) -> reqwest::Result<Vec<u8>> {
    let response = http
        .get(url)
        .header(RANGE, format!("bytes=0-{}", HEADER_BYTES - 1))
        .send()
        .await?
        .error_for_status()?;
    let mut head = Vec::with_capacity(HEADER_BYTES);
    let mut body = response.bytes_stream();
    while head.len() < HEADER_BYTES
        && let Some(chunk) = body.next().await
    {
        head.extend_from_slice(&chunk?);
    }
    head.truncate(HEADER_BYTES);
    Ok(head)
}

async fn from_url(url: &str) -> Option<f64> {
    let url = url.to_string();
    let probe = tokio::task::spawn_blocking(move || {
        kob_ffmpeg::probe::probe_url(&url)
            .ok()?
            .format
            .duration_seconds
    });
    match tokio::time::timeout(PROBE_WAIT, probe).await {
        Ok(read) => read.ok()?,
        Err(_) => {
            warn!("Gave up reading a stream's length; letting it play");
            None
        }
    }
}

/// The provider is still fetching this torrent, and the status poll that will hand out its
/// link knows nothing of the title.
pub fn awaiting(
    provider_id: Uuid,
    torrent_id: &str,
    release_key: &str,
    release_title: Option<&str>,
    expected: Expected,
) {
    if AWAITED.len() >= REMEMBERED {
        AWAITED.clear();
    }
    AWAITED.insert(
        (provider_id, torrent_id.to_string()),
        Awaited {
            release_key: release_key.to_string(),
            release_title: release_title.map(String::from),
            expected,
        },
    );
}

pub async fn refusal_of_awaited(
    pool: &PgPool,
    http: &reqwest::Client,
    provider_id: Uuid,
    torrent_id: &str,
    link: &crate::debrid::UnrestrictedLink,
) -> Option<String> {
    let awaited = AWAITED.get(&(provider_id, torrent_id.to_string()))?.clone();
    let served = Served {
        release_key: &awaited.release_key,
        release_title: awaited.release_title.as_deref(),
        url: &link.url,
        filename: &link.filename,
        filesize: link.filesize,
    };
    refusal(pool, http, awaited.expected, &served).await
}
