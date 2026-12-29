//! Turns one line of input into tokens.

use crate::value::{err, exact_from_decimal, CalcResult};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::Num as _;

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    /// `decimal` is false for 0x, 0o and 0b literals.
    Number { value: BigRational, decimal: bool },
    Text(String),
    Ident(String),
    /// `$3`, a reference to the result of line 3.
    Line(usize),
    Op(&'static str),
}

/// Longest first, so `>>>` is not read as `>>` and `>`.
const OPERATORS: [&str; 36] = [
    ">>>", "**", "//", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "+=", "-=", "*=", "/=", "+", "-", "*", "/", "%", "&", "|", "^",
    "~", "!", "<", ">", "=", "(", ")", ",", ".", "?", ":", "°", ";",
];

/// Reference left behind when the line it pointed to is deleted.
pub const DELETED_REF: &str = "$?";

/// Characters a Chinese input method or a web page produces in place of ASCII.
pub(crate) fn normalize(c: char) -> char {
    match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '×' | '✕' | '⋅' => '*',
        '÷' => '/',
        '−' | '–' => '-',
        '“' | '”' => '"',
        '‘' | '’' => '\'',
        'º' | '˚' => '°',
        c if c.is_whitespace() => ' ',
        c => c,
    }
}

pub(crate) fn ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

pub(crate) fn ident_part(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether a value can end with this token, which decides if a following `x` means "times".
fn ends_value(token: Option<&Token>) -> bool {
    match token {
        Some(Token::Op(op)) => matches!(*op, ")" | "!" | "%" | "°"),
        Some(_) => true,
        None => false,
    }
}

pub fn lex(source: &str) -> CalcResult<Vec<Token>> {
    let raw: Vec<char> = source.chars().collect();
    let chars: Vec<char> = raw.iter().map(|c| normalize(*c)).collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == ' ' {
            i += 1;
        } else if c == '#' {
            break;
        } else if c.is_ascii_digit() || (c == '.' && at(i + 1).is_ascii_digit()) {
            i = number(&chars, i, &mut tokens)?;
        } else if c == '"' || c == '\'' {
            let (text, end) = string(&raw, &chars, i)?;
            tokens.push(Token::Text(text));
            i = end;
        } else if c == '$' {
            let end = (i + 1..chars.len()).find(|j| !chars[*j].is_ascii_digit()).unwrap_or(chars.len());
            let digits: String = chars[i + 1..end].iter().collect();
            if at(i + 1) == '?' {
                return err("err_deleted_line", "");
            }
            match digits.parse() {
                Ok(line) => tokens.push(Token::Line(line)),
                Err(_) => return err("err_char", "$"),
            }
            i = end;
        } else if ident_start(c) {
            // `2 x 3`, `2x3` and `a x b` multiply; `x = 5` and `x + 1` use a variable.
            if matches!(c, 'x' | 'X') && ends_value(tokens.last()) && tokens.last() != Some(&Token::Op(".")) {
                let next = (i + 1..chars.len()).find(|j| chars[*j] != ' ').unwrap_or(i + 1);
                let n = at(next);
                let separate = next > i + 1 && (ident_part(n) || matches!(n, '(' | '$' | '"' | '\'' | '~' | '.'));
                if separate || at(i + 1).is_ascii_digit() || matches!(at(i + 1), '(' | '$') {
                    tokens.push(Token::Op("*"));
                    i += 1;
                    continue;
                }
            }
            let end = (i..chars.len()).find(|j| !ident_part(chars[*j])).unwrap_or(chars.len());
            tokens.push(Token::Ident(chars[i..end].iter().collect()));
            i = end;
        } else {
            let found = OPERATORS.iter().find(|op| op.chars().enumerate().all(|(k, o)| at(i + k) == o));
            match found {
                Some(op) => {
                    tokens.push(Token::Op(op));
                    i += op.chars().count();
                }
                None => return err("err_char", raw[i]),
            }
        }
    }
    Ok(tokens)
}

