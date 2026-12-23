//! How kobload reaches an engine that streams for it: the usenet one or the torrent one.

use std::time::Duration;

/// kobbler keeps a resolved URL this long before it resolves again.
pub const STREAM_TTL: Duration = Duration::from_secs(6 * 3600);

/// An engine and the variables that configure it: its URL as kobload reaches it, its URL as
/// players do, and the two secrets shared with it.
pub struct EngineVars {
    engine: &'static str,
    names: [&'static str; 4],
}

pub const USENET: EngineVars = EngineVars {
    engine: "usenet",
    names: [
        "USENET_ENGINE_URL",
        "USENET_STREAM_BASE_URL",
        "USENET_CONTROL_KEY",
        "USENET_STREAM_SECRET",
    ],
};

pub const TORRENT: EngineVars = EngineVars {
    engine: "torrent",
    names: [
        "TORRENT_ENGINE_URL",
        "TORRENT_STREAM_BASE_URL",
        "TORRENT_CONTROL_KEY",
        "TORRENT_STREAM_SECRET",
    ],
};

#[derive(Clone)]
pub struct EngineSettings {
    pub engine_url: String,
    pub stream_base_url: String,
    pub control_key: String,
    pub stream_secret: String,
}

impl std::fmt::Debug for EngineSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineSettings")
            .field("engine_url", &self.engine_url)
            .field("stream_base_url", &self.stream_base_url)
            .finish_non_exhaustive()
    }
}

impl EngineSettings {
    pub fn from_env(vars: &EngineVars) -> Result<Option<Self>, String> {
        Self::from_lookup(vars, |name| std::env::var(name).ok())
    }

    /// Unset means that engine is off; set partly, or with weak or shared secrets, kobload
    /// refuses to start rather than run with a guessable key.
    pub fn from_lookup(
        vars: &EngineVars,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> Result<Option<Self>, String> {
        let names = vars.names;
        let values = names.map(|name| {
            lookup(name)
                .map(|v| v.trim().trim_end_matches('/').to_string())
                .filter(|v| !v.is_empty())
        });
        let set: Vec<&str> = names
            .iter()
            .zip(&values)
            .filter(|(_, value)| value.is_some())
            .map(|(name, _)| *name)
            .collect();
        if set.is_empty() {
            return Ok(None);
        }
        let partly = format!(
            "The {} engine needs all of {} set, but only {} are",
            vars.engine,
            names.join(", "),
            set.join(", ")
        );
        let [
            Some(engine_url),
            Some(stream_base_url),
            Some(control_key),
            Some(stream_secret),
        ] = values
        else {
            return Err(partly);
        };
        usenet_proto::check_secrets(&[(names[2], &control_key), (names[3], &stream_secret)])
            .map_err(|e| e.to_string())?;
        Ok(Some(Self {
            engine_url,
            stream_base_url,
            control_key,
            stream_secret,
        }))
    }
}
