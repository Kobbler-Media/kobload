use std::collections::HashMap;

use wiremock::matchers::{header, method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::CookieHolds;
use crate::{load_definition, CardigannEngine, CardigannResult, SearchRequest, SearchType};

fn request(query: &str) -> SearchRequest {
    SearchRequest {
        query: query.to_string(),
        categories: Vec::new(),
        search_type: SearchType::Search,
        external_ids: HashMap::new(),
        limit: None,
        season: None,
        episode: None,
    }
}

struct Site {
    server: MockServer,
    yaml: String,
    config: HashMap<String, String>,
}

impl Site {
    async fn new(yaml: &str) -> Self {
        let server = MockServer::start().await;
        let yaml = yaml
            .replace("SITEHOST", &server.address().to_string())
            .replace("SITE", &server.uri());
        Self {
            server,
            yaml,
            config: HashMap::new(),
        }
    }

    fn config(mut self, key: &str, value: &str) -> Self {
        self.config.insert(key.to_string(), value.to_string());
        self
    }

    async fn page(&self, at: &str, body: &str) {
        Mock::given(method("GET"))
            .and(path(at))
            .respond_with(ResponseTemplate::new(200).set_body_string(body))
            .mount(&self.server)
            .await;
    }

    async fn search(&self, req: SearchRequest) -> Result<Vec<CardigannResult>, String> {
        let def = load_definition(&self.yaml).unwrap();
        CardigannEngine::new(reqwest::Client::new())
            .search(&def, &self.config, req)
            .await
            .map_err(|e| e.to_string())
    }

    async fn resolve(&self, url: &str) -> Result<String, String> {
        let def = load_definition(&self.yaml).unwrap();
        CardigannEngine::new(reqwest::Client::new())
            .resolve_download(&def, &self.config, url)
            .await
            .map_err(|e| e.to_string())
    }
}

/// Shaped like The Pirate Bay: a JSON API on another address, taken from a setting's default.
const JSON_API: &str = r#"
id: jsonapi
name: Json API
type: public
links: [https://site.test/]
caps:
  categorymappings:
    - {id: 205, cat: TV, desc: "TV shows"}
    - {id: 208, cat: TV/HD, desc: "HD - TV shows"}
    - {id: 207, cat: Movies/HD, desc: "HD - Movies"}
settings:
  - {name: apiurl, type: text, label: API, default: "SITEHOST"}
  - {name: top, type: select, default: recent, options: {recent: All, 100: Audio}}
  - {name: uploader, type: text}
search:
  paths:
    - path: "http://{{ .Config.apiurl }}/{{ if .Keywords }}q.php?q={{ .Keywords }}&cat={{ join .Categories \",\" }}{{ else }}top_{{ .Config.top }}.json{{ end }}"
      response: {type: json}
  keywordsfilters:
    - {name: re_replace, args: ["(?i)\\bit's\\b", ""]}
    - {name: re_replace, args: ["([\\p{IsCJKUnifiedIdeographs}\\W]+)", "."]}
    - {name: tolower}
  rows:
    selector: "${{ if .Config.uploader }}:has(username:contains({{ .Config.uploader }})){{ else }}{{ end }}"
    count: {selector: "$[0].id"}
  fields:
    _id: {selector: id}
    category: {selector: category}
    title:
      selector: name
      filters:
        - {name: re_replace, args: ["(?i)\\bSeason[\\s\\.]+(\\d{1,2})\\b", "S$1"]}
    details: {text: "{{ .Config.sitelink }}description.php?id={{ .Result._id }}"}
    infohash: {selector: info_hash}
    imdbid: {selector: imdb}
    date: {selector: added}
    size: {selector: size}
    files: {selector: num_files, optional: true}
    seeders: {selector: seeders}
    leechers: {selector: leechers}
"#;

const JSON_ROWS: &str = r#"[
  {"id":"11","name":"Night Train Season 03","info_hash":"AAAA","leechers":"2","seeders":"40","num_files":"3","size":"1500","username":"ann","added":"1700000000","category":"208","imdb":"tt0000011"},
  {"id":"12","name":"Night Train S03E02","info_hash":"BBBB","leechers":"0","seeders":"1","num_files":"","size":"700","username":"bob","added":"1700000100","category":"205","imdb":""}
]"#;

#[tokio::test]
async fn a_json_api_is_searched_with_filtered_keywords_and_the_sites_own_categories() {
    let site = Site::new(JSON_API).await;
    Mock::given(method("GET"))
        .and(path("/q.php"))
        .and(query_param("q", "night.train"))
        .and(query_param("cat", "205,208"))
        .respond_with(ResponseTemplate::new(200).set_body_string(JSON_ROWS))
        .mount(&site.server)
        .await;
    let mut req = request("Night  Train");
    req.categories = vec![5000];
    let found = site.search(req).await.unwrap();

    assert_eq!(found.len(), 2);
    let first = &found[0];
    assert_eq!(first.title, "Night Train S03");
    assert_eq!(first.info_hash.as_deref(), Some("AAAA"));
    assert_eq!(
        first.info_url.as_deref(),
        Some("https://site.test/description.php?id=11")
    );
    assert_eq!(first.category_ids, [5040]);
    assert_eq!(
        (first.size, first.seeders, first.files),
        (1500, Some(40), Some(3))
    );
    assert_eq!(first.publish_date, "2023-11-14T22:13:20+00:00");
    assert_eq!(first.external_ids["imdbid"], "tt0000011");
    assert_eq!(found[1].files, None);
}

#[tokio::test]
async fn settings_choose_the_feed_and_narrow_the_rows() {
    let site = Site::new(JSON_API).await.config("uploader", "bob");
    site.page("/top_recent.json", JSON_ROWS).await;
    let found = site.search(request("")).await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].title, "Night Train S03E02");
}

