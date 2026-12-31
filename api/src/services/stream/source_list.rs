//! Which places a stream search asks, and when each is worth asking.

use std::collections::HashMap;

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

impl Source {
    pub fn is_site(&self) -> bool {
        matches!(self, Self::Site(_))
    }
}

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

/// Sources by when they are asked: the first group always, each later one only if the groups
/// before it found no torrent that plays. One in no group is off.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Groups {
    pub groups: Vec<Vec<Source>>,
    #[serde(default)]
    pub off: Vec<Source>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Idle {
    /// Turned off as an indexer. It keeps its place.
    Disabled,
    /// Its own Streaming setting is Never, so it can't be put in a group.
    NotForStreams,
}

#[derive(Debug, Serialize)]
pub struct Listed {
    pub source: Source,
    pub name: String,
    /// Why it isn't asked, wherever it is listed.
    pub idle: Option<Idle>,
}

#[derive(Debug, Serialize)]
pub struct ListedGroups {
    pub groups: Vec<Vec<Listed>>,
    pub off: Vec<Listed>,
}

const LOOKUPS: [Source; 4] = [
    Source::Index,
    Source::Torrentio,
    Source::Zilean,
    Source::Eztv,
];

impl Groups {
    fn standard(sites: &[Uuid]) -> Self {
        let mut groups = vec![
            vec![Source::Index, Source::Torrentio, Source::Usenet],
            vec![Source::Zilean, Source::Eztv],
        ];
        if !sites.is_empty() {
            groups.push(sites.iter().copied().map(Source::Site).collect());
        }
        Self {
            groups,
            off: Vec::new(),
        }
    }

    /// The saved groups brought up to date: without sites that are gone, and with new ones
    /// beside the other sites asked only if nothing else is found.
    fn reconciled(self, sites: &[Uuid]) -> Self {
        if self == Self::default() {
            return Self::standard(sites);
        }
        let mut unplaced: Vec<Source> = LOOKUPS
            .into_iter()
            .chain([Source::Usenet])
            .chain(sites.iter().copied().map(Source::Site))
            .collect();
        let mut place = |listed: Vec<Source>| -> Vec<Source> {
            listed
                .into_iter()
                .filter(|source| {
                    let at = unplaced.iter().position(|s| s == source);
                    at.map(|at| unplaced.remove(at)).is_some()
                })
                .collect()
        };
        let mut groups: Vec<Vec<Source>> = self.groups.into_iter().map(&mut place).collect();
        let mut off = place(self.off);
        groups.retain(|group| !group.is_empty());
        let (sites, others): (Vec<Source>, Vec<Source>) =
            unplaced.into_iter().partition(Source::is_site);
        off.extend(others);
        if !sites.is_empty() {
            let beside = groups
                .iter_mut()
                .skip(1)
                .rfind(|group| group.iter().any(Source::is_site));
            match beside {
                Some(group) => group.extend(sites),
                None => groups.push(sites),
            }
        }
        Self { groups, off }
    }
}

impl ListedGroups {
    /// The groups with only what is to be asked.
    pub fn asked(&self) -> Vec<Vec<Source>> {
        self.groups
            .iter()
            .map(|group| {
                group
                    .iter()
                    .filter(|listed| listed.idle.is_none())
                    .map(|listed| listed.source)
                    .collect::<Vec<_>>()
            })
            .filter(|group| !group.is_empty())
            .collect()
    }
}

fn is_site(indexers: &dyn IndexerResolver, source: &IndexerSourceRow) -> bool {
    !is_usenet_source(source)
        && indexers
            .get(&source.handler_type)
            .is_some_and(|handler| handler.capabilities().supports_search)
}

pub async fn load(pool: &PgPool, indexers: &dyn IndexerResolver) -> Result<ListedGroups> {
    // Streams go on with the standard groups rather than stop over ones that can't be read.
    let saved = app_settings::get(pool, app_settings::keys::STREAM_SOURCES)
        .await?
        .map(serde_json::from_value)
        .transpose()
        .inspect_err(|error| warn!(%error, "The saved stream sources are unreadable"))
        .ok()
        .flatten()
        .unwrap_or_default();
    Ok(listed(pool, indexers, saved).await?.1)
}

