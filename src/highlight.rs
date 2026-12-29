//! Splits a line into coloured parts. Unlike `lex`, it accepts unfinished input and keeps every character.

use crate::functions;
use crate::lexer::{ends_number, ident_part, ident_start, normalize};
use crate::value::unit_bytes;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Number,
    Unit,
    Variable,
    Constant,
    Function,
    Line,
    Text,
    Operator,
    Comment,
    Space,
}

/// The name a line defines, as in `a = 1` or `f(x) = 2x`.
pub fn defined_name(source: &str) -> Option<String> {
    let chars: Vec<char> = source.trim_start().chars().map(normalize).collect();
    let end = chars.iter().position(|c| !ident_part(*c)).unwrap_or(chars.len());
    let mut rest = chars[end..].iter().copied().filter(|c| *c != ' ').peekable();
    if rest.peek() == Some(&'(') {
        rest.by_ref().find(|c| *c == ')');
    }
    let assigns = rest.next() == Some('=') && rest.next() != Some('=');
    (assigns && ident_start(*chars.first()?)).then(|| chars[..end].iter().collect())
}

/// `names` are the variables and functions of the sheet, which win over units: `2m` is `2 * m` once `m` exists.
pub fn highlight(source: &str, names: &HashSet<String>) -> Vec<(Kind, String)> {
    let raw: Vec<char> = source.chars().collect();
    let chars: Vec<char> = raw.iter().map(|c| normalize(*c)).collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let mut parts: Vec<(Kind, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    // The last part that is not a space, and whether it can end a value.
    let (mut previous, mut value) = (Kind::Space, false);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let word_end = |from: usize| (from..chars.len()).find(|j| !ident_part(chars[*j])).unwrap_or(chars.len());
        let (kind, end) = if c == ' ' {
            (Kind::Space, i + 1)
        } else if c == '#' {
            (Kind::Comment, chars.len())
        } else if c.is_ascii_digit() || (c == '.' && at(i + 1).is_ascii_digit()) {
            (Kind::Number, ends_number(&chars, i))
        } else if c == '"' || c == '\'' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != c {
                j += if raw[j] == '\\' { 2 } else { 1 };
            }
            (Kind::Text, (j + 1).min(chars.len()))
        } else if c == '$' {
            let digits = (i + 1..chars.len()).find(|j| !chars[*j].is_ascii_digit()).unwrap_or(chars.len());
            (Kind::Line, if at(i + 1) == '?' { i + 2 } else { digits })
        } else if ident_start(c) {
            let end = word_end(i);
            let next = (end..chars.len()).find(|j| chars[*j] != ' ').map_or('\0', |j| chars[j]);
            let name: String = chars[i..end].iter().collect();
            let property = i > 0 && chars[i - 1] == '.';
            let defined = names.contains(&name) || seen.contains(&name);
            let times = matches!(c, 'x' | 'X') && value && !property && (at(i + 1).is_ascii_digit() || (end == i + 1 && (ident_start(next) || next.is_ascii_digit() || matches!(next, '(' | '$' | '"' | '\'' | '~' | '.'))));
            if times {
                (Kind::Operator, i + 1)
            } else if next == '(' || (property && (functions::exists(&name) || unit_bytes(&name).is_some())) {
                (Kind::Function, end)
            } else if previous == Kind::Number && !defined && unit_bytes(&name).is_some() {
                (Kind::Unit, end)
            } else if !defined && matches!(name.to_lowercase().as_str(), "pi" | "π" | "e" | "tau" | "true" | "false") {
                (Kind::Constant, end)
            } else {
                seen.insert(name);
                (Kind::Variable, end)
            }
        } else {
            (Kind::Operator, i + 1)
        };
        if kind != Kind::Space {
            previous = kind;
            value = kind != Kind::Operator || matches!(c, ')' | '!' | '%' | '°');
        }
        let text: String = raw[i..end].iter().collect();
        match parts.last_mut() {
            Some((last, joined)) if *last == kind => joined.push_str(&text),
            _ => parts.push((kind, text)),
        }
        i = end;
    }
    parts
}
