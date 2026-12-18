use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Movie,
    Tv,
    Sport,
    Book,
    Audiobook,
    Music,
    Game,
    Software,
    Other,
}

impl Kind {
    /// From a stored `media_kind` (the release parser's names, plus older singular ones).
    pub fn from_media_kind(media_kind: &str) -> Self {
        match media_kind {
            "movies" | "movie" => Self::Movie,
            "tv" => Self::Tv,
            "sports" | "sport" => Self::Sport,
            "ebooks" | "ebook" | "books" | "book" => Self::Book,
            "audiobooks" | "audiobook" => Self::Audiobook,
            "music" => Self::Music,
            "games" | "game" => Self::Game,
            "software" => Self::Software,
            _ => Self::Other,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "movie" => Self::Movie,
            "tv" => Self::Tv,
            "sport" => Self::Sport,
            "book" => Self::Book,
            "audiobook" => Self::Audiobook,
            "music" => Self::Music,
            "game" => Self::Game,
            "software" => Self::Software,
            "other" => Self::Other,
            _ => return None,
        })
    }

    /// The `media_kind` values stored for this kind; empty for `Other`.
    pub fn media_kinds(self) -> &'static [&'static str] {
        match self {
            Self::Movie => &["movies", "movie"],
            Self::Tv => &["tv"],
            Self::Sport => &["sports", "sport"],
            Self::Book => &["ebooks", "ebook", "books", "book"],
            Self::Audiobook => &["audiobooks", "audiobook"],
            Self::Music => &["music"],
            Self::Game => &["games", "game"],
            Self::Software => &["software"],
            Self::Other => &[],
        }
    }

    /// The release parser's name for this kind.
    pub fn parser_kind(self) -> &'static str {
        match self {
            Self::Movie => "movies",
            Self::Tv => "tv",
            Self::Sport => "sports",
            Self::Book => "ebooks",
            Self::Audiobook => "audiobooks",
            Self::Music => "music",
            Self::Game => "games",
            Self::Software => "software",
            Self::Other => "unknown",
        }
    }

    pub fn noun(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Tv => "show",
            Self::Sport => "sports event",
            Self::Book => "book",
            Self::Audiobook => "audiobook",
            Self::Music => "album",
            Self::Game => "game",
            Self::Software => "program",
            Self::Other => "download",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Ok,
    Warn,
    Err,
    Live,
    Neutral,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pill {
    pub label: String,
    pub tone: Tone,
}

impl Pill {
    pub fn new(label: impl Into<String>, tone: Tone) -> Self {
        Self {
            label: label.into(),
            tone,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    pub label: String,
    pub href: String,
}

impl Link {
    pub fn new(label: impl Into<String>, href: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            href: href.into(),
        }
    }

    pub fn download(label: impl Into<String>, id: uuid::Uuid) -> Self {
        Self::new(label, format!("/downloads/{id}"))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Note {
    pub text: String,
    pub tone: Tone,
}

/// One score scale for every response: a release's match (0 to 1) plus its quality bonus
/// (about 0 to 1) shown out of 100.
pub fn score_100(match_score: Option<f64>, quality_score: Option<f64>) -> Option<u8> {
    if match_score.is_none() && quality_score.is_none() {
        return None;
    }
    let total = match_score.unwrap_or(0.0) + quality_score.unwrap_or(0.0);
    Some(total_score_100(total))
}

pub fn total_score_100(total: f64) -> u8 {
    if !total.is_finite() {
        return 0;
    }
    (total / 2.0 * 100.0).round().clamp(0.0, 100.0) as u8
}
