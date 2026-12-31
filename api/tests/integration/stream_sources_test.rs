//! The list of stream sources: who is asked, when, and what the rows above have to do with it.

use kobload_api::repositories::watch as watch_repo;
use kobload_api::watch::Release;
use nats_jobs::types::StreamOption;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::common::stream_fixtures::create_provider;
use crate::common::tv_watch::{episode_want, torrent_release};
use crate::common::usenet::UsenetRig;

const PATH: &str = "/api/v1/admin/stream-sources";

/// The index, a torrent site and a usenet indexer, each able to list one release of its own.
struct Rig {
    usenet: UsenetRig,
    site: Uuid,
    /// Its own, as live searches are cached by title across the whole process.
    show: String,
}

async fn add_site(rig: &UsenetRig, name: &str, handler_type: &str) -> Uuid {
    watch_repo::create_indexer_source(
        &rig.tv.server.pool,
        watch_repo::IndexerSourceInput {
            debrid_mode: Some("both".to_string()),
            name: name.to_string(),
            handler_type: handler_type.to_string(),
            handler_config: json!({}),
            category_ids: None,
            media_type_ids: vec![],
            enabled: true,
            priority: 0,
            seed_ratio: None,
            seed_time_minutes: None,
            search_mode: None,
            auto_throttle: None,
            api_limit_daily: None,
        },
    )
    .await
    .unwrap()
}

fn unique_show() -> String {
    Uuid::new_v4()
        .simple()
        .to_string()
        .chars()
        .map(|c| char::from(b'a' + c.to_digit(16).unwrap() as u8))
        .collect()
}

impl Rig {
    async fn start() -> Self {
        let usenet = UsenetRig::start().await;
        create_provider(&usenet.tv.server.pool, "real_debrid").await;
        let site = add_site(&usenet, "Site", "torrentday").await;
        Self {
            usenet,
            site,
            show: unique_show(),
        }
    }

    fn title(&self, tag: &str) -> String {
        format!("{} S01E05 1080p WEB-DL x264-{tag}", self.show)
    }

    async fn index_lists(&self, hash: char) {
        self.usenet
            .tv
            .seed_hash_index(&self.title("INDEX"), hash)
            .await;
    }

    fn site_lists(&self, site: Uuid, tag: &str, hash: char) {
        let mut release: Release = torrent_release(tag, &self.title(tag), hash);
        release.indexer_source_id = Some(site);
        self.usenet
            .tv
            .indexer
            .set_source_results(site, vec![release]);
    }

    fn usenet_lists(&self) {
        let tv = &self.usenet.tv;
        let release = self.usenet.nzb("nzb", &self.title("USENET"));
        tv.indexer.set_source_results(tv.source.id, vec![release]);
    }

    async fn found(&self) -> Vec<String> {
        let want = episode_want(&self.show, "1", "5", None);
        let options: Vec<StreamOption> = self.usenet.tv.stream_options(&want).await;
        let mut tags: Vec<String> = options
            .iter()
            .map(|o| o.release_title.rsplit('-').next().unwrap().to_string())
            .collect();
        tags.sort();
        tags.dedup();
        tags
    }
}

#[tokio::test]
async fn by_default_sites_are_asked_only_when_no_torrent_turned_up() {
    for (indexed, on_usenet, expected) in [
        (true, false, vec!["INDEX"]),
        (true, true, vec!["INDEX", "USENET"]),
        (false, false, vec!["SITE"]),
        (false, true, vec!["SITE", "USENET"]),
    ] {
        let rig = Rig::start().await;
        rig.site_lists(rig.site, "SITE", 'b');
        if indexed {
            rig.index_lists('a').await;
        }
        if on_usenet {
            rig.usenet_lists();
        }
        assert_eq!(rig.found().await, expected, "{indexed} {on_usenet}");
        rig.usenet.tv.server.cleanup().await;
    }
}

impl Rig {
    async fn listed(&self) -> Vec<Value> {
        let admin = self.usenet.tv.server.admin_client();
        let resp = admin.get(PATH).await;
        assert_eq!(resp.status, 200, "{}", resp.text());
        resp.json()
    }

    async fn configure(&self, rows: &[(&str, bool, &str)]) -> Vec<Value> {
        let rows: Vec<Value> = rows
            .iter()
            .map(|(source, on, when)| json!({ "source": source, "on": on, "when": when }))
            .collect();
        let admin = self.usenet.tv.server.admin_client();
        let resp = admin.put_json(PATH, &json!(rows)).await;
        assert_eq!(resp.status, 200, "{}", resp.text());
        resp.json()
    }
}

