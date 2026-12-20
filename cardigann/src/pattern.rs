//! Regexes written in indexer definitions, compiled once: a filter runs for every row of every
//! search, and compiling costs far more than matching.

use std::collections::HashMap;
use std::sync::{LazyLock, PoisonError, RwLock};

use regex::Regex;

/// `None` marks a pattern that does not compile. Holds only what the loaded definitions say,
/// so it does not grow with use.
static COMPILED: LazyLock<RwLock<HashMap<String, Option<Regex>>>> = LazyLock::new(RwLock::default);

pub fn compiled(pattern: &str) -> Option<Regex> {
    let held = COMPILED
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(pattern)
        .cloned();
    held.unwrap_or_else(|| {
        let re = Regex::new(pattern).ok();
        COMPILED
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(pattern.to_string(), re.clone());
        re
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_answers_the_same_the_second_time() {
        for _ in 0..2 {
            assert!(compiled(r"^a(\d+)$").unwrap().is_match("a12"));
            assert!(compiled("(unclosed").is_none());
        }
    }
}
