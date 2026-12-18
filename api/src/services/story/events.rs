//! The events the story needs that the pipeline didn't log before: which release was
//! picked and why, what the files turned out to be, and which copy an upgrade replaced.

use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::download_clients::ScannedFile;
use crate::helpers::log_event;
use crate::parsing::FileRole;
use crate::repositories::downloads::story as story_repo;

pub const PICKED: &str = "picked";
pub const FILES_CHECKED: &str = "files_checked";
pub const UPGRADE_REPLACED: &str = "upgrade_replaced";

pub struct Picked<'a> {
    pub release: &'a str,
    pub indexer: Option<&'a str>,
    pub match_score: Option<f64>,
    pub quality_score: Option<f64>,
    /// "want" (a watched want's search or feed), "manual", "review".
    pub by: &'a str,
    pub session_id: Option<Uuid>,
    pub rank: Option<i64>,
    pub of: Option<i64>,
}

pub async fn picked(pool: &PgPool, download_id: Uuid, pick: &Picked<'_>) {
    // A resubmission that dedups onto an existing download must not add a second pick.
    if story_repo::has_event(pool, download_id, PICKED)
        .await
        .unwrap_or(false)
    {
        return;
    }
    let score = super::types::score_100(pick.match_score, pick.quality_score);
    log_event(
        pool,
        download_id,
        PICKED,
        &format!("Picked {}", pick.release),
        Some(json!({
            "release": pick.release,
            "indexer": pick.indexer,
            "score": score,
            "by": pick.by,
            "rank": pick.rank,
            "of": pick.of,
            "session_id": pick.session_id,
        })),
    )
    .await;
}

pub fn file_kind(extension: &str) -> &'static str {
    match extension.to_ascii_lowercase().as_str() {
        "mkv" | "mp4" | "avi" | "m4v" | "ts" | "m2ts" | "mov" | "wmv" | "webm" | "mpg" => "video",
        "flac" | "mp3" | "m4a" | "m4b" | "aac" | "ogg" | "opus" | "wav" | "alac" => "audio",
        "srt" | "ass" | "ssa" | "sub" | "idx" | "vtt" | "sup" => "subtitle",
        "epub" | "mobi" | "azw3" | "azw" | "pdf" | "cbz" | "cbr" | "djvu" => "book",
        "jpg" | "jpeg" | "png" | "gif" | "webp" => "image",
        "nfo" | "sfv" | "txt" | "md5" | "par2" | "url" => "info",
        "rar" | "zip" | "7z" | "r00" => "archive",
        "exe" | "msi" | "bat" | "scr" | "lnk" => "program",
        _ => "other",
    }
}

fn left_out(role: Option<&FileRole>) -> bool {
    matches!(
        role,
        Some(
            FileRole::Sample
                | FileRole::Extras
                | FileRole::Trailer
                | FileRole::Metadata
                | FileRole::Proof
                | FileRole::Artwork
        )
    )
}

/// Records what a finished download contains, once its files are classified.
pub async fn files_checked(pool: &PgPool, download_id: Uuid, files: &[ScannedFile]) {
    let mut kinds = serde_json::Map::new();
    for f in files {
        let kind = file_kind(&f.extension);
        let n = kinds.get(kind).and_then(|v| v.as_u64()).unwrap_or(0) + 1;
        kinds.insert(kind.to_string(), json!(n));
    }
    let skipped: Vec<&str> = files
        .iter()
        .filter(|f| left_out(f.classification.as_ref().map(|c| &c.role)))
        .map(|f| f.relative_path.as_str())
        .collect();
    let main = files
        .iter()
        .filter(|f| !left_out(f.classification.as_ref().map(|c| &c.role)))
        .max_by_key(|f| f.size);
    let metadata = main.and_then(|f| f.file_metadata.as_ref());
    let height = metadata.and_then(|m| m.video.as_ref()).map(|v| v.height);
    let languages: Vec<String> = metadata
        .map(|m| {
            let mut langs: Vec<String> =
                m.audio.iter().filter_map(|a| a.language.clone()).collect();
            langs.dedup();
            langs
        })
        .unwrap_or_default();
    log_event(
        pool,
        download_id,
        FILES_CHECKED,
        &format!("Checked {} files", files.len()),
        Some(json!({
            "files": files.len(),
            "kinds": kinds,
            "skipped": skipped,
            "main": main.map(|f| f.relative_path.as_str()),
            "duration_seconds": metadata.and_then(|m| m.duration_seconds),
            "height": height,
            "audio_languages": languages,
        })),
    )
    .await;
}

/// When an upgrade lands in Kobbler, both copies say which replaced which.
pub async fn upgrade_replaced(pool: &PgPool, download_id: Uuid) {
    let Ok(facts) = story_repo::facts(pool, &[download_id]).await else {
        return;
    };
    let Some(old) = facts.first().and_then(|f| f.upgrade_of) else {
        return;
    };
    log_event(
        pool,
        download_id,
        UPGRADE_REPLACED,
        "This copy replaced an older one in Kobbler",
        Some(json!({ "replaced": old })),
    )
    .await;
    log_event(
        pool,
        old,
        UPGRADE_REPLACED,
        "A better copy replaced this one in Kobbler",
        Some(json!({ "replaced_by": download_id })),
    )
    .await;
}
