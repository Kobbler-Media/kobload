//! The filters a definition runs an extracted value through, in order.

use base64::{prelude::BASE64_STANDARD, Engine};
use chrono::Utc;
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

use crate::dates;
use crate::definition::FilterDef;
use crate::encoding::encode;
use crate::pattern::{compiled, replace_all};
use crate::template::{render, Vars};

pub fn apply_filters(value: &str, filters: &[FilterDef], vars: &Vars) -> String {
    filters
        .iter()
        .fold(value.to_string(), |value, f| apply_filter(value, f, vars))
}

fn apply_filter(value: String, filter: &FilterDef, vars: &Vars) -> String {
    let args: Vec<String> = filter
        .args
        .as_list()
        .iter()
        .map(|arg| render(arg, vars))
        .collect();
    let arg = |i: usize| args.get(i).map_or("", String::as_str);
    match filter.name.as_str() {
        "regexp" => regexp(&value, arg(0)),
        "re_replace" if args.len() >= 2 => replace_all(&value, arg(0), arg(1)),
        "replace" if args.len() >= 2 => value.replace(arg(0), arg(1)),
        "split" => split(&value, arg(0), arg(1)),
        "trim" if args.is_empty() => value.trim().to_string(),
        "trim" => value.trim_matches(|c| arg(0).contains(c)).to_string(),
        "prepend" => format!("{}{value}", arg(0)),
        "append" => format!("{value}{}", arg(0)),
        "tolower" => value.to_lowercase(),
        "toupper" => value.to_uppercase(),
        "urlencode" => {
            url::form_urlencoded::byte_serialize(&encode(vars.encoding, &value)).collect()
        }
        "urldecode" => urldecode(&value),
        "base64encode" => BASE64_STANDARD.encode(encode(vars.encoding, &value)),
        "base64decode" => match BASE64_STANDARD.decode(value.trim()) {
            Ok(bytes) => vars.encoding.decode(&bytes).0.into_owned(),
            Err(_) => value,
        },
        "htmldecode" => html_decode(&value),
        "htmlencode" => value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;"),
        "dateparse" | "timeparse" => {
            dates::exact(&value, arg(0), Utc::now()).map_or(value, |date| date.to_rfc3339())
        }
        "timeago" | "reltime" | "fuzzytime" => {
            dates::fuzzy(&value, Utc::now()).map_or(value, |date| date.to_rfc3339())
        }
        "querystring" => querystring(&value, arg(0)),
        "validfilename" => value
            .chars()
            .map(|c| {
                if r#"<>:"/\|?*"#.contains(c) || c.is_control() {
                    '_'
                } else {
                    c
                }
            })
            .collect(),
        "diacritics" => value
            .nfd()
            .filter(|c| !is_combining_mark(*c))
            .nfc()
            .collect(),
        "validate" => validate(&value, arg(0)),
        "hexdump" | "strdump" => value,
        name => {
            tracing::warn!(filter = name, "Unusable filter in definition");
            value
        }
    }
}

fn regexp(value: &str, pattern: &str) -> String {
    let Some(re) = compiled(pattern) else {
        return value.to_string();
    };
    re.captures(value)
        .ok()
        .flatten()
        .and_then(|caps| caps.get(1).or(caps.get(0)))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default()
}

/// A negative index counts from the end.
fn split(value: &str, separator: &str, index: &str) -> String {
    let parts: Vec<&str> = if separator.is_empty() {
        value.split(' ').collect()
    } else {
        value.split(separator).collect()
    };
    let index: isize = index.parse().unwrap_or(0);
    let at = if index < 0 {
        parts.len().checked_sub(index.unsigned_abs())
    } else {
        Some(index.unsigned_abs())
    };
    at.and_then(|i| parts.get(i))
        .map_or_else(String::new, |part| part.trim().to_string())
}

fn urldecode(value: &str) -> String {
    let one_key = value.replace('&', "%26").replace('=', "%3D");
    url::form_urlencoded::parse(one_key.as_bytes())
        .next()
        .map_or_else(String::new, |(key, _)| key.into_owned())
}

fn querystring(value: &str, param: &str) -> String {
    let query = value.split_once('?').map_or("", |(_, query)| query);
    let query = query.split_once('#').map_or(query, |(query, _)| query);
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(key, _)| key == param)
        .map_or_else(String::new, |(_, value)| value.into_owned())
}

/// Keeps the words the site and the allowed list have in common.
fn validate(value: &str, allowed: &str) -> String {
    let words = |text: &str| -> Vec<String> {
        text.to_lowercase()
            .split([',', ' ', '/', ')', '(', '.', ';', '[', ']', '"', '|', ':'])
            .filter(|word| !word.is_empty())
            .map(str::to_string)
            .collect()
    };
    let allowed = words(allowed);
    let mut kept = words(value);
    kept.retain(|word| allowed.contains(word));
    kept.join(", ")
}

fn html_decode(value: &str) -> String {
    value
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}
