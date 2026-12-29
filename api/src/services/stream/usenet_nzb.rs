use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use reqwest::StatusCode;

use super::usenet_failure::indexer_refused;
use crate::payload_fetch::{PayloadError, PayloadGet};
use crate::redirect_guard::Origin;
use crate::vpn::payload_clients;

/// Season-pack NZBs run to tens of MB; anything past this is not an NZB worth importing.
pub const MAX_NZB_BYTES: usize = 128 << 20;
const NZB_ROOT_WINDOW: usize = 4096;

#[derive(Debug, Clone)]
pub enum FetchError {
    Unreachable(String),
    Refused(StatusCode),
    /// The indexer wants fewer requests, whichever release they are for.
    Paused,
    TooLarge,
}

impl FetchError {
    pub fn message(&self) -> String {
        match self {
            Self::Unreachable(e) => format!("Could not fetch the NZB from the indexer: {e}"),
            Self::Refused(status) => indexer_refused(*status),
            Self::Paused => indexer_refused(StatusCode::TOO_MANY_REQUESTS),
            Self::TooLarge => format!(
                "Usenet release is not cached: its NZB is over {} MB",
                MAX_NZB_BYTES >> 20
            ),
        }
    }

    /// An answer about the release stays the answer for a while. Trouble reaching the indexer
    /// does not, and a rate limit is kept by its pause.
    pub fn remembered(&self) -> bool {
        !matches!(self, Self::Unreachable(_) | Self::Paused)
    }

    /// Whether the answer is about this release. Auth failures, rate limits and outages
    /// would otherwise demote every release the indexer is asked for.
    pub fn condemns_release(&self) -> bool {
        match self {
            Self::Refused(status) => matches!(status.as_u16(), 404 | 410),
            Self::TooLarge => true,
            Self::Unreachable(_) | Self::Paused => false,
        }
    }
}

// Indexers report API limits as an XML error with a 200, which the engine can only call an
// invalid NZB.
pub fn is_nzb_document(body: &[u8]) -> bool {
    body[..body.len().min(NZB_ROOT_WINDOW)]
        .to_ascii_lowercase()
        .windows(4)
        .any(|w| w == b"<nzb")
}

/// The URL carries the indexer's API key, so neither it nor reqwest's error (which quotes
/// it) is ever reported.
pub async fn fetch(download_url: &str, origin: Origin) -> Result<Vec<u8>, FetchError> {
    let unreachable = |e: reqwest::Error| FetchError::Unreachable(e.without_url().to_string());
    let mut resp = payload_clients()
        .get(PayloadGet {
            url: download_url,
            origin,
            ..Default::default()
        })
        .await
        .map_err(|e| match e {
            PayloadError::Request(e) => unreachable(e),
            PayloadError::Paused(_) => FetchError::Paused,
            refused @ PayloadError::Refused(_) => FetchError::Unreachable(refused.to_string()),
        })?;
    let status = resp.status();
    if !status.is_success() {
        return Err(FetchError::Refused(status));
    }
    if resp
        .content_length()
        .is_some_and(|len| len > MAX_NZB_BYTES as u64)
    {
        return Err(FetchError::TooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(unreachable)? {
        if body.len() + chunk.len() > MAX_NZB_BYTES {
            return Err(FetchError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    if is_limit_reply(&body) {
        return Err(FetchError::Refused(StatusCode::TOO_MANY_REQUESTS));
    }
    Ok(body)
}

// The published newznab error table has no limit codes; 500 and 501 are what indexers send in
// practice, and Sonarr matches the description instead, so both are read.
fn is_limit_reply(body: &[u8]) -> bool {
    let head = &body[..body.len().min(NZB_ROOT_WINDOW)];
    let head = head.strip_prefix(b"\xef\xbb\xbf").unwrap_or(head);
    let mut reader = Reader::from_reader(head);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(root) | Event::Empty(root)) => {
                return root.name().as_ref().eq_ignore_ascii_case("error") && error_is_limit(&root);
            }
            Ok(Event::Eof) | Err(_) => return false,
            Ok(_) => buf.clear(),
        }
    }
}

fn error_is_limit(error: &BytesStart<'_>) -> bool {
    error.attributes().flatten().any(|attr| {
        let value = attr.value.to_ascii_lowercase();
        match attr.key.as_ref() {
            "code" => matches!(value.trim(), "429" | "500" | "501"),
            "description" => value.contains("limit"),
            _ => false,
        }
    })
}
