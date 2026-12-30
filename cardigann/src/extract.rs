//! Turning the rows of an answer into results.

use std::collections::HashMap;

use chrono::Utc;
use dom_query::Document;
use indexmap::IndexMap;
use url::Url;

use crate::definition::{Definition, SelectorBlock};
use crate::engine::{CardigannResult, EngineError};
use crate::filters::apply_filters;
use crate::html::{self, Matchers};
use crate::http::Page;
use crate::pattern::compiled;
use crate::template::{render, Vars};
use crate::{categories, dates, json, xml};

/// A row without one of these is a heading, an advert or the like. Any other field that isn't
/// found is left empty.
const REQUIRED: [&str; 3] = ["title", "category", "size"];

const ALWAYS_OPTIONAL: [&str; 11] = [
    "imdb",
    "imdbid",
    "tmdbid",
    "tvdbid",
    "tvmazeid",
    "traktid",
    "doubanid",
    "rageid",
    "poster",
    "description",
    "genre",
];

pub fn json_results(
    def: &Definition,
    page: &Page,
    vars: &Vars,
) -> Result<Vec<CardigannResult>, EngineError> {
    let answer: serde_json::Value =
        serde_json::from_str(&page.body).map_err(|e| EngineError::Parse(e.to_string()))?;
    let count = def.search.rows.count.as_ref();
    if count.is_some_and(|block| {
        let count = value(block, vars, |b| json::read(&answer, b, vars));
        count.is_none_or(|n| n.trim().parse::<i64>().is_ok_and(|n| n < 1))
    }) {
        return Ok(Vec::new());
    }
    let rows = json::rows(&answer, &def.search.rows, vars).map_err(EngineError::Parse)?;
    Ok(rows
        .iter()
        .filter_map(|row| {
            let fields = fields(def, vars, |block, vars| row.read(block, vars))?;
            result(def, &fields, &page.url)
        })
        .collect())
}

pub fn html_results(
    def: &Definition,
    page: &Page,
    vars: &Vars,
) -> Result<Vec<CardigannResult>, EngineError> {
    document_results(def, page, vars, &Document::from(page.body.as_str()))
}

pub fn xml_results(
    def: &Definition,
    page: &Page,
    vars: &Vars,
) -> Result<Vec<CardigannResult>, EngineError> {
    let document = xml::document(&page.body).map_err(EngineError::Parse)?;
    document_results(def, page, vars, &document)
}

fn document_results(
    def: &Definition,
    page: &Page,
    vars: &Vars,
    document: &Document,
) -> Result<Vec<CardigannResult>, EngineError> {
    let mut matchers = Matchers::default();
    refused(document, &def.search.error, vars, &mut matchers)
        .map_or(Ok(()), |message| Err(EngineError::Refused(message)))?;
    let rows = &def.search.rows;
    let selector = render(&rows.selector, vars);
    let matcher = matchers
        .get(&selector)
        .ok_or_else(|| EngineError::Definition(format!("unusable row selector '{selector}'")))?;
    let mut results = Vec::new();
    for row in html::rows(document, matcher, rows.after.unwrap_or(0)) {
        let Some(mut fields) = fields(def, vars, |block, vars| {
            html::read(row, block, vars, &mut matchers)
        }) else {
            continue;
        };
        if let Some(header) = rows.dateheaders.as_ref() {
            if fields.get("date").is_none_or(|date| date.is_empty()) {
                let date = value(header, vars, |b| {
                    html::date_header(row, b, vars, &mut matchers)
                });
                fields.insert("date".to_string(), date.unwrap_or_default());
            }
        }
        results.extend(result(def, &fields, &page.url));
    }
    Ok(results)
}

/// What the site says went wrong, when the page holds one of these.
pub fn refused(
    document: &Document,
    errors: &[crate::definition::ErrorBlock],
    vars: &Vars,
    matchers: &mut Matchers,
) -> Option<String> {
    errors.iter().find_map(|error| {
        let block = SelectorBlock {
            selector: Some(error.selector.clone()?),
            ..Default::default()
        };
        let found = html::read(document.root(), &block, vars, matchers)?;
        let message = match &error.message {
            Some(block) => value(block, vars, |b| {
                html::read(document.root(), b, vars, matchers)
            })?,
            None => found,
        };
        let message: String = message.trim().chars().take(200).collect();
        Some(if message.is_empty() {
            "the site refused the request".to_string()
        } else {
            message
        })
    })
}

pub fn value(
    block: &SelectorBlock,
    vars: &Vars,
    read: impl FnOnce(&SelectorBlock) -> Option<String>,
) -> Option<String> {
    let raw = match &block.text {
        Some(text) => render(text, vars),
        None => read(block)?.trim().to_string(),
    };
    Some(apply_filters(&raw, &block.filters, vars))
}

/// Every field in order, later ones seeing the ones before. `None` for a row that is no release.
fn fields(
    def: &Definition,
    vars: &Vars,
    mut read: impl FnMut(&SelectorBlock, &Vars) -> Option<String>,
) -> Option<IndexMap<String, String>> {
    let mut vars = vars.clone();
    let mut fields: IndexMap<String, String> = IndexMap::new();
    for (key, block) in &def.search.fields {
        let (name, modifiers) = key.split_once('|').unwrap_or((key, ""));
        let optional =
            block.optional || modifiers.contains("optional") || ALWAYS_OPTIONAL.contains(&name);
        let found = value(block, &vars, |b| read(b, &vars));
        if found.is_none() && !optional {
            tracing::debug!(site = %def.name, field = name, "A row lacks a field");
            if REQUIRED.contains(&name) {
                return None;
            }
        }
        let mut found = found.unwrap_or_default();
        if optional && found.trim().is_empty() {
            found = block
                .default
                .as_ref()
                .map(|default| render(default, &vars))
                .unwrap_or_default();
        }
        if modifiers.contains("append") {
            let before = fields.get(name).cloned().unwrap_or_default();
            let between = if name == "category" { "," } else { "" };
            found = before + between + &found;
        }
        vars.set(format!("Result.{name}"), found.clone());
        fields.insert(name.to_string(), found);
    }
    let title = fields.get("title").filter(|t| !t.trim().is_empty())?;
    let filters = &def.search.rows.filters;
    if filters.iter().any(|f| f.name == "andmatch") {
        let text = format!("{title} {}", fields.get("description").map_or("", |d| d));
        if !holds_every_word(&text, &vars.text("Keywords")) {
            return None;
        }
    }
    Some(fields)
}

