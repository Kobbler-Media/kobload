//! The Go-style templates of Cardigann definitions: `{{ .Variable }}`, `{{ if }}…{{ else }}…{{ end }}`,
//! `{{ range .Categories }}{{ . }}{{ end }}` and the functions `and`, `or`, `eq`, `ne`, `join` and
//! `re_replace`. Empty is false.

use std::collections::HashMap;

use encoding_rs::{Encoding, UTF_8};

use crate::encoding::encode;
use crate::pattern;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    List(Vec<String>),
}

impl Value {
    fn is_truthy(&self) -> bool {
        match self {
            Value::Text(s) => !s.is_empty(),
            Value::List(l) => !l.is_empty(),
        }
    }

    fn into_text(self) -> String {
        match self {
            Value::Text(s) => s,
            Value::List(l) => l.join(","),
        }
    }
}

const TRUE: &str = "True";

#[derive(Debug, Clone)]
pub struct Vars {
    values: HashMap<String, Value>,
    /// What the site writes its pages and reads its addresses in.
    pub encoding: &'static Encoding,
}

impl Default for Vars {
    fn default() -> Self {
        Self {
            values: HashMap::new(),
            encoding: UTF_8,
        }
    }
}

impl Vars {
    pub fn in_utf8(&self) -> Self {
        Self {
            encoding: UTF_8,
            ..self.clone()
        }
    }

    pub fn set(&mut self, name: impl Into<String>, value: impl Into<String>) {
        self.values.insert(name.into(), Value::Text(value.into()));
    }

    pub fn set_flag(&mut self, name: impl Into<String>, on: bool) {
        self.set(name, if on { TRUE } else { "" });
    }

    pub fn set_list(&mut self, name: impl Into<String>, values: Vec<String>) {
        self.values.insert(name.into(), Value::List(values));
    }

    pub fn text(&self, name: &str) -> String {
        self.get(name).into_text()
    }

    fn get(&self, name: &str) -> Value {
        match name {
            "True" => Value::Text(TRUE.to_string()),
            _ => self
                .values
                .get(name)
                .cloned()
                .unwrap_or_else(|| Value::Text(String::new())),
        }
    }
}

pub fn render(template: &str, vars: &Vars) -> String {
    render_with(template, vars, &|s| s)
}

/// For addresses: what the variables hold is escaped, the template around them is not.
pub fn render_url(template: &str, vars: &Vars) -> String {
    render_with(template, vars, &|s| {
        // A setting may hold a host with its port.
        url::form_urlencoded::byte_serialize(&encode(vars.encoding, &s))
            .collect::<String>()
            .replace("%3A", ":")
            .replace('+', "%20")
    })
}

type Escape<'a> = &'a dyn Fn(String) -> String;

fn render_with(template: &str, vars: &Vars, escape: Escape) -> String {
    if !template.contains("{{") {
        return template.to_string();
    }
    let pieces = split(template);
    let mut out = String::with_capacity(template.len());
    let mut at = 0;
    while at < pieces.len() {
        at = block(&pieces, at, vars, None, escape, Some(&mut out));
        // A stray else or end closes nothing.
        at += 1;
    }
    out
}