#[tokio::test]
async fn a_zero_count_means_nothing_was_found() {
    let site = Site::new(JSON_API).await;
    site.page(
        "/q.php",
        r#"[{"id":"0","name":"No results returned","info_hash":"0"}]"#,
    )
    .await;
    assert!(site.search(request("zzz")).await.unwrap().is_empty());
}

/// Shaped like YTS: each film holds several torrents, and fields reach up to the film.
const NESTED_JSON: &str = r#"
id: nested
name: Nested
links: [SITE/]
caps:
  categorymappings:
    - {id: 44, cat: Movies/HD}
    - {id: 46, cat: Movies/UHD}
  modes:
    search: [q]
    movie-search: [q, imdbid]
search:
  paths:
    - path: list.json
      response: {type: json}
  inputs:
    query_term: "{{ if .Query.IMDBID }}{{ .Query.IMDBID }}{{ else }}{{ .Keywords }}{{ end }}"
    limit: 50
    unused: "{{ .Query.Year }}"
  rows:
    selector: data.movies
    attribute: torrents
    multiple: true
    missingAttributeEqualsNoResults: true
    count: {selector: data.movie_count}
  fields:
    _quality: {selector: quality}
    category:
      selector: quality
      case: {"1080p": 44, "2160p": 46, "*": 44}
    _type: {selector: type}
    title:
      selector: ..title_long
      filters:
        - {name: append, args: " {{ .Result._quality }} {{ if eq .Result._type \"web\" }}WEBRip{{ else }}BRRip{{ end }}"}
    download: {selector: url}
    infohash: {selector: hash}
    size: {selector: size_bytes}
"#;

#[tokio::test]
async fn every_torrent_nested_in_a_row_becomes_a_result() {
    let site = Site::new(NESTED_JSON).await;
    Mock::given(method("GET"))
        .and(path("/list.json"))
        .and(query_param("query_term", "tt0000042"))
        .and(query_param("limit", "50"))
        .and(query_param_is_missing("unused"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"{"data":{"movie_count":2,"movies":[
                {"title_long":"Harbour (2020)","torrents":[
                    {"quality":"1080p","type":"web","url":"/t/1","hash":"C1","size_bytes":10},
                    {"quality":"2160p","type":"bluray","url":"/t/2","hash":"C2","size_bytes":20}]},
                {"title_long":"No Torrents (2021)"}]}}"#,
        ))
        .mount(&site.server)
        .await;
    let mut req = request("Harbour 2020");
    req.search_type = SearchType::MovieSearch;
    req.external_ids
        .insert("imdbid".to_string(), "tt0000042".to_string());
    let found = site.search(req).await.unwrap();

    let titles: Vec<&str> = found.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(
        titles,
        ["Harbour (2020) 1080p WEBRip", "Harbour (2020) 2160p BRRip"]
    );
    assert_eq!(found[1].category_ids, [2045]);
    assert_eq!(
        found[0].download_url,
        Some(format!("{}/t/1", site.server.uri()))
    );
}

