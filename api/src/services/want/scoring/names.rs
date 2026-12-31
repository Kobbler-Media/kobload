//! Telling the title in a release name from the ones that only contain it.

use std::sync::LazyLock;

use kob_normalize::{canonical, titles_similar};
use nats_jobs::TvParsed;
use regex::Regex;

/// A bracketed tag, or one left open by where the title was cut: "[Cap".
static TAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[[^\[\]]*(?:\]|$)|【[^】]*(?:】|$)").unwrap());

const COUNTRIES: &[&str] = &["us", "usa", "uk", "au", "nz", "ca"];

/// The whole of a parsed title, then each title in it when it joins two:
/// "Dao AKA The Blade", "Przylądek strachu / Cape Fear", "水晶湖 Crystal Lake".
pub(super) fn named_titles(parsed: &str) -> Vec<String> {
    let untagged = TAG_RE.replace_all(parsed, " ");
    let joined = untagged.split('/').flat_map(|side| {
        side.split(|c: char| c.is_whitespace() || "._-()\"".contains(c))
            .filter(|word| word.is_ascii() || is_latin(word))
            .collect::<Vec<_>>()
            .split(|word| word.eq_ignore_ascii_case("aka"))
            .map(|words| words.join(" ").trim().to_string())
            .collect::<Vec<_>>()
    });
    std::iter::once(parsed.to_string())
        .chain(joined.filter(|title| !title.is_empty()))
        .collect()
}

fn is_latin(word: &str) -> bool {
    canonical(word).bytes().any(|b| b.is_ascii_alphanumeric())
}

/// Whether a release's show name is the wanted show's. Unlike a film's, it may end in a
/// year or a country, but any other word makes it another show: "Cross of Fire" is not
/// "Cross", nor "Dexter New Blood" "Dexter". Without an episode or season to end it, the
/// name still has the rest of the release in it, so words after it say nothing.
pub(super) fn is_show(wanted: &str, tv: &TvParsed) -> bool {
    let ends = tv.season.is_some() || !tv.episodes.is_empty() || tv.absolute_episode.is_some();
    named_titles(&tv.show_name)
        .iter()
        .any(|name| titles_similar(wanted, name) && !(ends && adds_words(wanted, name)))
}

fn adds_words(wanted: &str, parsed: &str) -> bool {
    let (wanted, parsed) = (canonical(wanted), canonical(parsed));
    let run_together = wanted.replace(' ', "");
    let known: Vec<&str> = wanted.split(' ').collect();
    let words: Vec<&str> = parsed.split(' ').collect();
    let holds_all = known
        .iter()
        .all(|w| matches!(*w, "the" | "a" | "an") || words.contains(w));
    holds_all
        && words.iter().any(|w| {
            w.len() > 1
                && !matches!(*w, "the" | "an" | "and")
                && !known.contains(w)
                && !run_together.contains(w)
                && !COUNTRIES.contains(w)
                && !w.bytes().all(|b| b.is_ascii_digit())
        })
}