fn sources(listed: &[Value]) -> Vec<&str> {
    listed
        .iter()
        .map(|row| row["source"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn the_list_decides_who_is_asked() {
    let all = ["INDEX", "SITE", "OTHER", "USENET"];
    let torrents = ["INDEX", "SITE", "OTHER"];
    type Case<'a> = (
        &'a str,
        Vec<(&'a str, bool, &'a str)>,
        &'a [&'a str],
        &'a [&'a str],
    );
    let cases: Vec<Case> = vec![
        (
            "a site always asked is listed beside the index",
            vec![
                ("index", true, "always"),
                ("site", true, "always"),
                ("other", true, "if_nothing"),
            ],
            &torrents,
            &["INDEX", "SITE"],
        ),
        (
            "with the public sources off only the site is left",
            vec![
                ("index", false, "always"),
                ("site", true, "if_nothing"),
                ("other", false, "always"),
            ],
            &torrents,
            &["SITE"],
        ),
        (
            "each site can wait for the one above",
            vec![
                ("index", false, "always"),
                ("other", true, "if_nothing"),
                ("site", true, "if_nothing"),
            ],
            &torrents,
            &["OTHER"],
        ),
        (
            "or be asked with it",
            vec![
                ("index", false, "always"),
                ("other", true, "if_nothing"),
                ("site", true, "with_above"),
            ],
            &torrents,
            &["OTHER", "SITE"],
        ),
        (
            "usenet above a site has a say in whether it is asked",
            vec![
                ("index", false, "always"),
                ("usenet", true, "always"),
                ("site", true, "if_nothing"),
                ("other", false, "always"),
            ],
            &all,
            &["USENET"],
        ),
        (
            "usenet can wait for the torrents",
            vec![
                ("index", true, "always"),
                ("site", false, "always"),
                ("other", false, "always"),
                ("usenet", true, "if_nothing"),
            ],
            &all,
            &["INDEX"],
        ),
        (
            "and is asked when there are none",
            vec![
                ("index", true, "always"),
                ("site", true, "always"),
                ("other", false, "always"),
                ("usenet", true, "if_nothing"),
            ],
            &["USENET"],
            &["USENET"],
        ),
        (
            "off is off",
            vec![
                ("index", false, "always"),
                ("site", false, "always"),
                ("other", false, "always"),
                ("usenet", false, "always"),
            ],
            &all,
            &[],
        ),
    ];
    let mut rig = Rig::start().await;
    let other = add_site(&rig.usenet, "Other", "torrentday").await;
    for ((name, rows, listing, expected), hash) in cases.into_iter().zip('0'..) {
        rig.show = unique_show();
        for source in [rig.site, other, rig.usenet.tv.source.id] {
            rig.usenet.tv.indexer.set_source_results(source, vec![]);
        }
        for tag in listing {
            match *tag {
                "INDEX" => rig.index_lists(hash).await,
                "SITE" => rig.site_lists(rig.site, "SITE", 'b'),
                "OTHER" => rig.site_lists(other, "OTHER", 'c'),
                _ => rig.usenet_lists(),
            }
        }
        let keys = [format!("site:{}", rig.site), format!("site:{other}")];
        let rows: Vec<(&str, bool, &str)> = rows
            .into_iter()
            .map(|(source, on, when)| match source {
                "site" => (keys[0].as_str(), on, when),
                "other" => (keys[1].as_str(), on, when),
                _ => (source, on, when),
            })
            .collect();
        rig.configure(&rows).await;
        assert_eq!(rig.found().await, expected, "{name}");
    }
    rig.usenet.tv.server.cleanup().await;
}

#[tokio::test]
async fn the_list_is_kept_and_follows_the_indexers() {
    let rig = Rig::start().await;
    let site = format!("site:{}", rig.site);
    let listed = rig.listed().await;
    assert_eq!(
        sources(&listed),
        ["index", "torrentio", "zilean", "eztv", &site, "usenet"]
    );
    assert_eq!(listed[4]["name"], "Site");
    assert_eq!(listed[4]["when"], "if_nothing");

    let gone = format!("site:{}", Uuid::new_v4());
    let saved = rig
        .configure(&[
            (&site, true, "always"),
            (&gone, true, "always"),
            ("usenet", true, "always"),
            ("index", false, "always"),
        ])
        .await;
    assert_eq!(
        sources(&saved),
        [&site, "usenet", "index", "torrentio", "zilean", "eztv"]
    );
    assert_eq!(rig.listed().await, saved);

    let pool = &rig.usenet.tv.server.pool;
    sqlx::query("UPDATE indexer_sources SET enabled = false WHERE id = $1")
        .bind(rig.site)
        .execute(pool)
        .await
        .unwrap();
    let listed = rig.listed().await;
    assert_eq!(sources(&listed)[0], site, "it keeps its place");
    assert_eq!(listed[0]["available"], false);
    rig.site_lists(rig.site, "SITE", 'b');
    assert!(rig.found().await.is_empty(), "it is not asked");

    assert_eq!(
        sources(&rig.configure(&[]).await)[0],
        "index",
        "the default"
    );
    rig.usenet.tv.server.cleanup().await;
}

#[tokio::test]
async fn only_an_admin_changes_the_list_and_only_to_sources_there_are() {
    let rig = Rig::start().await;
    let server = rig.usenet.tv.server;
    let wrong = json!([{ "source": "nowhere", "on": true, "when": "always" }]);
    let refused = server.admin_client().put_json(PATH, &wrong).await;
    assert_eq!(refused.status, 422, "{}", refused.text());
    assert_eq!(server.anon_client().get(PATH).await.status, 401);
    server.cleanup().await;
}