/// Shaped like Tokyo Toshokan, 1337x and KickassTorrents: jQuery selectors, results spread
/// over two rows, magnets wrapped in a link, and the torrent itself on the details page.
const HTML: &str = r##"
id: html
name: Html
links: [SITE/]
settings:
  - {name: primary, type: select, default: "magnet:", options: {"magnet:": magnet}}
  - {name: plain, type: checkbox, default: false}
download:
  selectors:
    - {selector: "a.gone", attribute: href}
    - {selector: "a[href^=\"{{ .Config.primary }}\"]", attribute: href}
search:
  paths:
    - path: "{{ if and (.Keywords) (eq .Config.plain .False) }}sort-{{ else }}{{ end }}search/{{ .Keywords }}/1/"
  headers:
    X-Site: ["yes"]
  rows:
    selector: "tr:has(a[href^=\"/torrent/\"])"
    after: 1
    filters:
      - {name: andmatch}
  fields:
    category_optional:
      selector: td.cat i
      optional: true
      case:
        i.tv: 1
        i.film: 2
    category:
      text: "{{ if .Result.category_optional }}{{ .Result.category_optional }}{{ else }}2{{ end }}"
    title_default: {selector: "a[href^=\"/torrent/\"]"}
    title_optional:
      selector: "a[href^=\"/torrent/\"]:contains(\"...\")"
      attribute: title
      optional: true
    title: {text: "{{ or .Result.title_optional .Result.title_default }}"}
    details: {selector: "a[href^=\"/torrent/\"]", attribute: href}
    download: {selector: "a[href^=\"/torrent/\"]", attribute: href}
    magnet:
      selector: a.wrapped
      attribute: href
      optional: true
      filters:
        - {name: querystring, args: url}
    size:
      selector: td.info
      filters:
        - {name: split, args: ["|", 0]}
        - {name: regexp, args: "Size: (.+?) ?$"}
    date:
      selector: td.info
      remove: b
      filters:
        - {name: split, args: ["|", -1]}
        - {name: replace, args: ["UTC", "+00:00"]}
        - {name: dateparse, args: "yyyy-MM-dd HH:mm zzz"}
    seeders: {selector: "td.stats span:nth-child(1)"}
    leechers: {selector: "td.stats:not(:contains(\"x\")) span:nth-child(2)", optional: true, default: 0}
caps:
  categorymappings:
    - {id: 1, cat: TV}
    - {id: 2, cat: Movies}
"##;

const HTML_PAGE: &str = r#"<table><tr><th>Name</th></tr>
<tr><td class="cat"><i class="tv"></i></td><td><a href="/torrent/1/" title="Night Train S01E01 1080p">Night Train...</a>
<a class="wrapped" href="https://hop.test/?url=magnet%3A%3Fxt%3Durn%3Abtih%3AABC">get</a></td></tr>
<tr><td class="info">Size: 1.5 GiB | <b>Date:</b> 2024-03-01 10:20 UTC</td><td class="stats"><span>1,204</span><span>7</span></td></tr>
<tr><td class="cat"></td><td><a href="/torrent/2/">Another Night Bus</a></td></tr>
<tr><td class="info">Size: 700 MB | <b>Date:</b> 2024-03-02 10:20 UTC</td><td class="stats"><span>3</span><span>x</span></td></tr>
</table>"#;

#[tokio::test]
async fn jquery_selectors_split_rows_and_wrapped_magnets_are_read() {
    let site = Site::new(HTML).await;
    Mock::given(method("GET"))
        .and(path("/sort-search/night%20train/1/"))
        .and(header("X-Site", "yes"))
        .respond_with(ResponseTemplate::new(200).set_body_string(HTML_PAGE))
        .mount(&site.server)
        .await;
    let found = site.search(request("night train")).await.unwrap();

    assert_eq!(
        found.len(),
        1,
        "a row without every searched word is dropped"
    );
    let first = &found[0];
    assert_eq!(first.title, "Night Train S01E01 1080p");
    assert_eq!(first.magnet_url.as_deref(), Some("magnet:?xt=urn:btih:ABC"));
    assert_eq!(
        first.download_url,
        Some(format!("{}/torrent/1/", site.server.uri()))
    );
    assert_eq!(first.size, 1_610_612_736);
    assert_eq!(first.publish_date, "2024-03-01T10:20:00+00:00");
    assert_eq!((first.seeders, first.leechers), (Some(1204), Some(7)));
    assert_eq!(first.category_ids, [5000]);
}

