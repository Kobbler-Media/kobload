use std::collections::HashMap;
use std::sync::Arc;

use wiremock::matchers::{body_string_contains, header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

use super::CookieHolds;
use crate::{
    load_definition, CardigannEngine, CardigannResult, EngineError, SearchRequest, SearchType,
    SiteSession, Solver,
};

struct Site {
    server: MockServer,
    engine: CardigannEngine,
    yaml: String,
}

impl Site {
    async fn new(yaml: &str) -> Self {
        let server = MockServer::start().await;
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        Self {
            engine: CardigannEngine::new(client).with_session(Arc::new(SiteSession::default())),
            yaml: yaml.replace("SITE", &server.uri()),
            server,
        }
    }

    async fn mount(&self, mock: Mock) {
        mock.mount(&self.server).await;
    }

    async fn search(&self, query: &str) -> Result<Vec<CardigannResult>, EngineError> {
        let config = [("username", "ann"), ("password", "secret")]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .into();
        let request = SearchRequest {
            query: query.to_string(),
            categories: Vec::new(),
            search_type: SearchType::Search,
            external_ids: HashMap::new(),
            limit: None,
            season: None,
            episode: None,
        };
        let def = load_definition(&self.yaml).unwrap();
        self.engine.search(&def, &config, request).await
    }
}

fn page(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_string(body)
}

fn get(at: &str) -> wiremock::MockBuilder {
    Mock::given(method("GET")).and(path(at))
}

const MEMBERS: &str = r#"
id: members
name: Members
type: private
links: [SITE/]
settings:
  - {name: username, type: text}
  - {name: password, type: password}
login:
  path: login
  method: form
  form: form#in
  cookies: ["seen=1"]
  captcha: {type: image, selector: img.captcha, input: code}
  inputs:
    user: "{{ .Config.username }}"
    pass: "{{ .Config.password }}"
  selectorinputs:
    csrf: {selector: "meta[name=csrf]", attribute: content}
  error:
    - selector: div.error
  test: {path: /, selector: "a[href=\"/logout\"]"}
search:
  paths: [{path: browse}]
  rows: {selector: tr}
  fields:
    title: {selector: a}
"#;

const FORM: &str = r#"<meta name="csrf" content="t0ken"><form id="search"></form>
<form id="in" action="/session"><input name="keep" value="yes"><input name="user">
<input type="checkbox" name="off" value="1"></form>"#;
const SIGNED_IN: &str =
    r#"<a href="/logout">out</a><table><tr><td><a>Night Train</a></td></tr></table>"#;

async fn members(form: &str) -> Site {
    let site = Site::new(MEMBERS).await;
    site.mount(
        get("/login")
            .and(CookieHolds("seen=1"))
            .respond_with(page(form)),
    )
    .await;
    site
}

fn sign_in() -> wiremock::MockBuilder {
    Mock::given(method("POST"))
        .and(path("/session"))
        .and(body_string_contains("keep=yes"))
        .and(body_string_contains("user=ann"))
        .and(body_string_contains("pass=secret"))
        .and(body_string_contains("csrf=t0ken"))
}

fn welcome() -> ResponseTemplate {
    ResponseTemplate::new(302)
        .insert_header("Set-Cookie", "uid=7; Path=/; HttpOnly")
        .insert_header("Location", "/")
}

#[tokio::test]
async fn a_form_login_keeps_the_cookie_its_redirect_set_and_signs_in_once() {
    let site = members(FORM).await;
    let from_the_form = sign_in().and(header("referer", format!("{}/login", site.server.uri())));
    site.mount(from_the_form.respond_with(welcome()).expect(1))
        .await;
    site.mount(
        get("/")
            .and(CookieHolds("uid=7"))
            .respond_with(page(SIGNED_IN)),
    )
    .await;
    site.mount(
        get("/browse")
            .and(CookieHolds("uid=7"))
            .respond_with(page(SIGNED_IN)),
    )
    .await;
    for _ in 0..2 {
        assert_eq!(site.search("").await.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn what_an_encoding_lacks_is_sent_as_the_nearest_it_has() {
    let mut vars = crate::template::Vars::default();
    for (encoding, text, sent) in [
        ("windows-1251", "Amélie – 1", "Amelie%20%96%201"),
        ("iso-8859-2", "Amélie – 1", "Am%E9lie%20-%201"),
        ("windows-1251", "it’s 漢", "it%92s%20%3F"),
        ("iso-8859-7", "«Łódź» “x”", "%ABLodz%BB%20%22x%22"),
        ("utf-8", "Amélie", "Am%C3%A9lie"),
    ] {
        vars.encoding = encoding_rs::Encoding::for_label(encoding.as_bytes()).unwrap();
        vars.set("Keywords", text);
        let path = crate::template::render_url("{{ .Keywords }}", &vars);
        assert_eq!(path, sent, "{text} in {encoding}");
    }
}

#[tokio::test]
async fn a_posted_login_sends_its_empty_inputs_and_where_it_came_from() {
    let yaml = MEMBERS
        .replace("method: form", "method: post")
        .replace("  inputs:\n", "  inputs:\n    logout: \"\"\n");
    let site = Site::new(&yaml).await;
    site.mount(
        Mock::given(method("POST"))
            .and(path("/login"))
            .and(header("referer", format!("{}/", site.server.uri())))
            .and(body_string_contains("logout=&"))
            .respond_with(welcome())
            .expect(1),
    )
    .await;
    for at in ["/", "/browse"] {
        let member = get(at).and(CookieHolds("uid=7"));
        site.mount(member.respond_with(page(SIGNED_IN))).await;
    }
    assert_eq!(site.search("night").await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_torrent_is_fetched_as_the_definition_says() {
    const PLAIN: &str = r#"
id: plain
name: Plain
links: [SITE/]
settings:
  - {name: username, type: text}
search:
  paths: [{path: browse}]
  headers: {Authorization: ["Bearer {{ .Config.username }}"]}
  rows: {selector: tr}
  fields:
    title: {selector: a}
"#;
    let own = "download:\n  method: post\n  headers: {Referer: [\"{{ .Config.sitelink }}torrents.php\"]}\n";
    for (extra, post, name, value) in [
        ("", false, "authorization", "Bearer ann"),
        (own, true, "referer", "SITE/torrents.php"),
    ] {
        let site = Site::new(&format!("{PLAIN}{extra}")).await;
        let session = Arc::new(SiteSession::default());
        let def = load_definition(&site.yaml).unwrap();
        let config = HashMap::from([("username".to_string(), "ann".to_string())]);
        let link = format!("{}/get/1", site.server.uri());
        let engine =
            CardigannEngine::new(reqwest::Client::new()).with_session(Arc::clone(&session));
        engine.resolve_download(&def, &config, &link).await.unwrap();
        let fetching = session.fetching(&link.parse().unwrap());
        assert_eq!(fetching.post, post);
        assert_eq!(fetching.headers.len(), 1);
        let value = value.replace("SITE", &site.server.uri());
        assert_eq!(fetching.headers[name], value.as_str());
    }
}

#[tokio::test]
async fn an_expired_session_signs_in_again() {
    let site = members(FORM).await;
    site.mount(sign_in().respond_with(welcome()).expect(2))
        .await;
    site.mount(get("/").respond_with(page(SIGNED_IN))).await;
    site.mount(
        get("/browse")
            .respond_with(page(SIGNED_IN))
            .up_to_n_times(1),
    )
    .await;
    assert_eq!(site.search("").await.unwrap().len(), 1);

    site.mount(
        get("/browse")
            .respond_with(ResponseTemplate::new(302).insert_header("Location", "/login"))
            .up_to_n_times(1),
    )
    .await;
    site.mount(get("/browse").respond_with(page(SIGNED_IN)))
        .await;
    assert_eq!(site.search("").await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_refused_login_or_a_captcha_is_a_login_error() {
    let site = members(FORM).await;
    site.mount(sign_in().respond_with(page(r#"<div class="error">Wrong password</div>"#)))
        .await;
    let refused = site.search("").await.unwrap_err();
    assert!(matches!(refused, EngineError::Login(_)), "{refused}");
    assert!(refused.to_string().contains("Wrong password"), "{refused}");

    let site = members(&format!("{FORM}<img class=\"captcha\">")).await;
    let captcha = site.search("").await.unwrap_err();
    assert!(matches!(captcha, EngineError::Login(_)), "{captcha}");
    assert!(captcha.to_string().contains("captcha"), "{captcha}");
}

#[tokio::test]
async fn a_site_is_spoken_to_in_its_own_encoding() {
    let yaml = r#"
id: old
name: Old
encoding: windows-1251
links: [SITE/]
search:
  paths: [{path: find}]
  inputs: {q: "{{ .Keywords }}"}
  rows: {selector: tr}
  fields:
    title: {selector: td}
"#;
    let site = Site::new(yaml).await;
    let (body, _, _) = encoding_rs::WINDOWS_1251.encode("<table><tr><td>Тест</td></tr></table>");
    site.mount(get("/find").respond_with(move |request: &Request| {
        let asked = request.url.query() == Some("q=%D2%E5%F1%F2");
        ResponseTemplate::new(if asked { 200 } else { 404 }).set_body_bytes(body.to_vec())
    }))
    .await;
    assert_eq!(site.search("Тест").await.unwrap()[0].title, "Тест");
}

#[tokio::test]
async fn a_feed_in_xml_is_read() {
    let yaml = r#"
id: feed
name: Feed
links: [SITE/]
caps: {categorymappings: [{id: 5070, cat: TV/Anime}]}
search:
  paths: [{path: api, response: {type: xml}}]
  rows: {selector: "rss > channel > item"}
  fields:
    title: {selector: raw_title}
    details: {selector: link}
    category: {selector: "[name=category] ~ [name=category]", attribute: value}
    download: {selector: enclosure, attribute: url}
    size: {selector: ":nth-last-child(2)"}
    date: {selector: pubDate}
    seeders: {selector: "[name=seeders]", attribute: value}
"#;
    let site = Site::new(yaml).await;
    let feed = r#"<?xml version="1.0"?><rss xmlns:torznab="t"><channel><title>Feed</title>
<image><url>x</url></image><link>https://x.test/</link>
<item><title>Night</title><tv:raw_title><![CDATA[Night & Train]]></tv:raw_title><link>https://x.test/1</link>
<pubDate>Fri, 01 Mar 2024 10:20:30 +0000</pubDate><enclosure url="/dl/1?a=1&amp;b=2" length="5"/>
<torznab:attr name="category" value="5000"/><torznab:attr name="category" value="5070"/>
<size>700</size><torznab:attr name="seeders" value="9"/></item></channel></rss>"#;
    site.mount(get("/api").respond_with(page(feed))).await;
    let found = site.search("").await.unwrap();
    assert_eq!(found.len(), 1);
    let first = &found[0];
    assert_eq!(first.title, "Night & Train");
    assert_eq!(first.info_url.as_deref(), Some("https://x.test/1"));
    assert_eq!(
        first.download_url,
        Some(format!("{}/dl/1?a=1&b=2", site.server.uri()))
    );
    assert_eq!((first.size, first.seeders), (700, Some(9)));
    assert_eq!(first.category_ids, [5070]);
    assert_eq!(first.publish_date, "2024-03-01T10:20:30+00:00");
}

const GUARDED: &str = r#"
id: guarded
name: Guarded
type: public
links: [SITE/]
search:
  paths: [{path: "find/{{ .Keywords }}"}]
  rows: {selector: tr}
  fields:
    title: {selector: a}
"#;

const ROWS: &str = "<table><tr><td><a>Night Train</a></td></tr></table>";

async fn guarded(solution: serde_json::Value, solves: u64) -> (Site, MockServer) {
    let solver = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1"))
        .and(body_string_contains("request.get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(solution))
        .expect(solves)
        .mount(&solver)
        .await;
    let mut site = Site::new(GUARDED).await;
    site.engine = site.engine.with_solver(Some(Solver::new(
        reqwest::Client::new(),
        &format!("{}/", solver.uri()),
    )));
    site.mount(
        Mock::given(header("User-Agent", "Browser/1"))
            .and(CookieHolds("cf_clearance=ok"))
            .respond_with(page(ROWS)),
    )
    .await;
    site.mount(
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(403).insert_header("cf-mitigated", "challenge")),
    )
    .await;
    (site, solver)
}

#[tokio::test]
async fn a_solved_browser_check_is_remembered() {
    let solution = serde_json::json!({ "status": "ok", "solution": {
        "status": 200, "userAgent": "Browser/1", "response": "",
        "cookies": [{ "name": "cf_clearance", "value": "ok", "domain": "127.0.0.1" }] } });
    let (site, _solver) = guarded(solution, 1).await;
    for query in ["night", "train"] {
        assert_eq!(site.search(query).await.unwrap().len(), 1, "{query}");
    }
}

#[tokio::test]
async fn the_solvers_own_page_serves_when_its_cookie_does_not() {
    let solution = serde_json::json!({ "status": "ok", "solution": {
        "status": 200, "userAgent": "Other/1", "response": ROWS, "cookies": [] } });
    let (site, _solver) = guarded(solution, 1).await;
    assert_eq!(site.search("night").await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_solver_that_fails_says_so() {
    for answer in [
        serde_json::json!({ "status": "error", "message": "gave up" }),
        serde_json::json!({ "detail": "gave up" }),
    ] {
        let (site, _solver) = guarded(answer, 1).await;
        let error = site.search("night").await.unwrap_err().to_string();
        assert!(error.contains("gave up"), "{error}");
    }
}

#[tokio::test]
async fn an_unused_parameter_can_still_be_asked_for() {
    let yaml = GUARDED.replace(
        "paths: [{path: \"find/{{ .Keywords }}\"}]",
        "path: find\n  allowEmptyInputs: true\n  inputs: {q: \"{{ .Keywords }}\"}",
    );
    let site = Site::new(&yaml).await;
    site.mount(
        get("/find")
            .and(query_param("q", ""))
            .respond_with(page(ROWS)),
    )
    .await;
    assert_eq!(site.search("").await.unwrap().len(), 1);
}
