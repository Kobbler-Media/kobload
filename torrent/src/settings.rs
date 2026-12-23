use std::path::PathBuf;

use torrent_proto::{SecretError, check_secrets};

const DEFAULT_PORT: u16 = 7091;
const DEFAULT_DATA_DIR: &str = "/data";
const DEFAULT_DOWNLOAD_DIR: &str = "/downloads";
const DEFAULT_FREE_SPACE_FLOOR_GB: u64 = 20;

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("{0} is not set")]
    Missing(&'static str),
    #[error("{name} is not valid: {value}")]
    Invalid { name: &'static str, value: String },
    #[error(transparent)]
    Weak(#[from] SecretError),
}

pub struct Settings {
    pub port: u16,
    pub data_dir: PathBuf,
    /// kobload-api reads finished downloads by the path the engine reports, so both must mount
    /// it at the same absolute path.
    pub download_dir: PathBuf,
    pub free_space_floor: u64,
    pub kobload_url: String,
    pub control_key: String,
    pub stream_secret: String,
}

impl Settings {
    pub fn from_env() -> Result<Self, SettingsError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, SettingsError> {
        let get = |name| lookup(name).filter(|v| !v.trim().is_empty());
        let required = |name| get(name).ok_or(SettingsError::Missing(name));
        let number = |name, default: u64| {
            get(name).map_or(Ok(default), |value| {
                value
                    .trim()
                    .parse()
                    .map_err(|_| SettingsError::Invalid { name, value })
            })
        };
        let port = number("TORRENT_PORT", DEFAULT_PORT.into())?;
        let settings = Self {
            port: u16::try_from(port).map_err(|_| SettingsError::Invalid {
                name: "TORRENT_PORT",
                value: port.to_string(),
            })?,
            data_dir: get("TORRENT_DATA_DIR")
                .map_or_else(|| DEFAULT_DATA_DIR.into(), PathBuf::from),
            download_dir: get("TORRENT_DOWNLOAD_DIR")
                .map_or_else(|| DEFAULT_DOWNLOAD_DIR.into(), PathBuf::from),
            free_space_floor: number("TORRENT_FREE_SPACE_FLOOR_GB", DEFAULT_FREE_SPACE_FLOOR_GB)?
                .saturating_mul(1 << 30),
            kobload_url: required("KOBLOAD_URL")?,
            control_key: required("TORRENT_CONTROL_KEY")?,
            stream_secret: required("TORRENT_STREAM_SECRET")?,
        };
        if !settings.download_dir.is_absolute() {
            return Err(SettingsError::Invalid {
                name: "TORRENT_DOWNLOAD_DIR",
                value: settings.download_dir.display().to_string(),
            });
        }
        check_secrets(&[
            ("TORRENT_CONTROL_KEY", &settings.control_key),
            ("TORRENT_STREAM_SECRET", &settings.stream_secret),
        ])?;
        Ok(settings)
    }
}
