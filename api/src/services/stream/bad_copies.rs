use std::collections::HashMap;

use nats_jobs::types::StreamOption;

use super::copies::{release_name, same_post};

/// What a bad report says about other listings of the same release: indexers list it under
/// keys of their own, and drifting audio or a picture with burned-in subtitles is in all of
/// them.
#[derive(Default)]
pub struct BadCopies(HashMap<String, Vec<i64>>);

impl BadCopies {
    pub fn add(&mut self, option: &StreamOption) {
        if let Some(name) = release_name(&option.release_title) {
            self.0.entry(name).or_default().push(option.size);
        }
    }

    pub fn include(&self, option: &StreamOption) -> bool {
        if self.0.is_empty() {
            return false;
        }
        release_name(&option.release_title)
            .and_then(|name| self.0.get(&name))
            .is_some_and(|sizes| sizes.iter().any(|size| same_post(*size, option.size)))
    }
}