#[tokio::test]
async fn a_switched_on_checkbox_and_a_missing_optional_field_take_the_other_branch() {
    let site = Site::new(HTML).await.config("plain", "true");
    site.page("/search/night/1/", HTML_PAGE).await;
    let found = site.search(request("night")).await.unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[1].leechers, Some(0));
    assert_eq!(found[1].category_ids, [2000]);
}

#[tokio::test]
async fn a_download_on_the_details_page_is_followed_to_the_torrent() {
    let site = Site::new(HTML).await;
    site.page(
        "/torrent/1/",
        r#"<a href="magnet:?xt=urn:btih:ABC">magnet</a>"#,
    )
    .await;
    site.page("/torrent/2/", "<p>removed</p>").await;
    let details = |n: u8| format!("{}/torrent/{n}/", site.server.uri());

    assert_eq!(
        site.resolve(&details(1)).await.unwrap(),
        "magnet:?xt=urn:btih:ABC"
    );
    let gone = site.resolve(&details(2)).await.unwrap_err();
    assert!(gone.contains("download link"), "{gone}");
    let magnet = "magnet:?xt=urn:btih:DEF";
    assert_eq!(site.resolve(magnet).await.unwrap(), magnet);
}

#[tokio::test]
async fn a_browser_check_is_named_as_the_reason() {
    let site = Site::new(HTML).await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(403).set_body_string("<title>Just a moment...</title>"))
        .mount(&site.server)
        .await;
    let error = site.search(request("night")).await.unwrap_err();
    assert!(error.contains("Cloudflare"), "{error}");
}

#[tokio::test]
async fn a_public_site_behind_a_browser_check_is_tried_at_its_next_address() {
    let mirror = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/sort-search/night/1/"))
        .respond_with(ResponseTemplate::new(200).set_body_string(HTML_PAGE))
        .mount(&mirror)
        .await;
    for (kind, chosen, found) in [
        ("public", None, true),
        ("private", None, false),
        ("public", Some("SITE"), false),
    ] {
        let links = format!("type: {kind}\nlinks: [SITE/, {}/]", mirror.uri());
        let mut site = Site::new(&HTML.replace("links: [SITE/]", &links)).await;
        if chosen.is_some() {
            let uri = site.server.uri();
            site = site.config("url", &uri);
        }
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(403).insert_header("cf-mitigated", "challenge"))
            .mount(&site.server)
            .await;
        let results = site.search(request("night")).await;
        assert_eq!(results.is_ok_and(|r| r.len() == 2), found, "{kind}");
    }
}

#[tokio::test]
async fn part_of_a_word_is_enough_to_match() {
    let site = Site::new(HTML).await;
    site.page("/sort-search/nigh%201/1/", HTML_PAGE).await;
    let found = site.search(request("nigh 1")).await.unwrap();
    assert_eq!(found.len(), 1);
}

#[tokio::test]
async fn a_word_in_the_description_counts_as_a_match() {
    let field = "    description: {selector: td.stats}\n    seeders:";
    let site = Site::new(&HTML.replace("    seeders:", field)).await;
    site.page(
        "/sort-search/night%201204/1/",
        &HTML_PAGE.replace("1,204", "1204"),
    )
    .await;
    let found = site.search(request("night 1204")).await.unwrap();
    assert_eq!(found.len(), 1);
}

#[tokio::test]
async fn a_release_without_seeders_or_date_is_still_one() {
    let site = Site::new(HTML).await;
    let page = HTML_PAGE
        .replace("class=\"stats\"", "")
        .replace("UTC", "sometime");
    site.page("/sort-search/night/1/", &page).await;
    let found = site.search(request("night")).await.unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(
        (found[0].seeders, found[0].publish_date.as_str()),
        (None, "")
    );
}

