//! Which listings are one release: indexers list the same post under keys of their own.

use nats_jobs::types::{StreamGroup, StreamOption, StreamSourceType};

/// Indexers count a post's repair data differently, so one release is listed at sizes this
/// far apart.
const SIZE_TOLERANCE: f64 = 0.25;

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

pub fn similar(a: i64, b: i64) -> bool {
    let (small, large) = (a.min(b) as f64, a.max(b) as f64);
    small > 0.0 && small >= large * (1.0 - SIZE_TOLERANCE)
}

struct Lead {
    name: String,
    group: Option<StreamGroup>,
    size: i64,
    id: String,
}

/// Points each usenet option at the best-ranked listing of the same release in its section.
/// One a viewer reported stands alone, so the report can be seen and withdrawn.
pub fn mark(options: &mut [StreamOption]) {
    let mut leads: Vec<Lead> = Vec::new();
    for option in options
        .iter_mut()
        .filter(|o| o.source_type == StreamSourceType::Usenet && !o.reported_bad)
    {
        let Some(name) = release_name(&option.release_title) else {
            continue;
        };
        let lead = leads.iter().find(|lead| {
            lead.name == name && lead.group == option.group && similar(lead.size, option.size)
        });
        match lead {
            Some(lead) => option.copy_of = Some(lead.id.clone()),
            None => leads.push(Lead {
                name,
                group: option.group,
                size: option.size,
                id: option.id.clone(),
            }),
        }
    }
}
