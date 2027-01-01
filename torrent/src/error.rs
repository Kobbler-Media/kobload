use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use kob_torrent::swarm::{MagnetError, MetadataError, MetainfoError, SwarmError};
use serde_json::json;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the VPN is not connected: {0}")]
    VpnDown(String),
    #[error("unknown torrent")]
    Unknown,
    #[error("the torrent has no such file")]
    UnknownFile,
    #[error("not an info hash")]
    InfoHash,
    #[error("the torrent is not the one asked for")]
    Mismatch,
    #[error("only torrents from a private site can skip the VPN")]
    PublicDirect,
    #[error("the category must be one folder name")]
    Category,
    #[error("the .torrent is not valid base64")]
    Encoding,
    #[error("not enough free disk space")]
    NoSpace,
    #[error("no data arrived in time")]
    Stalled,
    #[error("not allowed")]
    Token,
    #[error(transparent)]
    Magnet(#[from] MagnetError),
    #[error(transparent)]
    Metadata(#[from] MetadataError),
    #[error(transparent)]
    Metainfo(#[from] MetainfoError),
    #[error(transparent)]
    Swarm(#[from] SwarmError),
    #[error("network: {0}")]
    Network(#[from] kob_torrent::net::NetError),
    #[error("disk: {0}")]
    Io(#[from] std::io::Error),
    #[error("reply: {0}")]
    Reply(#[from] axum::http::Error),
}

impl Error {
    const fn code(&self) -> (StatusCode, &'static str) {
        use StatusCode as S;
        match self {
            Self::VpnDown(_) => (S::SERVICE_UNAVAILABLE, "vpn_down"),
            Self::Unknown => (S::NOT_FOUND, "unknown_torrent"),
            Self::UnknownFile | Self::Swarm(SwarmError::UnknownFile) => {
                (S::NOT_FOUND, "unknown_file")
            }
            Self::InfoHash | Self::Magnet(_) => (S::BAD_REQUEST, "invalid_magnet"),
            Self::PublicDirect => (S::BAD_REQUEST, "public_direct"),
            Self::Category => (S::BAD_REQUEST, "invalid_category"),
            Self::Encoding => (S::BAD_REQUEST, "invalid_base64"),
            Self::Mismatch => (S::UNPROCESSABLE_ENTITY, "mismatch"),
            Self::NoSpace => (S::INSUFFICIENT_STORAGE, "no_space"),
            Self::Stalled => (S::GATEWAY_TIMEOUT, "stalled"),
            Self::Token => (S::FORBIDDEN, "forbidden"),
            Self::Metadata(MetadataError::NoPeers | MetadataError::Timeout) => {
                (S::GATEWAY_TIMEOUT, "no_peers")
            }
            Self::Metainfo(MetainfoError::Private)
            | Self::Metadata(MetadataError::Metainfo(MetainfoError::Private)) => {
                (S::UNPROCESSABLE_ENTITY, "private")
            }
            Self::Metainfo(_) | Self::Metadata(MetadataError::Metainfo(_)) => {
                (S::UNPROCESSABLE_ENTITY, "invalid_torrent")
            }
            Self::Swarm(_) | Self::Network(_) | Self::Io(_) | Self::Reply(_) => {
                (S::INTERNAL_SERVER_ERROR, "internal")
            }
        }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, code) = self.code();
        if status.is_server_error() {
            tracing::warn!(error = %self, code, "request failed");
        }
        (
            status,
            Json(json!({"error": code, "message": self.to_string()})),
        )
            .into_response()
    }
}
