//! Lines of the calculator and their results.

use crate::eval::{evaluate, Scope};
use crate::lexer::{lex, renumber, Token, DELETED_REF};
use crate::parser::{parse, Statement};
use crate::value::{unit_bytes, CalcError, Value};
use serde::{Deserialize, Serialize};

pub const MAX_LINES: usize = 200;
/// Longest line accepted, so parsing always stays fast.
pub const MAX_LINE_CHARS: usize = 4_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Empty,
    Value { value: Value, suspicious_xor: bool },
    /// Signature of a function defined on this line.
    Function(String),
    Error(CalcError),
}

/// Evaluates one line and records what later lines can use.
pub fn run_line(text: &str, scope: &mut Scope) -> Outcome {
    let outcome = step(text, scope).unwrap_or_else(Outcome::Error);
    scope.lines.push(match &outcome {
        Outcome::Value { value, .. } => Some(value.clone()),
        _ => None,
    });
    outcome
}

fn step(text: &str, scope: &mut Scope) -> Result<Outcome, CalcError> {
    if text.chars().nth(MAX_LINE_CHARS).is_some() {
        return Err(CalcError { key: "err_too_long", detail: MAX_LINE_CHARS.to_string() });
    }
    let Some(parsed) = parse(text)? else { return Ok(Outcome::Empty) };
    let (name, expr) = match parsed.statement {
        Statement::Define(name, function) => {
            let signature = format!("{name}({})", function.params.join(", "));
            scope.functions.insert(name, function);
            return Ok(Outcome::Function(signature));
        }
        Statement::Assign(name, expr) => (Some(name), expr),
        Statement::Value(expr) => (None, expr),
    };
    let value = evaluate(&expr, scope)?;
    if let Some(name) = name {
        scope.variables.insert(name, value.clone());
    }
    Ok(Outcome::Value { value, suspicious_xor: parsed.suspicious_xor })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Stays the same when lines move, so the window keeps focus and edits.
    pub id: u32,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Sheet {
    pub lines: Vec<Line>,
    /// Lines removed by the last "clear".
    pub cleared: Vec<String>,
    /// Whether the window stays above other windows.
    pub pinned: bool,
    next_id: u32,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Saved {
    lines: Vec<String>,
    pinned: bool,
    cleared: Vec<String>,
}

impl Default for Sheet {
    fn default() -> Self {
        Sheet::new(Vec::new(), Vec::new())
    }
}

impl Sheet {
    pub fn new(texts: Vec<String>, cleared: Vec<String>) -> Self {
        let mut sheet = Sheet { lines: Vec::new(), cleared, pinned: false, next_id: 0 };
        sheet.replace(texts);
        sheet
    }

    pub fn load(json: &str) -> Self {
        let saved: Saved = serde_json::from_str(json).unwrap_or_default();
        let mut sheet = Sheet::new(saved.lines, saved.cleared);
        sheet.pinned = saved.pinned;
        sheet
    }

    pub fn save(&self) -> String {
        let lines = self.lines.iter().map(|line| line.text.clone()).collect();
        serde_json::to_string(&Saved { lines, pinned: self.pinned, cleared: self.cleared.clone() }).unwrap_or_default()
    }

    fn line(&mut self, text: String) -> Line {
        self.next_id += 1;
        Line { id: self.next_id, text }
    }

    fn replace(&mut self, mut texts: Vec<String>) {
        texts.truncate(MAX_LINES);
        if texts.is_empty() {
            texts.push(String::new());
        }
        self.lines = texts.into_iter().map(|text| self.line(text)).collect();
    }

    pub fn is_blank(&self) -> bool {
        self.lines.iter().all(|line| line.text.trim().is_empty())
    }

    pub fn position(&self, id: u32) -> Option<usize> {
        self.lines.iter().position(|line| line.id == id)
    }

    pub fn scope(&self) -> Scope {
        let mut scope = Scope::default();
        for line in &self.lines {
            run_line(&line.text, &mut scope);
        }
        scope
    }

    pub fn run(&self) -> Vec<Outcome> {
        let mut scope = Scope::default();
        self.lines.iter().map(|line| run_line(&line.text, &mut scope)).collect()
    }

    /// Changes one line. Pasted text with line breaks becomes several lines. Returns the line to focus.
    pub fn edit(&mut self, at: usize, text: &str) -> usize {
        let mut parts = text.split(['\n', '\r']).filter(|part| !part.trim().is_empty());
        let first = parts.next().unwrap_or("");
        self.lines[at].text = first.to_string();
        let mut last = at;
        for part in parts {
            match self.insert(last + 1, part) {
                Some(index) => last = index,
                None => break,
            }
        }
        last
    }

    /// Adds a line and keeps every `$n` pointing at the same line as before.
    pub fn insert(&mut self, at: usize, text: &str) -> Option<usize> {
        if self.lines.len() >= MAX_LINES {
            return None;
        }
        self.renumber(&|n| Some(if n > at { n + 1 } else { n }));
        let line = self.line(text.to_string());
        self.lines.insert(at, line);
        Some(at)
    }

    /// Adds text at the end, reusing a trailing blank line. Returns its position.
    pub fn append(&mut self, text: &str) -> Option<usize> {
        match self.lines.last_mut() {
            Some(line) if line.text.trim().is_empty() => {
                line.text = text.to_string();
                Some(self.lines.len() - 1)
            }
            _ => self.insert(self.lines.len(), text),
        }
    }

    pub fn remove(&mut self, at: usize) {
        if self.lines.len() == 1 {
            self.lines[0].text.clear();
            return;
        }
        self.lines.remove(at);
        self.renumber(&|n| match n {
            n if n == at + 1 => None,
            n if n > at + 1 => Some(n - 1),
            n => Some(n),
        });
    }

    fn renumber(&mut self, map: &dyn Fn(usize) -> Option<usize>) {
        for line in &mut self.lines {
            if line.text.contains(['$', '＄']) && line.text != DELETED_REF {
                line.text = renumber(&line.text, map);
            }
        }
    }

    pub fn clear(&mut self) {
        if !self.is_blank() {
            self.cleared = self.lines.iter().map(|line| line.text.clone()).collect();
        }
        self.replace(Vec::new());
    }

    pub fn restore(&mut self) {
        let cleared = std::mem::take(&mut self.cleared);
        self.replace(cleared);
    }
}

/// Adds a unit to the end of an expression, or replaces the one already there. Comments stay at the end.
pub fn with_unit(text: &str, unit: &str) -> String {
    // The comment starts where the text before it still reads as complete tokens.
    let hash = text.match_indices(['#', '＃']).map(|(at, _)| at).find(|at| lex(&text[..*at]).is_ok());
    let (code, comment) = text.split_at(hash.unwrap_or(text.len()));
    let code = code.trim_end();
    let tokens = lex(code).unwrap_or_default();
    let code = match tokens.as_slice() {
        [.., Token::Number { decimal: true, .. }, Token::Ident(old)] if unit_bytes(old).is_some() => {
            format!("{}{unit}", &code[..code.len() - old.len()])
        }
        [.., Token::Number { decimal: true, .. }] => format!("{code}{unit}"),
        [] if code.is_empty() => format!("1{unit}"),
        [] => format!("{code}{unit}"),
        [.., Token::Op(")" | "!" | "%")] | [.., Token::Number { .. } | Token::Ident(_) | Token::Line(_) | Token::Text(_)] => {
            format!("{code} * 1{unit}")
        }
        _ => format!("{code} 1{unit}"),
    };
    if comment.is_empty() { code } else { format!("{code} {comment}") }
}