/// Some sites answer with whatever comes close.
fn holds_every_word(text: &str, keywords: &str) -> bool {
    let text = text.to_lowercase();
    keywords
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .all(|word| text.contains(word))
}

fn result(
    def: &Definition,
    fields: &IndexMap<String, String>,
    page: &Url,
) -> Option<CardigannResult> {
    let field = |name: &str| {
        fields
            .get(name)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
    };
    let link = |name: &str| field(name).map(|value| absolute(page, value));
    let number = |name: &str| field(name).and_then(parse_int);
    let kept = |names: &[&str]| -> HashMap<String, String> {
        names
            .iter()
            .filter_map(|name| Some((name.to_string(), field(name)?.to_string())))
            .collect()
    };

    let title = field("title")?.to_string();
    let (magnets, links): (Vec<String>, Vec<String>) = [
        link("download"),
        link("magnet").or_else(|| link("magneturl")),
    ]
    .into_iter()
    .flatten()
    .partition(|url| url.starts_with("magnet:"));
    let download_url = links.into_iter().next();
    let magnet_url = magnets.into_iter().next();
    let info_url = link("details").or_else(|| link("comments"));
    let info_hash = field("infohash").map(str::to_string);
    let category_ids = ["category", "categorydesc"]
        .into_iter()
        .filter_map(field)
        .map(|category| categories::from_site(def, category))
        .find(|ids| !ids.is_empty())
        .unwrap_or_default();
    let mut external_ids = kept(&["tmdbid", "tvdbid", "tvmazeid", "isbn"]);
    let imdb = field("imdbid").or_else(|| field("imdb"));
    if let Some(id) = imdb.and_then(imdb_id) {
        external_ids.insert("imdbid".to_string(), id);
    }
    let guid = field("guid")
        .map(str::to_string)
        .or_else(|| download_url.clone())
        .or_else(|| magnet_url.clone())
        .or_else(|| info_hash.clone())
        .unwrap_or_else(|| title.clone());

    Some(CardigannResult {
        title,
        download_url,
        magnet_url,
        size: field("size").and_then(parse_size).unwrap_or(0),
        seeders: number("seeders"),
        leechers: number("leechers"),
        publish_date: field("date")
            .and_then(|date| dates::normalize(date, Utc::now()))
            .unwrap_or_default(),
        info_hash,
        category_ids,
        info_url,
        guid,
        files: number("files"),
        grabs: number("grabs"),
        external_ids,
        extra: kept(&[
            "downloadvolumefactor",
            "uploadvolumefactor",
            "minimumratio",
            "minimumseedtime",
        ]),
    })
}

pub fn absolute(page: &Url, link: &str) -> String {
    page.join(link)
        .map_or_else(|_| link.to_string(), |url| url.to_string())
}

/// A size such as "1.5 GB", "1,024.5 MiB" or a plain number of bytes. A GB is 1024 MB, as
/// torrent sites count and Prowlarr reads them.
fn parse_size(s: &str) -> Option<i64> {
    let s = s.replace(',', "");
    if let Ok(bytes) = s.trim().parse::<i64>() {
        return Some(bytes);
    }
    let re = compiled(r"(?i)(\d+(?:\.\d+)?)\s*([kmgt]i?)?(?:b|o)")?;
    let caps = re.captures(s.as_str()).ok()??;
    let number: f64 = caps[1].parse().ok()?;
    let unit = caps.get(2).map_or("", |m| m.as_str()).to_lowercase();
    let power = match unit.chars().next() {
        Some('k') => 1,
        Some('m') => 2,
        Some('g') => 3,
        Some('t') => 4,
        _ => 0,
    };
    Some((number * 1024f64.powi(power)) as i64)
}

fn parse_int(s: &str) -> Option<i32> {
    let plain = s.replace(',', "");
    plain.trim().parse().ok().or_else(|| {
        let digits: String = plain.chars().filter(char::is_ascii_digit).collect();
        digits.parse().ok()
    })
}

fn imdb_id(s: &str) -> Option<String> {
    let re = compiled(r"tt\d{7,8}|\d+")?;
    let found = re.find(s).ok()??;
    Some(found.as_str().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_counts_are_read_as_sites_write_them() {
        for (text, bytes) in [
            ("1.5 GB", Some(1_610_612_736)),
            ("1,024.5 KB", Some(1_049_088)),
            ("1024", Some(1024)),
            ("1.2 GiB", Some(1_288_490_188)),
            ("700\u{a0}Mo", Some(734_003_200)),
            ("12 bytes", Some(12)),
            ("large", None),
        ] {
            assert_eq!(parse_size(text), bytes, "{text}");
        }
        assert_eq!(parse_int(" 1,234 "), Some(1234));
        assert_eq!(parse_int("1 234 times"), Some(1234));
        assert_eq!(parse_int("abc"), None);
    }
}
