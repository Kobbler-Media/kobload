//! Regexes written in indexer definitions, compiled once: a filter runs for every row of every
//! search, and compiling costs far more than matching. Definitions are written for .NET, whose
//! syntax differs in lookaround (hence fancy-regex), Unicode block names and replacements.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use fancy_regex::{Captures, Regex};

/// `None` marks a pattern that does not compile. Holds only what the loaded definitions say,
/// so it does not grow with use.
static COMPILED: LazyLock<RwLock<HashMap<String, Option<Arc<Regex>>>>> =
    LazyLock::new(RwLock::default);

const DOTNET_BLOCKS: [(&str, &str); 3] = [
    (r"\p{IsCJKUnifiedIdeographs}", r"\x{4E00}-\x{9FFF}"),
    (r"\p{IsCyrillic}", r"\x{0400}-\x{04FF}"),
    (r"\p{IsHebrew}", r"\x{0590}-\x{05FF}"),
];

pub fn compiled(pattern: &str) -> Option<Arc<Regex>> {
    let held = COMPILED
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(pattern)
        .cloned();
    held.unwrap_or_else(|| {
        let mut source = with_plain_classes(pattern);
        for (block, range) in DOTNET_BLOCKS {
            source = source.replace(block, range);
        }
        let re = Regex::new(&source)
            .inspect_err(|error| tracing::warn!(pattern, %error, "Unusable pattern in definition"))
            .ok()
            .map(Arc::new);
        COMPILED
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(pattern.to_string(), re.clone());
        re
    })
}

/// In a .NET character class `[`, `&&` and `~~` are plain characters, as is a `-` after `\s`.
fn with_plain_classes(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let (mut in_class, mut first, mut after_set) = (false, false, false);
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        let was_after_set = std::mem::take(&mut after_set);
        let was_first = std::mem::take(&mut first);
        match c {
            '\\' => {
                out.push(c);
                if let Some(next) = chars.next() {
                    out.push(next);
                    after_set = "sSwWdD".contains(next);
                }
                continue;
            }
            '[' if !in_class => (in_class, first) = (true, true),
            '^' if was_first => first = true,
            ']' if in_class && !was_first => in_class = false,
            '[' | ']' | '&' | '~' if in_class => out.push('\\'),
            '-' if in_class && was_after_set => out.push('\\'),
            _ => {}
        }
        out.push(c);
    }
    out
}

/// A pattern that does not compile leaves the text as it was.
pub fn replace_all(text: &str, pattern: &str, replacement: &str) -> String {
    let Some(re) = compiled(pattern) else {
        return text.to_string();
    };
    re.try_replacen(text, 0, |caps: &Captures<str>| expand(replacement, caps))
        .map_or_else(|_| text.to_string(), |replaced| replaced.into_owned())
}

/// In .NET `$1S01` is group 1 then "S01"; Rust would read a group named "1S01".
fn expand(replacement: &str, caps: &Captures<str>) -> String {
    let group = |name: &str| match name.parse::<usize>() {
        Ok(n) => caps.get(n),
        Err(_) => caps.name(name),
    };
    let mut out = String::with_capacity(replacement.len());
    let mut rest = replacement;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix('$') {
            out.push('$');
            rest = after;
            continue;
        }
        if let Some(after) = rest.strip_prefix('&') {
            out.push_str(caps.get(0).map_or("", |m| m.as_str()));
            rest = after;
            continue;
        }
        if let Some((name, after)) = rest.strip_prefix('{').and_then(|r| r.split_once('}')) {
            out.push_str(group(name).map_or("", |m| m.as_str()));
            rest = after;
            continue;
        }
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let known = (1..=digits)
            .rev()
            .find(|&n| rest[..n].parse::<usize>().is_ok_and(|g| g < caps.len()));
        match known {
            Some(n) => {
                out.push_str(group(&rest[..n]).map_or("", |m| m.as_str()));
                rest = &rest[n..];
            }
            None => out.push('$'),
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_answers_the_same_the_second_time() {
        for _ in 0..2 {
            assert!(compiled(r"^a(\d+)$").unwrap().is_match("a12").unwrap());
            assert!(compiled("(unclosed").is_none());
        }
    }

    #[test]
    fn replacements_follow_dotnet() {
        for (text, pattern, replacement, expected) in [
            ("Show 2", r"(\w+) (\d)", "$1 S0$2E01", "Show S02E01"),
            ("ab", "(a)(b)", "$2$1$0$$", "baab$"),
            ("ab", "(a)(b)", "$10", "a0"),
            ("ab", "(?<x>a)b", "${x}!", "a!"),
            ("ab", "a", "$9", "$9b"),
            ("S1 x", r"S(\d)(?! y)", "S0$1", "S01 x"),
            ("漢字abc", r"[\p{IsCJKUnifiedIdeographs}]+", ".", ".abc"),
            ("a[b]&c", r"[\[&&[\]]", ".", "a.b..c"),
            ("a]b", r"[^]a]", ".", "a]."),
            ("[x]", r"\[(\w)\]", "$1", "x"),
        ] {
            assert_eq!(replace_all(text, pattern, replacement), expected);
        }
    }
}
