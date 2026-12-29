//! Reading fields out of HTML with the jQuery-flavoured selectors definitions use.

use std::collections::HashMap;

use dom_query::{Document, Matcher, NodeRef, Selection};

use crate::definition::SelectorBlock;
use crate::pattern;
use crate::template::{render, Vars};

/// Selectors, compiled once per page: every row asks the same ones.
#[derive(Default)]
pub struct Matchers(HashMap<String, Option<Matcher>>);

impl Matchers {
    pub fn get(&mut self, selector: &str) -> Option<&Matcher> {
        if !self.0.contains_key(selector) {
            let matcher = Matcher::new(&quote_contains(selector))
                .inspect_err(|_| tracing::warn!(selector, "Unusable selector in definition"))
                .ok();
            self.0.insert(selector.to_string(), matcher);
        }
        self.0.get(selector)?.as_ref()
    }
}

/// jQuery takes `:contains(any text)`; the CSS parser wants it quoted.
fn quote_contains(selector: &str) -> String {
    pattern::replace_all(
        selector,
        r#":contains\(\s*([^"'\s)][^)]*)\)"#,
        ":contains(\"$1\")",
    )
}

/// `:root` looks at the whole page rather than inside `node`.
fn find<'a>(node: NodeRef<'a>, selector: &str, matchers: &mut Matchers) -> Option<NodeRef<'a>> {
    let (node, selector) = match selector.trim().strip_prefix(":root") {
        Some(rest) => {
            let root = node.ancestors_it(None).filter(NodeRef::is_element).last();
            (root.unwrap_or(node), rest.trim())
        }
        None => (node, selector.trim()),
    };
    if selector.is_empty() {
        return Some(node);
    }
    let matcher = matchers.get(selector)?;
    if node.is_match(matcher) {
        return Some(node);
    }
    Selection::from(node)
        .select_single_matcher(matcher)
        .nodes()
        .first()
        .copied()
}

pub fn read(
    node: NodeRef<'_>,
    block: &SelectorBlock,
    vars: &Vars,
    matchers: &mut Matchers,
) -> Option<String> {
    let found = match &block.selector {
        Some(selector) => find(node, &render(selector, vars), matchers)?,
        None => node,
    };
    if let Some(remove) = &block.remove {
        Selection::from(found)
            .select_matcher(matchers.get(remove)?)
            .remove();
    }
    if let Some(cases) = &block.case {
        return cases
            .iter()
            .find(|(selector, _)| find(found, selector, matchers).is_some())
            .map(|(_, value)| render(value, vars));
    }
    match &block.attribute {
        Some(attribute) => found.attr(attribute).map(|value| value.to_string()),
        None => Some(found.text().to_string()),
    }
}

/// The rows of a page, each with the ones that belong to it folded in.
pub fn rows<'a>(document: &'a Document, matcher: &Matcher, after: usize) -> Vec<NodeRef<'a>> {
    let rows = document.select_matcher(matcher).nodes().to_vec();
    if after == 0 {
        return rows;
    }
    let matched: std::collections::HashSet<_> = rows.iter().map(|row| row.id).collect();
    let mut merged = Vec::new();
    let mut taken = std::collections::HashSet::new();
    for row in rows {
        if taken.contains(&row.id) {
            continue;
        }
        let following: Vec<_> =
            std::iter::successors(row.next_element_sibling(), NodeRef::next_element_sibling)
                .take(after)
                .collect();
        for next in following {
            if matched.contains(&next.id) {
                taken.insert(next.id);
            }
            for child in next.children() {
                row.append_child(&child);
            }
        }
        merged.push(row);
    }
    merged
}

/// Some sites write the date once, above the rows it covers.
pub fn date_header(
    row: NodeRef<'_>,
    block: &SelectorBlock,
    vars: &Vars,
    matchers: &mut Matchers,
) -> Option<String> {
    std::iter::successors(Some(row), |node| {
        node.prev_element_sibling()
            .or_else(|| node.parent()?.prev_element_sibling())
    })
    .skip(1)
    .find_map(|node| read(node, block, vars, matchers))
}
