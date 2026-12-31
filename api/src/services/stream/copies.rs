//! Which listings are one release: indexers list the same post under keys of their own.

use std::cmp::Reverse;
use std::collections::HashMap;

use nats_jobs::types::{StreamGroup, StreamOption, StreamSourceType};

/// Indexers count a post's repair data differently, so one post is listed at sizes this far
/// apart.
const SAME_POST: f64 = 0.25;
/// Another post of a release, or one an indexer saw only part of, can differ by more. Fakes
/// under its name are smaller still.
const SAME_RELEASE: f64 = 0.5;

/// A name without a group may be anyone's encode, so it identifies nothing.
pub fn release_name(title: &str) -> Option<String> {
    crate::quality::parse_quality(title).release_group?;
    let words: Vec<String> = title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    Some(words.join(" "))
}

fn within(tolerance: f64, a: i64, b: i64) -> bool {
    let (small, large) = (a.min(b) as f64, a.max(b) as f64);
    small > 0.0 && small >= large * (1.0 - tolerance)
}

pub fn same_post(a: i64, b: i64) -> bool {
    within(SAME_POST, a, b)
}

struct Release {
    name: String,
    group: Option<StreamGroup>,
    size: i64,
    listings: Vec<usize>,
}

/// The usenet options by release and section, each in rank order. One a viewer reported
/// stands alone, so the report can be seen and withdrawn.
fn releases(options: &[StreamOption]) -> Vec<Vec<usize>> {
    let mut found: Vec<Release> = Vec::new();
    for (at, option) in options
        .iter()
        .enumerate()
        .filter(|(_, o)| o.source_type == StreamSourceType::Usenet && !o.reported_bad)
    {
        let Some(name) = release_name(&option.release_title) else {
            continue;
        };
        let known = found.iter_mut().find(|r| {
            r.name == name && r.group == option.group && within(SAME_RELEASE, r.size, option.size)
        });
        match known {
            Some(release) => release.listings.push(at),
            None => found.push(Release {
                name,
                group: option.group,
                size: option.size,
                listings: vec![at],
            }),
        }
    }
    found.into_iter().map(|r| r.listings).collect()
}

/// Playing a listing costs its indexer a grab, unless we hold the NZB already. So copies of a
/// release trade places among themselves: held ones first, then by their indexer's priority.
pub fn order_by_indexer(options: &mut [StreamOption], priorities: &HashMap<String, i32>) {
    for places in releases(options) {
        let mut copies: Vec<StreamOption> = places.iter().map(|&at| options[at].clone()).collect();
        copies.sort_by_key(|copy| {
            let priority = copy
                .nzb_ref
                .as_ref()
                .and_then(|r| priorities.get(&r.indexer_id))
                .copied()
                .unwrap_or_default();
            (!copy.cached, copy.release_key.is_none(), Reverse(priority))
        });
        for (at, copy) in places.into_iter().zip(copies) {
            options[at] = copy;
        }
    }
}

/// Points each copy at the first listing of its release.
pub fn mark(options: &mut [StreamOption]) {
    for places in releases(options) {
        let first = options[places[0]].id.clone();
        for &at in &places[1..] {
            options[at].copy_of = Some(first.clone());
        }
    }
}