fn radix_at(chars: &[char], start: usize) -> u32 {
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    match (chars[start], at(start + 1).to_ascii_lowercase()) {
        ('0', 'x') => 16,
        ('0', 'o') => 8,
        // `0B` alone is zero bytes.
        ('0', 'b') if ident_part(at(start + 2)) => 2,
        _ => 10,
    }
}

/// Where the number literal at `start` ends, whether or not its digits are valid.
pub(crate) fn ends_number(chars: &[char], start: usize) -> usize {
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    if radix_at(chars, start) != 10 {
        return (start + 2..chars.len()).find(|j| !ident_part(chars[*j])).unwrap_or(chars.len());
    }
    let digits = |from: usize| (from..chars.len()).find(|j| !chars[*j].is_ascii_digit() && chars[*j] != '_').unwrap_or(chars.len());
    let mut end = digits(start);
    // In `5.hex` the dot starts a property, not a fraction.
    if at(end) == '.' && !ident_start(at(end + 1)) {
        end = digits(end + 1);
    }
    if matches!(at(end), 'e' | 'E') {
        let sign = usize::from(matches!(at(end + 1), '+' | '-'));
        if at(end + 1 + sign).is_ascii_digit() {
            end = digits(end + 1 + sign);
        }
    }
    end
}

fn number(chars: &[char], start: usize, tokens: &mut Vec<Token>) -> CalcResult<usize> {
    let radix = radix_at(chars, start);
    let end = ends_number(chars, start);
    if radix != 10 {
        let digits: String = chars[start + 2..end].iter().filter(|c| **c != '_').collect();
        return match BigInt::from_str_radix(&digits, radix) {
            Ok(value) if !digits.is_empty() => {
                tokens.push(Token::Number { value: BigRational::from_integer(value), decimal: false });
                Ok(end)
            }
            _ => err("err_number", chars[start..end].iter().collect::<String>()),
        };
    }
    let text: String = chars[start..end].iter().filter(|c| **c != '_').collect();
    match exact_from_decimal(&text) {
        Some(value) => tokens.push(Token::Number { value, decimal: true }),
        None => return err("err_number", text),
    }
    Ok(end)
}

/// Reads a quoted string. Its content keeps full-width characters as typed.
fn string(raw: &[char], chars: &[char], start: usize) -> CalcResult<(String, usize)> {
    let quote = chars[start];
    let mut text = String::new();
    let mut i = start + 1;
    while i < chars.len() {
        if chars[i] == quote {
            return Ok((text, i + 1));
        }
        if raw[i] == '\\' && i + 1 < raw.len() {
            i += 1;
            text.push(match raw[i] {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                '0' => '\0',
                other => other,
            });
        } else {
            text.push(raw[i]);
        }
        i += 1;
    }
    err("err_quote", "")
}

/// Renumbers `$n` references, leaving strings and comments alone. `None` marks a deleted line.
pub fn renumber(source: &str, map: &dyn Fn(usize) -> Option<usize>) -> String {
    let raw: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let mut quote = None;
    let mut i = 0;
    while i < raw.len() {
        let c = normalize(raw[i]);
        if quote.is_some() && raw[i] == '\\' {
            out.extend(&raw[i..raw.len().min(i + 2)]);
            i += 2;
            continue;
        }
        match quote {
            Some(open) if c == open => quote = None,
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '#' => {
                out.extend(&raw[i..]);
                break;
            }
            None if c == '$' => {
                let end = (i + 1..raw.len()).find(|j| !normalize(raw[*j]).is_ascii_digit()).unwrap_or(raw.len());
                let digits: String = raw[i + 1..end].iter().map(|c| normalize(*c)).collect();
                if let Ok(line) = digits.parse() {
                    match map(line) {
                        Some(line) => out.push_str(&format!("${line}")),
                        None => out.push_str(DELETED_REF),
                    }
                    i = end;
                    continue;
                }
            }
            _ => {}
        }
        out.push(raw[i]);
        i += 1;
    }
    out
}
