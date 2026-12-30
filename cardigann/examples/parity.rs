//! Our half of the comparison with Prowlarr; parity/run.py runs it. Reads the sites and searches
//! as JSON from stdin and writes what the engine makes of each to stdout.

use std::collections::HashMap;
use std::sync::Arc;

use cardigann::{
    CardigannEngine, CardigannResult, Fetching, SearchRequest, SearchType, SiteSession,
};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

const SITES_AT_ONCE: usize = 32;

#[derive(Deserialize)]
struct Input {
    proxy: String,
    definitions: String,
    sites: Vec<Site>,
}

#[derive(Deserialize)]
struct Site {
    id: String,
    settings: HashMap<String, String>,
    searches: Vec<Search>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Search {
    t: String,
    q: String,
    imdbid: Option<String>,
    season: Option<String>,
    ep: Option<String>,
}

fn request(search: Search) -> SearchRequest {
    SearchRequest {
        query: search.q,
        categories: Vec::new(),
        search_type: match search.t.as_str() {
            "tvsearch" => SearchType::TvSearch,
            "movie" => SearchType::MovieSearch,
            _ => SearchType::Search,
        },
        external_ids: search
            .imdbid
            .map(|id| ("imdbid".to_string(), id))
            .into_iter()
            .collect(),
        limit: None,
        season: search.season,
        episode: search.ep,
    }
}

fn shown(r: &CardigannResult) -> Value {
    json!({
        "title": r.title, "size": r.size, "seeders": r.seeders, "leechers": r.leechers,
        "date": r.publish_date, "infohash": r.info_hash, "categories": r.category_ids,
        "details": r.info_url, "download": r.download_url, "magnet": r.magnet_url,
        "files": r.files, "grabs": r.grabs, "ids": r.external_ids, "extra": r.extra,
    })
}

/// As kobload fetches the torrent file itself.
async fn fetch(client: &reqwest::Client, session: &SiteSession, torrent: reqwest::Url) {
    if torrent.scheme() == "http" {
        let Fetching { headers, post } = session.fetching(&torrent);
        let request = match post {
            true => client.post(torrent),
            false => client.get(torrent),
        };
        let _ = request.headers(headers).send().await;
    }
}

async fn run(client: reqwest::Client, path: String, site: Site) -> Value {
    let yaml = std::fs::read_to_string(format!("{path}/{}.yml", site.id)).unwrap_or_default();
    let def = match cardigann::load_definition(&yaml) {
        Ok(def) => def,
        Err(error) => return json!({ "searches": [{ "error": error.to_string() }] }),
    };
    let session = Arc::<SiteSession>::default();
    let engine = CardigannEngine::new(client.clone()).with_session(Arc::clone(&session));
    let mut out = Vec::new();
    let mut to_grab = None;
    for search in site.searches {
        let found = engine.search(&def, &site.settings, request(search)).await;
        out.push(match found {
            Ok(results) => {
                let first = results.first();
                let link = first.and_then(|r| r.download_url.clone().or(r.magnet_url.clone()));
                to_grab = to_grab.or(link);
                json!({ "results": results.iter().map(shown).collect::<Vec<_>>() })
            }
            Err(error) => json!({ "error": error.to_string() }),
        });
    }
    let mut grab = None;
    if let Some(link) = to_grab {
        let found = engine.resolve_download(&def, &site.settings, &link).await;
        if let Ok(torrent) = found.as_deref().unwrap_or_default().parse() {
            fetch(&client, &session, torrent).await;
        }
        grab = Some(found.unwrap_or_else(|error| format!("error: {error}")));
    }
    json!({ "searches": out, "grab": grab })
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();
    let input: Input = serde_json::from_reader(std::io::stdin()).expect("input");
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .proxy(reqwest::Proxy::all(&input.proxy).expect("proxy"))
        .build()
        .expect("client");
    let slots = Arc::new(Semaphore::new(SITES_AT_ONCE));
    let mut running = JoinSet::new();
    for site in input.sites {
        let (client, slots) = (client.clone(), Arc::clone(&slots));
        let path = input.definitions.clone();
        running.spawn(async move {
            let _slot = slots.acquire_owned().await;
            let id = site.id.clone();
            (id, run(client, path, site).await)
        });
    }
    let mut sites = serde_json::Map::new();
    while let Some(done) = running.join_next().await {
        let (id, answers) = done.expect("a site panicked");
        sites.insert(id, answers);
    }
    println!("{}", Value::Object(sites));
}