#[tokio::test]
async fn a_row_without_a_required_field_is_not_a_release() {
    let site = Site::new(HTML).await;
    let heading = r#"<tr><td><a href="/torrent/">All night torrents</a></td></tr><tr></tr>"#;
    let page = HTML_PAGE.replace("</table>", &format!("{heading}</table>"));
    site.page("/sort-search/night/1/", &page).await;
    let found = site.search(request("night")).await.unwrap();
    assert_eq!(found.len(), 2);
}

#[tokio::test]
async fn an_episode_is_part_of_the_keywords() {
    let site = Site::new(JSON_API).await;
    for (query, season, episode, asked) in [
        ("night train", Some("2"), Some("3"), "night.train.s02e03"),
        ("night train", Some("2"), None, "night.train.s02"),
        ("", Some("2"), Some("13"), "s02e13"),
        (
            "night train",
            Some("2026"),
            Some("11/30"),
            "night.train.2026.11.30",
        ),
        ("night train", None, None, "night.train"),
    ] {
        site.server.reset().await;
        Mock::given(method("GET"))
            .and(path("/q.php"))
            .and(query_param("q", asked))
            .respond_with(ResponseTemplate::new(200).set_body_string(JSON_ROWS))
            .mount(&site.server)
            .await;
        let mut req = request(query);
        req.search_type = SearchType::TvSearch;
        req.season = season.map(str::to_string);
        req.episode = episode.map(str::to_string);
        assert_eq!(site.search(req).await.unwrap().len(), 2, "{asked}");
    }
}

#[tokio::test]
async fn each_page_is_asked_only_for_the_categories_it_serves() {
    let yaml = r#"
id: split
name: Split
links: [SITE/]
caps:
  categorymappings:
    - {id: 1, cat: TV, default: true}
    - {id: 2, cat: Movies, default: true}
    - {id: 3, cat: Audio, default: true}
search:
  paths:
    - {path: video, categories: [1, 2]}
    - {path: rest, categories: ["!", 1, 2]}
  inputs: {cats: "{{ join .Categories \"-\" }}"}
  rows: {selector: tr}
  fields:
    title: {selector: a}
"#;
    let site = Site::new(yaml).await;
    for (at, cats, title) in [("/video", "1-2", "Film"), ("/rest", "3", "Song")] {
        let rows = format!("<table><tr><td><a>{title}</a></td></tr></table>");
        Mock::given(method("GET"))
            .and(path(at))
            .and(query_param("cats", cats))
            .respond_with(ResponseTemplate::new(200).set_body_string(rows))
            .mount(&site.server)
            .await;
    }
    assert_eq!(site.search(request("x")).await.unwrap().len(), 2);
}

#[tokio::test]
async fn a_json_field_with_a_condition_is_only_there_when_it_holds() {
    let yaml = JSON_API
        .replace(
            "    details: {text:",
            "    _bob: {selector: \"username:contains(bob)\", optional: true}\n    details: {text:",
        )
        .replace(
            "description.php?id={{ .Result._id }}",
            "{{ if .Result._bob }}bob{{ else }}other{{ end }}",
        );
    let site = Site::new(&yaml).await;
    site.page("/q.php", JSON_ROWS).await;
    let found = site.search(request("night")).await.unwrap();
    let links: Vec<_> = found.iter().filter_map(|r| r.info_url.as_deref()).collect();
    assert_eq!(links, ["https://site.test/other", "https://site.test/bob"]);
}

#[tokio::test]
async fn a_colon_in_the_keywords_is_not_a_scheme() {
    let yaml = HTML.replace(
        "sort-{{ else }}{{ end }}search/",
        "{{ else }}{{ end }}find-",
    );
    let site = Site::new(&yaml).await;
    site.page("/find-night:%20train/1/", HTML_PAGE).await;
    let found = site.search(request("night: train")).await.unwrap();
    assert_eq!(found.len(), 1);
}

