//! Precedence-climbing parser producing the expression tree.

use crate::lexer::{lex, Token};
use crate::value::{err, unit_bytes, CalcResult};
use num_rational::BigRational;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Number(BigRational),
    /// `10MB`. The unit is a name until evaluated, since `2m` may also mean `2 * m`.
    Size(BigRational, String),
    Text(String),
    Name(String),
    Line(usize),
    Negate(Box<Expr>),
    Invert(Box<Expr>),
    Not(Box<Expr>),
    Percent(Box<Expr>),
    Degrees(Box<Expr>),
    Factorial(Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    Choice(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    Value(Expr),
    Assign(String, Expr),
    Define(String, Arc<Function>),
}

#[derive(Debug, PartialEq)]
pub struct Function {
    pub params: Vec<String>,
    pub body: Expr,
}

#[derive(Debug, PartialEq)]
pub struct Parsed {
    pub statement: Statement,
    /// Two plain decimals around `^`, which usually meant a power.
    pub suspicious_xor: bool,
}

/// Keeps deeply nested input from exhausting the plugin's stack.
const MAX_DEPTH: usize = 128;
const MAX_CHAIN: usize = 400;

/// Python's order: unlike C, bitwise operators bind tighter than comparisons.
const LEVELS: [&[&str]; 9] = [
    &["||"],
    &["&&"],
    &["==", "!=", "<", ">", "<=", ">="],
    &["|"],
    &["^"],
    &["&"],
    &["<<", ">>", ">>>"],
    &["+", "-"],
    &["*", "/", "//", "%"],
];

/// Parses a line. `None` means it holds only a comment or spaces.
pub fn parse(source: &str) -> CalcResult<Option<Parsed>> {
    let tokens = lex(source)?;
    if tokens.is_empty() {
        return Ok(None);
    }
    let plain = |i: usize| matches!(tokens.get(i), Some(Token::Number { decimal: true, .. }));
    let suspicious_xor = (1..tokens.len()).any(|i| tokens[i] == Token::Op("^") && plain(i - 1) && plain(i + 1));
    let mut parser = Parser { tokens, at: 0, depth: 0 };
    let statement = parser.statement()?;
    match parser.tokens.get(parser.at) {
        None => Ok(Some(Parsed { statement, suspicious_xor })),
        Some(token) => err("err_unexpected", describe(token)),
    }
}

fn describe(token: &Token) -> String {
    match token {
        Token::Number { value, .. } => crate::value::format_exact(value),
        Token::Text(text) => format!("\"{text}\""),
        Token::Ident(name) => name.clone(),
        Token::Line(line) => format!("${line}"),
        Token::Op(op) => op.to_string(),
    }
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn eat(&mut self, op: &str) -> bool {
        let found = matches!(self.peek(), Some(Token::Op(o)) if *o == op);
        self.at += usize::from(found);
        found
    }

    fn expect(&mut self, op: &str) -> CalcResult<()> {
        if self.eat(op) {
            return Ok(());
        }
        match self.peek() {
            None => err("err_missing", op),
            Some(token) => err("err_unexpected", describe(token)),
        }
    }

    fn statement(&mut self) -> CalcResult<Statement> {
        if let Some(Token::Ident(name)) = self.peek().cloned() {
            match self.tokens.get(1) {
                Some(Token::Op("=")) => {
                    self.at = 2;
                    return Ok(Statement::Assign(name, self.expr()?));
                }
                Some(Token::Op(op @ ("+=" | "-=" | "*=" | "/="))) => {
                    let op = match *op {
                        "+=" => "+",
                        "-=" => "-",
                        "*=" => "*",
                        _ => "/",
                    };
                    self.at = 2;
                    let right = self.expr()?;
                    return Ok(Statement::Assign(name.clone(), Expr::Binary(op, Box::new(Expr::Name(name)), Box::new(right))));
                }
                Some(Token::Op("(")) => {
                    if let Some(params) = self.parameters() {
                        let body = self.expr()?;
                        return Ok(Statement::Define(name, Arc::new(Function { params, body })));
                    }
                }
                _ => {}
            }
        }
        Ok(Statement::Value(self.expr()?))
    }

    /// Matches `(a, b) =` after a name and moves past it.
    fn parameters(&mut self) -> Option<Vec<String>> {
        let mut params = Vec::new();
        let mut i = 2;
        if self.tokens.get(i) != Some(&Token::Op(")")) {
            loop {
                let Some(Token::Ident(name)) = self.tokens.get(i) else { return None };
                params.push(name.clone());
                i += 2;
                match self.tokens.get(i - 1) {
                    Some(Token::Op(",")) => {}
                    Some(Token::Op(")")) => break,
                    _ => return None,
                }
            }
        } else {
            i += 1;
        }
        if self.tokens.get(i) != Some(&Token::Op("=")) {
            return None;
        }
        self.at = i + 1;
        Some(params)
    }

    fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> CalcResult<T>) -> CalcResult<T> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return err("err_deep", "");
        }
        let result = parse(self);
        self.depth -= 1;
        result
    }

    fn expr(&mut self) -> CalcResult<Expr> {
        self.nested(|p| {
            let condition = p.binary(0)?;
            if !p.eat("?") {
                return Ok(condition);
            }
            let yes = p.expr()?;
            p.expect(":")?;
            let no = p.expr()?;
            Ok(Expr::Choice(Box::new(condition), Box::new(yes), Box::new(no)))
        })
    }

    /// Reads operators of at least `lowest` precedence, an index into `LEVELS`.
    fn binary(&mut self, lowest: usize) -> CalcResult<Expr> {
        let mut left = self.unary()?;
        let mut length = 0;
        loop {
            let (op, level, explicit) = match self.peek() {
                Some(Token::Op(op)) if *op != "(" => match LEVELS.iter().position(|level| level.contains(op)) {
                    Some(level) => (*op, level, true),
                    None => return Ok(left),
                },
                // `2PI` and `2(3 + 4)` multiply.
                Some(Token::Ident(_) | Token::Op("(")) if self.implicit() => ("*", LEVELS.len() - 1, false),
                _ => return Ok(left),
            };
            if level < lowest {
                return Ok(left);
            }
            // A chain nests to the left, so evaluating a very long one would recurse too far.
            length += 1;
            if length > MAX_CHAIN {
                return err("err_deep", "");
            }
            self.at += usize::from(explicit);
            let right = self.binary(level + 1)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
    }

    fn implicit(&self) -> bool {
        matches!(self.tokens.get(self.at.wrapping_sub(1)), Some(Token::Number { .. } | Token::Op(")")))
    }

    fn unary(&mut self) -> CalcResult<Expr> {
        self.nested(|p| {
            if p.eat("-") {
                Ok(Expr::Negate(Box::new(p.unary()?)))
            } else if p.eat("+") {
                p.unary()
            } else if p.eat("~") {
                Ok(Expr::Invert(Box::new(p.unary()?)))
            } else if p.eat("!") {
                Ok(Expr::Not(Box::new(p.unary()?)))
            } else {
                let base = p.postfix()?;
                if p.eat("**") {
                    let exponent = p.unary()?;
                    return Ok(Expr::Binary("**", Box::new(base), Box::new(exponent)));
                }
                Ok(base)
            }
        })
    }

    fn postfix(&mut self) -> CalcResult<Expr> {
        let mut value = self.primary()?;
        for _ in 0..MAX_DEPTH {
            if self.eat("!") {
                value = Expr::Factorial(Box::new(value));
            } else if self.eat("°") {
                value = Expr::Degrees(Box::new(value));
            } else if self.percent() {
                self.at += 1;
                value = Expr::Percent(Box::new(value));
            } else if self.eat(".") {
                let Some(Token::Ident(name)) = self.peek().cloned() else {
                    return err("err_missing_name", "");
                };
                self.at += 1;
                let mut args = vec![value];
                if self.eat("(") {
                    args.extend(self.arguments()?);
                }
                value = Expr::Call(name, args);
            } else {
                return Ok(value);
            }
        }
        err("err_deep", "")
    }

    /// `10 % 3` is a remainder; `10%`, `10% + 1` and `(10%)` are percentages.
    fn percent(&self) -> bool {
        self.peek() == Some(&Token::Op("%"))
            && !matches!(
                self.tokens.get(self.at + 1),
                Some(Token::Number { .. } | Token::Text(_) | Token::Ident(_) | Token::Line(_) | Token::Op("(" | "~"))
            )
    }

    fn arguments(&mut self) -> CalcResult<Vec<Expr>> {
        let mut args = Vec::new();
        if self.eat(")") {
            return Ok(args);
        }
        loop {
            args.push(self.expr()?);
            if !self.eat(",") {
                self.expect(")")?;
                return Ok(args);
            }
        }
    }

    fn primary(&mut self) -> CalcResult<Expr> {
        let Some(token) = self.peek().cloned() else { return err("err_incomplete", "") };
        self.at += 1;
        match token {
            Token::Number { value, decimal } => {
                if let (true, Some(Token::Ident(unit))) = (decimal, self.peek().cloned()) {
                    if unit_bytes(&unit).is_some() && self.tokens.get(self.at + 1) != Some(&Token::Op("(")) {
                        self.at += 1;
                        return Ok(Expr::Size(value, unit));
                    }
                }
                Ok(Expr::Number(value))
            }
            Token::Text(text) => Ok(Expr::Text(text)),
            Token::Line(line) => Ok(Expr::Line(line)),
            Token::Ident(name) => {
                if self.eat("(") {
                    Ok(Expr::Call(name, self.arguments()?))
                } else {
                    Ok(Expr::Name(name))
                }
            }
            Token::Op("(") => {
                let inner = self.expr()?;
                self.expect(")")?;
                Ok(inner)
            }
            token => err("err_unexpected", describe(&token)),
        }
    }
}
