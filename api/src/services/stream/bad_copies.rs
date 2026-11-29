use std::collections::HashMap;

use nats_jobs::types::StreamOption;

/// Indexers count a post's repair data differently, so one release is listed at sizes this
/// far apart.
const SIZE_TOLERANCE: f64 = 0.25;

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
            .is_some_and(|sizes| sizes.iter().any(|size| similar(*size, option.size)))
    }
}

/// A name without a group may be anyone's encode, so it identifies nothing.
fn release_name(title: &str) -> Option<String> {
    crate::quality::parse_quality(title).release_group?;
    let words: Vec<String> = title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    Some(words.join(" "))
}

fn similar(a: i64, b: i64) -> bool {
    let (small, large) = (a.min(b) as f64, a.max(b) as f64);
    small > 0.0 && small >= large * (1.0 - SIZE_TOLERANCE)
}
