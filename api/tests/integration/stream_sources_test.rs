//! The groups of stream sources: who is asked, and what the groups before have to do with it.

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
            download_client_id: None,
            skip_vpn: false,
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
    async fn listed(&self) -> Value {
        let resp = self.usenet.tv.server.admin_client().get(PATH).await;
        assert_eq!(resp.status, 200, "{}", resp.text());
        resp.json()
    }

    async fn configure(&self, groups: Value) -> Value {
        let admin = self.usenet.tv.server.admin_client();
        let resp = admin.put_json(PATH, &groups).await;
        assert_eq!(resp.status, 200, "{}", resp.text());
        resp.json()
    }

    async fn set(&self, column: &str, value: &str) {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE indexer_sources SET {column} = {value} WHERE id = $1"
        )))
        .bind(self.site)
        .execute(&self.usenet.tv.server.pool)
        .await
        .unwrap();
    }
}

/// Only what is listed where, as it would be sent back.
fn placed(listed: &Value) -> Value {
    let sources = |group: &Value| -> Vec<Value> {
        let group = group.as_array().unwrap();
        group.iter().map(|s| s["source"].clone()).collect()
    };
    let groups: Vec<_> = listed["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(sources)
        .collect();
    json!({ "groups": groups, "off": sources(&listed["off"]) })
}

#[tokio::test]
async fn the_groups_decide_who_is_asked() {
    let mut rig = Rig::start().await;
    let other = add_site(&rig.usenet, "Other", "torrentday").await;
    let site_key = format!("site:{}", rig.site);
    let other_key = format!("site:{other}");
    let (site, other_site) = (site_key.as_str(), other_key.as_str());
    let all = ["INDEX", "SITE", "OTHER", "USENET"];
    type Case<'a> = (&'a str, Vec<Vec<&'a str>>, &'a [&'a str], &'a [&'a str]);
    let cases: Vec<Case> = vec![
        (
            "one group asks everything at once",
            vec![vec!["index", site, other_site, "usenet"]],
            &all,
            &["INDEX", "OTHER", "SITE", "USENET"],
        ),
        (
            "a later group waits for a torrent",
            vec![vec!["index", site], vec![other_site]],
            &all,
            &["INDEX", "SITE"],
        ),
        (
            "and is asked when there is none",
            vec![vec!["index", site], vec![other_site]],
            &["OTHER"],
            &["OTHER"],
        ),
        (
            "with the public sources off only the site is left",
            vec![vec![site]],
            &all,
            &["SITE"],
        ),
        (
            "what usenet finds keeps no site from being asked",
            vec![vec!["usenet"], vec![site], vec![other_site]],
            &all,
            &["SITE", "USENET"],
        ),
        (
            "usenet can wait for the torrents",
            vec![vec!["index"], vec!["usenet"]],
            &all,
            &["INDEX"],
        ),
        (
            "and is asked when there are none",
            vec![vec!["index"], vec!["usenet"]],
            &["USENET"],
            &["USENET"],
        ),
        ("off is off", vec![], &all, &[]),
    ];
    for ((name, groups, listing, expected), hash) in cases.into_iter().zip('0'..) {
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
        let off: Vec<&str> = [site, other_site, "index", "usenet"]
            .into_iter()
            .filter(|source| !groups.iter().flatten().any(|s| s == source))
            .collect();
        rig.configure(json!({ "groups": groups, "off": off })).await;
        assert_eq!(rig.found().await, expected, "{name}");
    }
    rig.usenet.tv.server.cleanup().await;
}

#[tokio::test]
async fn a_site_never_used_for_streams_is_not_asked() {
    let rig = Rig::start().await;
    let site = format!("site:{}", rig.site);
    rig.site_lists(rig.site, "SITE", 'b');
    rig.set("debrid_mode", "'never'").await;

    assert!(rig.found().await.is_empty());
    let listed = rig.listed().await;
    assert_eq!(listed["off"][0]["source"], site);
    assert_eq!(listed["off"][0]["idle"], "not_for_streams");
    let forced = rig
        .configure(json!({ "groups": [[site]], "off": [] }))
        .await;
    assert_eq!(forced["groups"], json!([]), "its own setting decides");

    rig.set("debrid_mode", "'both'").await;
    assert_eq!(rig.found().await, ["SITE"]);
    rig.usenet.tv.server.cleanup().await;
}

#[tokio::test]
async fn the_groups_are_kept_and_follow_the_indexers() {
    let rig = Rig::start().await;
    let site = format!("site:{}", rig.site);
    let standard = json!({
        "groups": [["index", "torrentio", "usenet"], ["zilean", "eztv"], [site]],
        "off": [],
    });
    let listed = rig.listed().await;
    assert_eq!(placed(&listed), standard);
    assert_eq!(listed["groups"][2][0]["name"], "Site");

    let gone = format!("site:{}", Uuid::new_v4());
    let saved = rig
        .configure(json!({
            "groups": [[site, "usenet"], [gone], ["torrentio"]],
            "off": ["index", "zilean", "eztv"],
        }))
        .await;
    assert_eq!(
        placed(&saved),
        json!({
            "groups": [[site, "usenet"], ["torrentio"]],
            "off": ["index", "zilean", "eztv"],
        })
    );
    assert_eq!(rig.listed().await, saved);

    rig.set("enabled", "false").await;
    let listed = rig.listed().await;
    assert_eq!(placed(&listed), placed(&saved), "it keeps its place");
    assert_eq!(listed["groups"][0][0]["idle"], "disabled");
    rig.site_lists(rig.site, "SITE", 'b');
    assert!(rig.found().await.is_empty(), "it is not asked");

    let reset = rig.configure(json!({ "groups": [], "off": [] })).await;
    assert_eq!(placed(&reset), standard);
    rig.usenet.tv.server.cleanup().await;
}

#[tokio::test]
async fn only_an_admin_changes_the_groups_and_only_to_sources_there_are() {
    let rig = Rig::start().await;
    let server = rig.usenet.tv.server;
    let wrong = json!({ "groups": [["nowhere"]], "off": [] });
    let refused = server.admin_client().put_json(PATH, &wrong).await;
    assert_eq!(refused.status, 422, "{}", refused.text());
    assert_eq!(server.anon_client().get(PATH).await.status, 401);
    server.cleanup().await;
}
