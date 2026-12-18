//! The release name of a "Not sure" card, cut into the words that matched the want, the words
//! nothing could place, and the rest, so the card can colour them.

use std::collections::HashSet;

use nats_jobs::MediaWant;
use serde::Serialize;

use super::Detail;
use super::want::names;
use crate::services::want::scoring::MatchExplanation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SpanState {
    Matched,
    Unplaced,
    Plain,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Span {
    pub text: String,
    pub state: SpanState,
}

fn tokens(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

fn push(spans: &mut Vec<Span>, text: &str, state: SpanState) {
    match spans.last_mut() {
        Some(last) if last.state == state => last.text.push_str(text),
        _ => spans.push(Span {
            text: text.to_string(),
            state,
        }),
    }
}

/// Concatenating the spans' text gives back `name` exactly.
pub fn spans(name: &str, matched: &HashSet<String>, unplaced: &HashSet<String>) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut word = String::new();
    let flush = |word: &mut String, spans: &mut Vec<Span>| {
        if word.is_empty() {
            return;
        }
        let key = word.to_lowercase();
        let state = if unplaced.contains(&key) {
            SpanState::Unplaced
        } else if matched.contains(&key) {
            SpanState::Matched
        } else {
            SpanState::Plain
        };
        push(spans, word, state);
        word.clear();
    };
    for c in name.chars() {
        if c.is_alphanumeric() {
            word.push(c);
        } else {
            flush(&mut word, &mut spans);
            push(&mut spans, &c.to_string(), SpanState::Plain);
        }
    }
    flush(&mut word, &mut spans);
    spans
}

fn explained(
    explanation: Option<&MatchExplanation>,
    matched: &mut HashSet<String>,
) -> HashSet<String> {
    let Some(ex) = explanation else {
        return HashSet::new();
    };
    for m in &ex.matched {
        matched.extend(tokens(&m.value));
        if let Some(alias) = &m.alias {
            matched.extend(tokens(alias));
        }
    }
    ex.unexplained
        .iter()
        .flat_map(|u| tokens(u).collect::<Vec<_>>())
        .collect()
}

/// Spans for the grabbed release of a doubtful item, or the closest release of a missed one.
pub fn for_item(detail: &Detail, want: Option<&MediaWant>) -> Vec<Span> {
    let mut matched: HashSet<String> = want
        .map(names)
        .unwrap_or_default()
        .iter()
        .flat_map(|n| tokens(n).collect::<Vec<_>>())
        .collect();
    if let Some(grab) = &detail.grab {
        let mut unplaced = explained(grab.explanation.as_ref(), &mut matched);
        unplaced.extend(
            grab.unexplained
                .iter()
                .flat_map(|u| tokens(u).collect::<Vec<_>>()),
        );
        return spans(&grab.title, &matched, &unplaced);
    }
    let Some(best) = detail.candidates.first() else {
        return Vec::new();
    };
    let unplaced = explained(best.explanation.as_ref(), &mut matched);
    spans(&best.sighting.title, &matched, &unplaced)
}
