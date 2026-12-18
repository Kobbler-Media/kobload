//! Plain-language history for downloads: row descriptions, the download story and Home.

pub mod describe;
pub mod events;
pub mod format;
pub mod overview;
pub mod speed_chart;
pub mod steps;
pub mod types;
pub mod view;

use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::repositories::Result;
use crate::repositories::downloads as downloads_repo;
use crate::repositories::downloads::story as story_repo;

const SAME_TITLE_SHOWN: i64 = 6;

pub async fn story(pool: &PgPool, id: Uuid) -> Result<Option<steps::Story>> {
    let now = OffsetDateTime::now_utc();
    let Some(facts) = story_repo::facts(pool, &[id]).await?.into_iter().next() else {
        return Ok(None);
    };
    let events = downloads_repo::list_download_events(pool, id).await?;
    let pick = story_repo::pick(pool, id).await?;
    let providers = view::provider_shares(pool, &facts).await?;

    let mut others: Vec<Uuid> = match facts.watch_pattern_id {
        Some(want) => story_repo::same_want(pool, want, id, SAME_TITLE_SHOWN).await?,
        None => Vec::new(),
    };
    for linked in [facts.upgrade_of, facts.replaced_by].into_iter().flatten() {
        if !others.contains(&linked) {
            others.push(linked);
        }
    }
    let loaded = view::load(pool, &others).await?;
    let mut same_title = Vec::new();
    let mut worked = None;
    for other in &others {
        let (Some(f), Some(extras)) = (loaded.facts(*other), loaded.extras(*other, now)) else {
            continue;
        };
        let parsed = describe::parsed(f);
        let what = describe::quality_words(&parsed).unwrap_or_else(|| extras.title.clone());
        if worked.is_none() && f.created_at > facts.created_at && f.import_confirmed_at.is_some() {
            worked = Some((f.id, format!("{} in {what}", extras.title)));
        }
        same_title.push(steps::SameTitle {
            id: f.id,
            title: format!("{what}, {}", format::day(f.created_at)),
            pill: extras.pill,
            at: f.created_at,
        });
    }

    Ok(Some(steps::build(&steps::Context {
        facts: &facts,
        events: &events,
        pick: pick.as_ref(),
        providers: providers.as_deref(),
        same_title,
        worked,
        now,
    })))
}
