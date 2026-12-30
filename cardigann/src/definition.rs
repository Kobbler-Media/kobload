//! YAML definition types matching Prowlarr/Jackett Cardigann format.

use indexmap::IndexMap;
use serde::{de, Deserialize, Deserializer};
use std::collections::HashMap;
use std::fmt;

pub type IndexInputs = IndexMap<String, YamlString>;

/// Top-level Cardigann YAML definition.
#[derive(Debug, Clone, Deserialize)]
pub struct Definition {
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub language: Option<String>,
    #[serde(rename = "type")]
    pub site_type: Option<String>,
    pub encoding: Option<String>,
    #[serde(default)]
    pub links: Vec<String>,
    #[serde(default)]
    pub legacylinks: Vec<String>,
    #[serde(default)]
    pub caps: Caps,
    pub login: Option<Login>,
    pub search: SearchDef,
    #[serde(default)]
    pub settings: Vec<SettingDef>,
    pub download: Option<DownloadDef>,
    pub followredirect: Option<bool>,
    pub testlinktorrent: Option<bool>,
    /// Seconds the site wants between requests.
    #[serde(rename = "requestDelay")]
    pub request_delay: Option<f64>,
}

/// Capabilities section.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Caps {
    #[serde(default)]
    pub categorymappings: Vec<CategoryMapping>,
    #[serde(default)]
    pub categories: HashMap<String, String>,
    #[serde(default)]
    pub modes: HashMap<String, Vec<String>>,
    pub allowrawsearch: Option<bool>,
    pub allowtvsearchimdb: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CategoryMapping {
    pub id: YamlString,
    pub cat: Option<String>,
    pub desc: Option<String>,
    #[serde(default)]
    pub default: bool,
}