#[derive(Debug)]
enum Piece<'a> {
    Literal(&'a str),
    Expr(&'a str),
    If(&'a str),
    Range(&'a str),
    Else(Option<&'a str>),
    End,
}

fn split(template: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let Some(end) = rest[start..].find("}}").map(|e| start + e) else {
            break;
        };
        if start > 0 {
            pieces.push(Piece::Literal(&rest[..start]));
        }
        let expr = rest[start + 2..end].trim();
        let (word, args) = expr
            .split_once(char::is_whitespace)
            .map_or((expr, ""), |(w, a)| (w, a.trim()));
        pieces.push(match word {
            "if" => Piece::If(args),
            "range" => Piece::Range(args),
            "else" => Piece::Else(args.strip_prefix("if ").map(str::trim)),
            "end" => Piece::End,
            _ => Piece::Expr(expr),
        });
        rest = &rest[end + 2..];
    }
    if !rest.is_empty() {
        pieces.push(Piece::Literal(rest));
    }
    pieces
}

/// Writes pieces from `at` up to the else or end that closes this block, and returns where that
/// is. Without `out` it only finds the way there.
fn block(
    pieces: &[Piece],
    mut at: usize,
    vars: &Vars,
    item: Option<&str>,
    escape: Escape,
    mut out: Option<&mut String>,
) -> usize {
    while at < pieces.len() {
        match &pieces[at] {
            Piece::Else(_) | Piece::End => return at,
            Piece::Literal(text) => {
                if let Some(out) = out.as_deref_mut() {
                    out.push_str(text);
                }
            }
            Piece::Expr(expr) => {
                if let Some(out) = out.as_deref_mut() {
                    out.push_str(&escape(evaluate(expr, vars, item).into_text()));
                }
            }
            Piece::If(condition) => {
                let mut open = out.is_some() && evaluate(condition, vars, item).is_truthy();
                let mut done = open;
                loop {
                    let branch = out.as_deref_mut().filter(|_| open);
                    at = block(pieces, at + 1, vars, item, escape, branch);
                    let Some(Piece::Else(next)) = pieces.get(at) else {
                        break;
                    };
                    open = !done && next.is_none_or(|c| evaluate(c, vars, item).is_truthy());
                    done |= open;
                }
            }
            Piece::Range(list) => {
                let body = at + 1;
                let items = match evaluate(list, vars, item) {
                    Value::List(items) => items,
                    Value::Text(s) if s.is_empty() => Vec::new(),
                    Value::Text(s) => vec![s],
                };
                if let Some(out) = out.as_deref_mut() {
                    for item in &items {
                        block(pieces, body, vars, Some(item), escape, Some(out));
                    }
                }
                at = block(pieces, body, vars, item, escape, None);
                if let Some(Piece::Else(_)) = pieces.get(at) {
                    let branch = out.as_deref_mut().filter(|_| items.is_empty());
                    at = block(pieces, at + 1, vars, item, escape, branch);
                }
            }
        }
        at += 1;
    }
    at
}

fn evaluate(expr: &str, vars: &Vars, item: Option<&str>) -> Value {
    let args = arguments(expr);
    let value = |arg: &str| argument(arg, vars, item);
    let text = |arg: Option<&&str>| arg.map(|a| value(a).into_text()).unwrap_or_default();
    let flag = |on: bool| Value::Text(if on { TRUE } else { "" }.to_string());
    let Some((&function, rest)) = args.split_first() else {
        return Value::Text(String::new());
    };
    let pick = |stop_at: bool| {
        let mut last = Value::Text(String::new());
        for arg in rest {
            last = value(arg);
            if last.is_truthy() == stop_at {
                break;
            }
        }
        last
    };
    match function {
        "and" => pick(false),
        "or" => pick(true),
        "eq" => flag(text(rest.first()) == text(rest.get(1))),
        "ne" => flag(text(rest.first()) != text(rest.get(1))),
        "join" => {
            let separator = text(rest.get(1));
            match rest.first().map(|a| value(a)) {
                Some(Value::List(items)) => Value::Text(items.join(&separator)),
                other => other.unwrap_or_else(|| Value::Text(String::new())),
            }
        }
        "re_replace" => Value::Text(pattern::replace_all(
            &text(rest.first()),
            &text(rest.get(1)),
            &text(rest.get(2)),
        )),
        _ => value(function),
    }
}

fn argument(arg: &str, vars: &Vars, item: Option<&str>) -> Value {
    if let Some(inner) = arg.strip_prefix('(').and_then(|a| a.strip_suffix(')')) {
        return evaluate(inner, vars, item);
    }
    if let Some(literal) = arg.strip_prefix('"').and_then(|a| a.strip_suffix('"')) {
        return Value::Text(literal.to_string());
    }
    match arg.strip_prefix('.') {
        Some("") => Value::Text(item.unwrap_or_default().to_string()),
        Some(name) => vars.get(name),
        None => Value::Text(arg.to_string()),
    }
}

fn arguments(expr: &str) -> Vec<&str> {
    let mut args = Vec::new();
    let (mut depth, mut quoted, mut start) = (0u32, false, None);
    for (i, c) in expr.char_indices() {
        if c.is_whitespace() && !quoted && depth == 0 {
            if let Some(from) = start.take() {
                args.push(&expr[from..i]);
            }
            continue;
        }
        start.get_or_insert(i);
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    if let Some(from) = start {
        args.push(&expr[from..]);
    }
    args
}
