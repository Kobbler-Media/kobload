//! Cardigann YAML indexer definition engine.
//!
//! Parses Prowlarr/Jackett-compatible YAML definitions and executes
//! search/RSS queries against indexers.

mod categories;
mod dates;
mod definition;
mod encoding;
mod engine;
mod extract;
mod filters;
mod html;
mod http;
mod json;
mod login;
mod pattern;
mod session;
mod solver;
mod template;
mod xml;

#[cfg(test)]
mod tests;

pub use definition::{Definition, SettingDef};
pub use engine::{CardigannEngine, CardigannResult, EngineError, SearchRequest, SearchType};
pub use login::LoginError;
pub use session::{Fetching, SiteSession};
pub use solver::Solver;

/// Parse a YAML definition string into a `Definition`.
pub fn load_definition(yaml: &str) -> Result<Definition, yaml_serde::Error> {
    let yaml = yaml.strip_prefix('\u{FEFF}').unwrap_or(yaml);
    yaml_serde::from_str(yaml)
}