pub async fn save(
    pool: &PgPool,
    indexers: &dyn IndexerResolver,
    groups: Groups,
) -> Result<ListedGroups> {
    if groups == Groups::default() {
        app_settings::delete(pool, app_settings::keys::STREAM_SOURCES).await?;
        return load(pool, indexers).await;
    }
    let (groups, listed) = listed(pool, indexers, groups).await?;
    app_settings::set_as(pool, app_settings::keys::STREAM_SOURCES, &groups).await?;
    Ok(listed)
}

async fn listed(
    pool: &PgPool,
    indexers: &dyn IndexerResolver,
    saved: Groups,
) -> Result<(Groups, ListedGroups)> {
    let mut sites = watch::list_indexer_sources(pool).await?;
    sites.retain(|source| is_site(indexers, source));
    sites.sort_by_key(|source| std::cmp::Reverse(source.priority));
    let (barred, sites): (Vec<_>, Vec<_>) =
        sites.into_iter().partition(|s| s.debrid_mode == "never");
    let ids: Vec<Uuid> = sites.iter().map(|source| source.id).collect();
    let by_id: HashMap<Uuid, &IndexerSourceRow> = sites.iter().map(|s| (s.id, s)).collect();
    let describe = |source: Source| {
        let (name, enabled) = match source {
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
            source,
            name: name.to_string(),
            idle: (!enabled).then_some(Idle::Disabled),
        }
    };
    let groups = saved.reconciled(&ids);
    let mut off: Vec<Listed> = groups.off.iter().copied().map(describe).collect();
    off.extend(barred.into_iter().map(|source| Listed {
        source: Source::Site(source.id),
        name: source.name,
        idle: Some(Idle::NotForStreams),
    }));
    let listed = ListedGroups {
        groups: groups
            .groups
            .iter()
            .map(|group| group.iter().copied().map(describe).collect())
            .collect(),
        off,
    };
    Ok((groups, listed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Source::{Eztv, Index, Site, Torrentio, Usenet, Zilean};

    const A: Source = Site(Uuid::from_u128(1));
    const B: Source = Site(Uuid::from_u128(2));

    fn groups(groups: &[&[Source]], off: &[Source]) -> Groups {
        Groups {
            groups: groups.iter().map(|g| g.to_vec()).collect(),
            off: off.to_vec(),
        }
    }

    #[test]
    fn saved_groups_follow_the_indexers() {
        let first: &[Source] = &[Index, Torrentio, Usenet];
        let second: &[Source] = &[Zilean, Eztv];
        let public = [Index, Torrentio, Zilean, Eztv];
        let cases = [
            (
                "nothing saved",
                Groups::default(),
                vec![A, B],
                groups(&[first, second, &[A, B]], &[]),
            ),
            (
                "no sites",
                Groups::default(),
                vec![],
                groups(&[first, second], &[]),
            ),
            (
                "a group whose last site is gone goes too",
                groups(&[first, &[A], second], &[]),
                vec![],
                groups(&[first, second], &[]),
            ),
            (
                "a new site joins the sites asked last",
                groups(&[first, &[A], second], &[]),
                vec![A, B],
                groups(&[first, &[A, B], second], &[]),
            ),
            (
                "a new site is not always asked because another is",
                groups(&[&[A, Usenet]], &public),
                vec![A, B],
                groups(&[&[A, Usenet], &[B]], &public),
            ),
            (
                "a source listed twice counts once, and one left out is off",
                groups(&[&[A, Index], &[A]], &[Index]),
                vec![A],
                groups(&[&[A, Index]], &[Torrentio, Zilean, Eztv, Usenet]),
            ),
        ];
        for (name, saved, sites, expected) in cases {
            let ids: Vec<Uuid> = sites
                .iter()
                .map(|s| match s {
                    Site(id) => *id,
                    _ => unreachable!(),
                })
                .collect();
            assert_eq!(saved.reconciled(&ids), expected, "{name}");
        }
    }
}
