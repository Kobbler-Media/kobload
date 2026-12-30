//! Reading fields out of JSON answers: `data.items`, `$[0].id`, `..title` for the object above, and
//! conditions such as `:has(username:contains(ann))`.

use serde_json::Value;

use crate::definition::{RowsDef, SelectorBlock};
use crate::template::{render, Vars};

/// One result, and the object it was nested in when a row holds several.
pub struct Row<'a> {
    item: &'a Value,
    parent: Option<&'a Value>,
}

impl Row<'_> {
    pub fn read(&self, block: &SelectorBlock, vars: &Vars) -> Option<String> {
        let selector = render(block.selector.as_deref()?, vars);
        let (from, selector) = match selector.strip_prefix("..") {
            Some(rest) => (self.parent.unwrap_or(self.item), rest),
            None => (self.item, selector.as_str()),
        };
        let value = select(from, selector)?;
        if !meets(value, &conditions(selector)) {
            return None;
        }
        let value = as_text(value)?;
        match &block.case {
            Some(cases) => cases
                .iter()
                .find(|(key, _)| key.as_str() == "*" || key.eq_ignore_ascii_case(value.trim()))
                .map(|(_, value)| render(value, vars)),
            None => Some(value),
        }
    }
}

pub fn read(json: &Value, block: &SelectorBlock, vars: &Vars) -> Option<String> {
    Row {
        item: json,
        parent: None,
    }
    .read(block, vars)
}

pub fn rows<'a>(json: &'a Value, def: &RowsDef, vars: &Vars) -> Result<Vec<Row<'a>>, String> {
    let selector = render(&def.selector, vars);
    let items = match select(json, &selector) {
        Some(Value::Array(items)) => items.iter().collect::<Vec<_>>(),
        Some(Value::Object(map)) => map.values().collect(),
        Some(Value::Null) => Vec::new(),
        None if def.missing_attribute_equals_no_results => Vec::new(),
        _ => return Err(format!("no list at '{selector}' in the answer")),
    };
    let conditions = conditions(&selector);
    let mut rows = Vec::new();
    for parent in items.into_iter().filter(|item| meets(item, &conditions)) {
        let item = match &def.attribute {
            Some(attribute) => match select(parent, attribute) {
                Some(item) if !item.is_null() => item,
                _ => continue,
            },
            None => parent,
        };
        let parent = def.attribute.is_some().then_some(parent);
        match item {
            Value::Array(items) if def.multiple => {
                rows.extend(items.iter().map(|item| Row { item, parent }));
            }
            _ => rows.push(Row { item, parent }),
        }
    }
    Ok(rows)
}

fn select<'a>(from: &'a Value, selector: &str) -> Option<&'a Value> {
    let path = &selector[..condition_start(selector).unwrap_or(selector.len())];
    path.trim()
        .trim_start_matches('$')
        .split(['.', '[', ']'])
        .filter(|part| !part.is_empty())
        .try_fold(from, |value, part| match value {
            Value::Array(items) => items.get(part.parse::<usize>().ok()?),
            _ => value.get(part.trim_matches(['\'', '"'])),
        })
}

enum Condition<'a> {
    Has(&'a str),
    Not(&'a str),
    Contains(&'a str),
}

fn condition_start(selector: &str) -> Option<usize> {
    [":has(", ":not(", ":contains("]
        .iter()
        .filter_map(|name| selector.find(name))
        .min()
}

fn conditions(selector: &str) -> Vec<Condition<'_>> {
    let mut found = Vec::new();
    let mut rest = condition_start(selector).map_or("", |at| &selector[at..]);
    while let Some((name, tail)) = rest.strip_prefix(':').and_then(|r| r.split_once('(')) {
        let mut depth = 1;
        let end = tail.char_indices().find_map(|(i, c)| {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            (depth == 0).then_some(i)
        });
        let Some(end) = end else { break };
        let inner = tail[..end].trim();
        match name {
            "has" => found.push(Condition::Has(inner)),
            "not" => found.push(Condition::Not(inner)),
            "contains" => found.push(Condition::Contains(inner.trim_matches(['\'', '"']))),
            _ => {}
        }
        rest = tail[end + 1..].trim_start();
    }
    found
}

fn meets(value: &Value, wanted: &[Condition]) -> bool {
    let holds =
        |selector: &str| select(value, selector).is_some_and(|v| meets(v, &conditions(selector)));
    wanted.iter().all(|condition| match condition {
        Condition::Has(selector) => holds(selector),
        Condition::Not(selector) => !holds(selector),
        Condition::Contains(text) => as_text(value).is_some_and(|value| value.contains(text)),
    })
}

fn as_text(value: &Value) -> Option<String> {
    Some(match value {
        Value::Null => return None,
        Value::String(s) => s.clone(),
        // Definitions compare against .NET's spelling.
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Array(items) => items
            .iter()
            .filter_map(as_text)
            .collect::<Vec<_>>()
            .join(","),
        other => other.to_string(),
    })
}