#[tokio::test]
async fn a_download_can_take_a_thank_you_first() {
    let yaml = HTML.replace(
        "download:\n  selectors:",
        "download:\n  before: {path: \"{{ .DownloadUri.AbsoluteUri }}/thanks\", method: post}\n  selectors:",
    );
    let site = Site::new(&yaml).await;
    let details = format!("{}/torrent/1", site.server.uri());
    Mock::given(method("POST"))
        .and(path("/torrent/1/thanks"))
        .and(header("referer", details.as_str()))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&site.server)
        .await;
    site.page(
        "/torrent/1",
        r#"<a href="magnet:?xt=urn:btih:ABC">magnet</a>"#,
    )
    .await;
    let found = site.resolve(&details).await.unwrap();
    assert_eq!(found, "magnet:?xt=urn:btih:ABC");
}

#[tokio::test]
async fn categories_can_come_as_a_list_or_in_parts() {
    let yaml = r#"
id: parts
name: Parts
links: [SITE/]
caps: {categorymappings: [{id: 5, cat: TV}, {id: 57, cat: TV/Anime}, {id: 2, cat: Movies}]}
search:
  paths: [{path: list}]
  rows: {selector: tr}
  fields:
    category: {selector: td.main}
    category|append: {selector: td.more, attribute: onClick, optional: true}
    title: {selector: a}
"#;
    let site = Site::new(yaml).await;
    let page = r#"<table><tr><td class="main">5</td><td class="more" onClick="57"><a>A</a></td></tr>
        <tr><td class="main">2,,57,</td><td><a>B</a></td></tr></table>"#;
    site.page("/list", page).await;
    let found = site.search(request("")).await.unwrap();
    let ids: Vec<_> = found.iter().map(|r| r.category_ids.as_slice()).collect();
    assert_eq!(ids, [[5000, 5070], [2000, 5070]]);
}

#[tokio::test]
async fn an_imdb_id_is_picked_out_of_the_text_around_it() {
    for (found, id) in [
        ("tt0000011", Some("tt0000011")),
        (
            "https://imdb.test/title/tt1234567&area=4",
            Some("tt1234567"),
        ),
        ("1234567", Some("1234567")),
        ("none", None),
    ] {
        let site = Site::new(JSON_API).await;
        site.page("/q.php", &JSON_ROWS.replace("tt0000011", found))
            .await;
        let results = site.search(request("night")).await.unwrap();
        let ids = &results[0].external_ids;
        assert_eq!(ids.get("imdbid").map(String::as_str), id, "{found}");
    }
}

#[tokio::test]
async fn a_cookie_login_is_sent_with_the_search() {
    let yaml = r#"
id: members
name: Members
links: [SITE/]
settings:
  - {name: cookie, type: text}
login:
  method: cookie
  inputs: {cookie: "{{ .Config.cookie }}"}
search:
  paths: [{path: browse}]
  rows: {selector: tr}
  fields:
    title: {selector: a}
"#;
    let site = Site::new(yaml).await.config("cookie", "uid=1; pass=2");
    Mock::given(method("GET"))
        .and(path("/browse"))
        .and(CookieHolds("uid=1"))
        .and(CookieHolds("pass=2"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string("<table><tr><td><a>Night Train</a></td></tr></table>"),
        )
        .mount(&site.server)
        .await;
    assert_eq!(site.search(request("")).await.unwrap().len(), 1);
}

#[tokio::test]
async fn later_pages_are_only_asked_for_while_they_help() {
    let yaml = r#"
id: paged
name: Paged
links: [SITE/]
search:
  paths: [{path: find/1/}, {path: find/2/}, {path: find/3/}, {path: other/}]
  rows: {selector: tr}
  fields:
    title: {selector: a}
"#;
    let row = |title: &str| format!("<table><tr><td><a>{title}</a></td></tr></table>");
    for (second, others) in [(200, 1), (429, 0)] {
        let site = Site::new(yaml).await;
        let pages = [
            ("/find/1/", 200, row("One"), 1),
            ("/find/2/", second, String::new(), 1),
            ("/find/3/", 200, row("Three"), 0),
            ("/other/", 200, row("Other"), others),
        ];
        for (at, status, body, times) in pages {
            Mock::given(path(at))
                .respond_with(ResponseTemplate::new(status).set_body_string(body))
                .expect(times)
                .mount(&site.server)
                .await;
        }
        let found = site.search(request("")).await.unwrap();
        assert_eq!(found.len() as u64, 1 + others, "{second}");
    }
}