/// Login configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct Login {
    pub path: Option<String>,
    #[serde(rename = "method")]
    pub method: Option<String>,
    pub cookie: Option<String>,
    #[serde(default)]
    pub inputs: IndexInputs,
    #[serde(default)]
    pub error: Vec<ErrorBlock>,
    pub test: Option<LoginTest>,
    pub form: Option<String>,
    pub captcha: Option<CaptchaDef>,
    pub submitpath: Option<String>,
    /// Sent with every request from the start.
    #[serde(default)]
    pub cookies: Vec<String>,
    /// Instead of the ones searches send.
    pub headers: Option<HashMap<String, StringOrVec>>,
    /// The names in `inputs` are selectors for the fields to fill.
    #[serde(default)]
    pub selectors: bool,
    /// Read from the login page: tokens and the like.
    #[serde(default)]
    pub selectorinputs: IndexMap<String, SelectorBlock>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LoginTest {
    pub path: String,
    pub selector: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CaptchaDef {
    #[serde(rename = "type")]
    pub captcha_type: Option<String>,
    pub selector: Option<String>,
    pub input: Option<String>,
}

/// Search definition.
#[derive(Debug, Clone, Deserialize)]
pub struct SearchDef {
    pub path: Option<String>,
    #[serde(default)]
    pub paths: Vec<SearchPathDef>,
    pub method: Option<String>,
    #[serde(default)]
    pub inputs: IndexInputs,
    #[serde(default, rename = "allowEmptyInputs")]
    pub allow_empty_inputs: bool,
    pub rows: RowsDef,
    /// In file order: a field may use the ones above it.
    #[serde(default)]
    pub fields: IndexMap<String, SelectorBlock>,
    #[serde(default)]
    pub headers: HashMap<String, StringOrVec>,
    #[serde(default)]
    pub keywordsfilters: Vec<FilterDef>,
    #[serde(default)]
    pub error: Vec<ErrorBlock>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SearchPathDef {
    #[serde(default)]
    pub path: String,
    /// The site's own category ids; a leading `!` means every category but these.
    #[serde(default)]
    pub categories: Vec<YamlString>,
    pub method: Option<String>,
    #[serde(default)]
    pub inputs: IndexInputs,
    pub inheritinputs: Option<bool>,
    #[serde(default)]
    pub response: ResponseDef,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ResponseDef {
    #[serde(rename = "type")]
    pub response_type: Option<String>,
    #[serde(rename = "noResultsMessage")]
    pub no_results_message: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RowsDef {
    pub selector: String,
    /// How many following rows belong to each matched one.
    pub after: Option<usize>,
    #[serde(default)]
    pub filters: Vec<FilterDef>,
    pub attribute: Option<String>,
    pub count: Option<SelectorBlock>,
    pub dateheaders: Option<SelectorBlock>,
    #[serde(default)]
    pub multiple: bool,
    #[serde(default, rename = "missingAttributeEqualsNoResults")]
    pub missing_attribute_equals_no_results: bool,
}

/// What to read out of a page, a row or a JSON object.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SelectorBlock {
    pub selector: Option<String>,
    pub text: Option<YamlString>,
    pub attribute: Option<String>,
    #[serde(default)]
    pub filters: Vec<FilterDef>,
    #[serde(default)]
    pub optional: bool,
    pub case: Option<IndexMap<YamlString, YamlString>>,
    pub remove: Option<String>,
    pub default: Option<YamlString>,
}

/// A page element that means the site refused.
#[derive(Debug, Clone, Deserialize)]
pub struct ErrorBlock {
    pub selector: Option<String>,
    pub message: Option<SelectorBlock>,
}

/// Filter definition (used in field extraction pipeline).
#[derive(Debug, Clone, Deserialize)]
pub struct FilterDef {
    pub name: String,
    #[serde(default)]
    pub args: FilterArgs,
}

/// Filter arguments — either a single string or a list.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(untagged)]
pub enum FilterArgs {
    Single(YamlString),
    List(Vec<YamlString>),
    #[default]
    None,
}

impl FilterArgs {
    pub fn as_str(&self) -> &str {
        match self {
            FilterArgs::Single(s) => s.as_str(),
            FilterArgs::List(v) => v.first().map(|s| s.as_str()).unwrap_or(""),
            FilterArgs::None => "",
        }
    }

    pub fn as_list(&self) -> Vec<&str> {
        match self {
            FilterArgs::Single(s) => vec![s.as_str()],
            FilterArgs::List(v) => v.iter().map(|s| s.as_str()).collect(),
            FilterArgs::None => vec![],
        }
    }
}

/// A string or array of strings — coerces to a single string.
/// Used for HTTP headers where values can be `"foo"` or `["foo"]`.
#[derive(Debug, Clone)]
pub enum StringOrVec {
    Single(String),
    List(Vec<String>),
}

impl StringOrVec {
    pub fn as_str(&self) -> &str {
        match self {
            StringOrVec::Single(s) => s,
            StringOrVec::List(v) => v.first().map(|s| s.as_str()).unwrap_or(""),
        }
    }
}

impl<'de> Deserialize<'de> for StringOrVec {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl<'de> de::Visitor<'de> for Visitor {
            type Value = StringOrVec;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                write!(f, "a string or array of strings")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<StringOrVec, E> {
                Ok(StringOrVec::Single(v.to_string()))
            }
            fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<StringOrVec, A::Error> {
                let mut v = Vec::new();
                while let Some(s) = seq.next_element::<String>()? {
                    v.push(s);
                }
                Ok(StringOrVec::List(v))
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

/// A YAML scalar (string, integer, float, bool) coerced to String.
/// Used throughout definitions where values can be strings or numbers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct YamlString(pub String);

impl YamlString {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::ops::Deref for YamlString {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for YamlString {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl<'de> de::Visitor<'de> for Visitor {
            type Value = YamlString;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                write!(f, "a string, number, or boolean")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<YamlString, E> {
                Ok(YamlString(v.to_string()))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<YamlString, E> {
                Ok(YamlString(v.to_string()))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<YamlString, E> {
                Ok(YamlString(v.to_string()))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<YamlString, E> {
                Ok(YamlString(v.to_string()))
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<YamlString, E> {
                Ok(YamlString(v.to_string()))
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

/// Settings definition for user-configurable fields.
#[derive(Debug, Clone, Deserialize)]
pub struct SettingDef {
    pub name: String,
    #[serde(rename = "type")]
    pub setting_type: String,
    pub label: Option<String>,
    pub default: Option<YamlString>,
    pub options: Option<HashMap<String, String>>,
}

impl SettingDef {
    /// Returns a human-readable description for well-known info setting types
    /// that don't carry their own label/default text. These are part of the
    /// Cardigann/Prowlarr definition spec.
    pub fn info_description(&self) -> Option<&'static str> {
        match self.setting_type.as_str() {
            "info_flaresolverr" => Some(
                "This site is behind a Cloudflare browser check. Set up a solver under \
                 Settings, Where we look, to reach it.",
            ),
            "info_cookie" => Some(
                "This indexer requires browser cookies for authentication. \
                 Extract cookies from your browser after logging in.",
            ),
            "info_useragent" => {
                Some("This indexer requires a browser User-Agent header for access.")
            }
            "info_category_8000" => {
                Some("This indexer uses category 8000+ for site-specific categories.")
            }
            _ => None,
        }
    }
}

/// How to get from a result's link to its torrent.
#[derive(Debug, Clone, Deserialize)]
pub struct DownloadDef {
    /// How to ask for the torrent itself.
    pub method: Option<String>,
    /// In place of the search's.
    pub headers: Option<HashMap<String, StringOrVec>>,
    #[serde(default)]
    pub selectors: Vec<SelectorBlock>,
    pub before: Option<DownloadBeforeDef>,
    pub infohash: Option<InfoHashDef>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DownloadBeforeDef {
    pub path: Option<String>,
    pub method: Option<String>,
    #[serde(default)]
    pub inputs: IndexInputs,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InfoHashDef {
    pub hash: SelectorBlock,
    pub title: Option<SelectorBlock>,
}
