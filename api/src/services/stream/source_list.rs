//! Which places a stream search asks, in what order, and when each is worth asking.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use tracing::warn;
use uuid::Uuid;

use super::indexer_search::is_usenet_source;
use crate::indexers::IndexerResolver;
use crate::repositories::watch::{self, IndexerSourceRow};
use crate::repositories::{Result, app_settings};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum Source {
    Index,
    Torrentio,
    Zilean,
    Eztv,
    /// Every usenet indexer: they are searched at once, and their own order picks the grab.
    Usenet,
    Site(Uuid),
}

const SITE: &str = "site:";

impl From<Source> for String {
    fn from(source: Source) -> Self {
        match source {
            Source::Index => "index".to_string(),
            Source::Torrentio => "torrentio".to_string(),
            Source::Zilean => "zilean".to_string(),
            Source::Eztv => "eztv".to_string(),
            Source::Usenet => "usenet".to_string(),
            Source::Site(id) => format!("{SITE}{id}"),
        }
    }
}

impl TryFrom<String> for Source {
    type Error = String;

    fn try_from(key: String) -> std::result::Result<Self, String> {
        match key.as_str() {
            "index" => Ok(Self::Index),
            "torrentio" => Ok(Self::Torrentio),
            "zilean" => Ok(Self::Zilean),
            "eztv" => Ok(Self::Eztv),
            "usenet" => Ok(Self::Usenet),
            _ => key
                .strip_prefix(SITE)
                .and_then(|id| id.parse().ok())
                .map(Self::Site)
                .ok_or_else(|| format!("Not a stream source: {key}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    Always,
    /// Only if the rows above found nothing that plays.
    IfNothing,
    /// Together with the row above, whenever that one is asked.
    WithAbove,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub source: Source,
    pub on: bool,
    pub when: When,
}

impl Row {
    fn new(source: Source, when: When) -> Self {
        Self {
            source,
            on: true,
            when,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Listed {
    #[serde(flatten)]
    pub row: Row,
    pub name: String,
    /// A site turned off as an indexer keeps its place, but isn't asked.
    pub available: bool,
}

/// Sources asked at the same time.
#[derive(Debug, PartialEq, Eq)]
pub struct Step {
    pub only_if_nothing: bool,
    pub sources: Vec<Source>,
}

impl Step {
    pub fn has_sites(&self) -> bool {
        self.sources.iter().any(|s| matches!(s, Source::Site(_)))
    }
}

/// Usenet goes last, so that what it finds has no say in whether torrent sites are asked.
fn default_rows(sites: &[Uuid]) -> Vec<Row> {
    let mut rows = vec![
        Row::new(Source::Index, When::Always),
        Row::new(Source::Torrentio, When::Always),
        Row::new(Source::Zilean, When::IfNothing),
        Row::new(Source::Eztv, When::WithAbove),
    ];
    for (nth, site) in sites.iter().enumerate() {
        let when = if nth == 0 {
            When::IfNothing
        } else {
            When::WithAbove
        };
        rows.push(Row::new(Source::Site(*site), when));
    }
    rows.push(Row::new(Source::Usenet, When::Always));
    rows
}

/// What a row does once "with the one above" is followed up the list.
fn effective(rows: &[Row], at: usize) -> When {
    rows[..=at]
        .iter()
        .rev()
        .map(|row| row.when)
        .find(|when| *when != When::WithAbove)
        .unwrap_or(When::IfNothing)
}

/// The saved list brought up to date: without removed sites, and with new ones beside the
/// other sites, asked only if nothing else is found.
fn reconcile(saved: Vec<Row>, sites: &[Uuid]) -> Vec<Row> {
    let defaults = default_rows(sites);
    if saved.is_empty() {
        return defaults;
    }
    let known: HashSet<Source> = defaults.iter().map(|row| row.source).collect();
    let mut rows: Vec<Row> = Vec::new();
    let mut orphaned = None;
    for mut row in saved {
        if !known.contains(&row.source) {
            if row.when != When::WithAbove {
                orphaned = Some(row.when);
            }
            continue;
        }
        if rows.iter().any(|r| r.source == row.source) {
            continue;
        }
        if let Some(when) = orphaned.take()
            && row.when == When::WithAbove
        {
            row.when = when;
        }
        rows.push(row);
    }
    for missing in defaults {
        if rows.iter().any(|r| r.source == missing.source) {
            continue;
        }
        if !matches!(missing.source, Source::Site(_)) {
            rows.push(missing);
            continue;
        }
        let last_site = rows
            .iter()
            .rposition(|r| matches!(r.source, Source::Site(_)));
        let (at, when) = match last_site {
            Some(at) if effective(&rows, at) == When::IfNothing => (at + 1, When::WithAbove),
            Some(at) => (at + 1, When::IfNothing),
            None => {
                let before_usenet = rows.last().is_some_and(|r| r.source == Source::Usenet);
                (rows.len() - usize::from(before_usenet), When::IfNothing)
            }
        };
        // Whatever was asked with the row this lands behind still is.
        if let Some(next) = rows.get(at)
            && next.when == When::WithAbove
        {
            let kept = effective(&rows, at);
            rows[at].when = kept;
        }
        rows.insert(at, Row::new(missing.source, when));
    }
    rows
}

/// A row that is off hands its place to the next one asked with it.
pub fn steps(rows: &[Row], asked: impl Fn(&Row) -> bool) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let mut handed_down = None;
    for row in rows {
        let when = match row.when {
            When::WithAbove => handed_down.unwrap_or(When::WithAbove),
            when => when,
        };
        if !asked(row) {
            if when != When::WithAbove {
                handed_down = Some(when);
            }
            continue;
        }
        handed_down = None;
        let joins = match when {
            When::WithAbove => true,
            When::Always => steps.last().is_some_and(|step| !step.only_if_nothing),
            When::IfNothing => false,
        };
        match steps.last_mut() {
            Some(step) if joins => step.sources.push(row.source),
            _ => steps.push(Step {
                only_if_nothing: when != When::Always,
                sources: vec![row.source],
            }),
        }
    }
    steps
}

fn is_site(indexers: &dyn IndexerResolver, source: &IndexerSourceRow) -> bool {
    !is_usenet_source(source)
        && indexers
            .get(&source.handler_type)
            .is_some_and(|handler| handler.capabilities().supports_search)
}

pub async fn load(pool: &PgPool, indexers: &dyn IndexerResolver) -> Result<Vec<Listed>> {
    // Streams go on with the default list rather than stop over one that can't be read.
    let saved = app_settings::get(pool, app_settings::keys::STREAM_SOURCES)
        .await?
        .map(serde_json::from_value)
        .transpose()
        .inspect_err(|error| warn!(%error, "The saved list of stream sources is unreadable"))
        .ok()
        .flatten()
        .unwrap_or_default();
    listed(pool, indexers, saved).await
}

pub async fn save(
    pool: &PgPool,
    indexers: &dyn IndexerResolver,
    rows: Vec<Row>,
) -> Result<Vec<Listed>> {
    let listed = listed(pool, indexers, rows).await?;
    let rows: Vec<&Row> = listed.iter().map(|l| &l.row).collect();
    app_settings::set_as(pool, app_settings::keys::STREAM_SOURCES, &rows).await?;
    Ok(listed)
}

async fn listed(
    pool: &PgPool,
    indexers: &dyn IndexerResolver,
    saved: Vec<Row>,
) -> Result<Vec<Listed>> {
    let mut sites = watch::list_indexer_sources(pool).await?;
    sites.retain(|source| is_site(indexers, source));
    sites.sort_by_key(|source| std::cmp::Reverse(source.priority));
    let ids: Vec<Uuid> = sites.iter().map(|source| source.id).collect();
    let by_id: HashMap<Uuid, &IndexerSourceRow> = sites.iter().map(|s| (s.id, s)).collect();
    Ok(reconcile(saved, &ids)
        .into_iter()
        .map(|row| {
            let (name, available) = match row.source {
                Source::Index => ("Kobload's index", true),
                Source::Torrentio => ("Torrentio", true),
                Source::Zilean => ("Zilean", true),
                Source::Eztv => ("EZTV", true),
                Source::Usenet => ("Usenet indexers", true),
                Source::Site(id) => by_id
                    .get(&id)
                    .map_or(("", false), |s| (s.name.as_str(), s.enabled)),
            };
            Listed {
                row,
                name: name.to_string(),
                available,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use Source::{Eztv, Index, Site, Torrentio, Usenet, Zilean};
    use When::{Always, IfNothing, WithAbove};

    const A: Source = Site(Uuid::from_u128(1));
    const B: Source = Site(Uuid::from_u128(2));
    const C: Source = Site(Uuid::from_u128(3));

    fn ids(sources: &[Source]) -> Vec<Uuid> {
        let id = |s: &Source| match s {
            Site(id) => *id,
            _ => unreachable!(),
        };
        sources.iter().map(id).collect()
    }

    fn rows(list: &[(Source, When)]) -> Vec<Row> {
        list.iter().map(|(s, w)| Row::new(*s, *w)).collect()
    }

    fn planned(rows: &[Row], off: &[Source]) -> Vec<(bool, Vec<Source>)> {
        steps(rows, |row| !off.contains(&row.source))
            .into_iter()
            .map(|step| (step.only_if_nothing, step.sources))
            .collect()
    }

    #[test]
    fn rows_become_steps() {
        let default = default_rows(&ids(&[A, B]));
        type Case<'a> = (&'a str, &'a [Row], &'a [Source], Vec<(bool, Vec<Source>)>);
        let always_with = rows(&[(A, Always), (B, WithAbove), (Index, Always)]);
        let first_joins = rows(&[(A, WithAbove), (B, WithAbove)]);
        let cases: Vec<Case> = vec![
            (
                "the default",
                &default,
                &[],
                vec![
                    (false, vec![Index, Torrentio]),
                    (true, vec![Zilean, Eztv]),
                    (true, vec![A, B]),
                    (false, vec![Usenet]),
                ],
            ),
            (
                "an off leader hands its place down",
                &default,
                &[Zilean, A],
                vec![
                    (false, vec![Index, Torrentio]),
                    (true, vec![Eztv]),
                    (true, vec![B]),
                    (false, vec![Usenet]),
                ],
            ),
            (
                "a whole step off leaves the next as it was",
                &default,
                &[Index, Torrentio, Zilean, Eztv],
                vec![(true, vec![A, B]), (false, vec![Usenet])],
            ),
            (
                "neighbours that are always asked share a step",
                &always_with,
                &[],
                vec![(false, vec![A, B, Index])],
            ),
            (
                "nothing above to join",
                &first_joins,
                &[],
                vec![(true, vec![A, B])],
            ),
        ];
        for (name, rows, off, expected) in cases {
            assert_eq!(planned(rows, off), expected, "{name}");
        }
    }

    #[test]
    fn a_saved_list_follows_the_indexers() {
        let builtin = [
            (Index, Always),
            (Torrentio, Always),
            (Zilean, IfNothing),
            (Eztv, WithAbove),
        ];
        let with = |rest: &[(Source, When)]| rows(&[&builtin[..], rest].concat());
        let cases = [
            (
                "a removed leader hands its place down",
                with(&[(A, IfNothing), (B, WithAbove), (Usenet, Always)]),
                vec![B],
                with(&[(B, IfNothing), (Usenet, Always)]),
            ),
            (
                "a new site joins the sites asked last",
                with(&[(A, IfNothing), (Usenet, Always)]),
                vec![A, B],
                with(&[(A, IfNothing), (B, WithAbove), (Usenet, Always)]),
            ),
            (
                "a new site is not always asked because its neighbour is",
                with(&[(A, Always), (Usenet, WithAbove)]),
                vec![A, B, C],
                with(&[
                    (A, Always),
                    (B, IfNothing),
                    (C, WithAbove),
                    (Usenet, Always),
                ]),
            ),
            (
                "the first site goes ahead of usenet",
                with(&[(Usenet, Always)]),
                vec![A],
                with(&[(A, IfNothing), (Usenet, Always)]),
            ),
        ];
        for (name, saved, sites, expected) in cases {
            assert_eq!(reconcile(saved, &ids(&sites)), expected, "{name}");
        }
    }
}
