//! Evaluates expression trees.

use crate::functions;
use crate::parser::{Expr, Function};
use crate::value::*;
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

/// Names and line results visible to an expression.
#[derive(Default)]
pub struct Scope {
    pub variables: HashMap<String, Value>,
    pub functions: HashMap<String, Arc<Function>>,
    /// Results of the lines above; `None` for lines without a usable value.
    pub lines: Vec<Option<Value>>,
}

/// Limits a runaway recursive formula to a few milliseconds.
const MAX_STEPS: u32 = 20_000;
const MAX_DEPTH: u32 = 500;
pub const MAX_TEXT: usize = 100_000;

pub struct Evaluator<'a> {
    scope: &'a Scope,
    steps: u32,
    depth: u32,
}

pub fn evaluate(expr: &Expr, scope: &Scope) -> CalcResult<Value> {
    Evaluator { scope, steps: 0, depth: 0 }.eval(expr, &[])
}

type Locals<'a> = [(&'a str, Value)];

impl Evaluator<'_> {
    fn eval(&mut self, expr: &Expr, locals: &Locals) -> CalcResult<Value> {
        self.steps += 1;
        self.depth += 1;
        if self.steps > MAX_STEPS || self.depth > MAX_DEPTH {
            return err("err_recursion", "");
        }
        let result = self.node(expr, locals);
        self.depth -= 1;
        result
    }

    fn node(&mut self, expr: &Expr, locals: &Locals) -> CalcResult<Value> {
        match expr {
            Expr::Number(value) => Ok(Value::Number(Number::exact(value.clone())?)),
            Expr::Size(value, unit) => {
                let amount = Number::exact(value.clone())?;
                if locals.iter().any(|(name, _)| name == unit) || self.scope.variables.contains_key(unit) {
                    return binary("*", Value::Number(amount), self.name(unit, locals)?);
                }
                let scale = Number::integer(unit_bytes(unit).unwrap_or_default()).with_bytes(true);
                arithmetic("*", &amount, &scale)
            }
            Expr::Text(text) => Ok(Value::Text(text.clone())),
            Expr::Name(name) => self.name(name, locals),
            Expr::Line(line) => match self.scope.lines.get(line.wrapping_sub(1)) {
                Some(Some(value)) => Ok(value.clone()),
                Some(None) => err("err_line_empty", line),
                None => err("err_line_order", line),
            },
            Expr::Negate(inner) => negate(self.eval(inner, locals)?),
            Expr::Invert(inner) => invert(self.eval(inner, locals)?),
            Expr::Not(inner) => Ok(Value::Bool(!truthy(&self.eval(inner, locals)?))),
            Expr::Percent(inner) => percent(self.eval(inner, locals)?),
            Expr::Degrees(inner) => radians(self.eval(inner, locals)?),
            Expr::Factorial(inner) => factorial(self.eval(inner, locals)?),
            Expr::Choice(condition, yes, no) => {
                let branch = if truthy(&self.eval(condition, locals)?) { yes } else { no };
                self.eval(branch, locals)
            }
            Expr::Binary("&&", left, right) => {
                Ok(Value::Bool(truthy(&self.eval(left, locals)?) && truthy(&self.eval(right, locals)?)))
            }
            Expr::Binary("||", left, right) => {
                Ok(Value::Bool(truthy(&self.eval(left, locals)?) || truthy(&self.eval(right, locals)?)))
            }
            Expr::Binary(op, left, right) => {
                let left = self.eval(left, locals)?;
                match (&**right, *op) {
                    (Expr::Percent(rate), "+" | "-") => add_percent(op, left, self.eval(rate, locals)?),
                    _ => binary(op, left, self.eval(right, locals)?),
                }
            }
            Expr::Call(name, args) => {
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.eval(arg, locals)?);
                }
                self.call(name, values)
            }
        }
    }

    #[inline(never)]
    fn name(&self, name: &str, locals: &Locals) -> CalcResult<Value> {
        if let Some((_, value)) = locals.iter().find(|(local, _)| *local == name) {
            return Ok(value.clone());
        }
        if let Some(value) = self.scope.variables.get(name) {
            return Ok(value.clone());
        }
        let constant = match name.to_ascii_lowercase().as_str() {
            "pi" | "π" => std::f64::consts::PI,
            "e" => std::f64::consts::E,
            "tau" => std::f64::consts::TAU,
            "phi" => 1.618_033_988_749_895,
            "true" => return Ok(Value::Bool(true)),
            "false" => return Ok(Value::Bool(false)),
            "ans" => {
                return match self.scope.lines.iter().rev().flatten().next() {
                    Some(value) => Ok(value.clone()),
                    None => err("err_no_answer", ""),
                }
            }
            _ if self.scope.functions.contains_key(name) || functions::exists(name) => return err("err_needs_call", name),
            _ => return err("err_name", name),
        };
        Ok(Value::Number(Number::float(constant)?))
    }

    #[inline(never)]
    fn call(&mut self, name: &str, args: Vec<Value>) -> CalcResult<Value> {
        let Some(function) = self.scope.functions.get(name).cloned() else {
            return functions::call(name, &args);
        };
        if function.params.len() != args.len() {
            return err("err_arguments", format!("{name}({})", function.params.join(", ")));
        }
        let locals: Vec<(&str, Value)> = function.params.iter().map(String::as_str).zip(args).collect();
        self.eval(&function.body, &locals)
    }
}

// These stay out of line: inlined, their locals would enlarge every level of recursion.

#[inline(never)]
fn negate(value: Value) -> CalcResult<Value> {
    let value = number(&value)?;
    let negated = match value.real {
        Real::Exact(exact) => Number::exact(-exact)?,
        Real::Float(float) => Number::float(-float)?,
    };
    Ok(Value::Number(negated.with_width(value.width).with_bytes(value.bytes)))
}

#[inline(never)]
fn invert(value: Value) -> CalcResult<Value> {
    let value = number(&value)?;
    Ok(Value::Number(Number::integer(-integer(&value)? - BigInt::one()).with_width(value.width)))
}

#[inline(never)]
fn percent(value: Value) -> CalcResult<Value> {
    arithmetic("/", &number(&value)?, &Number::integer(100))
}

#[inline(never)]
fn radians(value: Value) -> CalcResult<Value> {
    Ok(Value::Number(Number::float(number(&value)?.to_f64().to_radians())?))
}

#[inline(never)]
fn factorial(value: Value) -> CalcResult<Value> {
    functions::factorial(&number(&value)?)
}

/// `200 + 10%` adds ten percent of 200.
#[inline(never)]
fn add_percent(op: &'static str, left: Value, rate: Value) -> CalcResult<Value> {
    let factor = arithmetic(op, &Number::integer(1), &number(&percent(rate)?)?)?;
    arithmetic("*", &number(&left)?, &number(&factor)?)
}

pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Number(number) => !number.is_zero(),
        Value::Text(text) => !text.is_empty(),
        Value::Bool(value) => *value,
    }
}

pub fn number(value: &Value) -> CalcResult<Number> {
    match value {
        Value::Number(number) => Ok(number.clone()),
        Value::Bool(value) => Ok(Number::integer(i32::from(*value))),
        Value::Text(text) => err("err_needs_number", format!("\"{text}\"")),
    }
}

pub fn integer(value: &Number) -> CalcResult<BigInt> {
    match value.as_integer() {
        Some(value) => Ok(value),
        None => err("err_needs_integer", value.display()),
    }
}

/// C's rule: the wider operand wins, and unsigned wins between equal sizes.
fn common_width(a: Option<Width>, b: Option<Width>) -> Option<Width> {
    match (a, b) {
        (Some(a), Some(b)) if a.bits == b.bits => Some(Width { signed: a.signed && b.signed, ..a }),
        (Some(a), Some(b)) => Some(if a.bits > b.bits { a } else { b }),
        (a, b) => a.or(b),
    }
}

#[inline(never)]
fn binary(op: &'static str, left: Value, right: Value) -> CalcResult<Value> {
    let (left, right) = (&left, &right);
    if matches!(op, "==" | "!=" | "<" | ">" | "<=" | ">=") {
        let order = compare(left, right)?;
        return Ok(Value::Bool(match op {
            "==" => order == Ordering::Equal,
            "!=" => order != Ordering::Equal,
            "<" => order == Ordering::Less,
            ">" => order == Ordering::Greater,
            "<=" => order != Ordering::Greater,
            _ => order != Ordering::Less,
        }));
    }
    if op == "+" && (matches!(left, Value::Text(_)) || matches!(right, Value::Text(_))) {
        let text = left.display() + &right.display();
        return if text.len() > MAX_TEXT { err("err_too_large", "") } else { Ok(Value::Text(text)) };
    }
    arithmetic(op, &number(left)?, &number(right)?)
}

pub fn compare(left: &Value, right: &Value) -> CalcResult<Ordering> {
    if let (Value::Text(left), Value::Text(right)) = (left, right) {
        return Ok(left.cmp(right));
    }
    let (left, right) = (number(left)?, number(right)?);
    if let (Real::Exact(left), Real::Exact(right)) = (&left.real, &right.real) {
        return Ok(left.cmp(right));
    }
    // Values that display the same compare equal, so `sqrt(2) ** 2 == 2` holds.
    let (left, right) = (left.to_f64(), right.to_f64());
    if (left - right).abs() <= left.abs().max(right.abs()) * 1e-14 {
        return Ok(Ordering::Equal);
    }
    Ok(left.partial_cmp(&right).unwrap_or(Ordering::Equal))
}

pub fn arithmetic(op: &'static str, left: &Number, right: &Number) -> CalcResult<Value> {
    let width = common_width(left.width, right.width);
    let result = match op {
        "+" | "-" | "*" | "/" | "//" | "%" => {
            if matches!(op, "/" | "//" | "%") && right.is_zero() {
                return err("err_zero", "");
            }
            match (&left.real, &right.real) {
                (Real::Exact(a), Real::Exact(b)) => Number::exact(match op {
                    "+" => a + b,
                    "-" => a - b,
                    "*" => a * b,
                    "/" => a / b,
                    "//" => (a / b).trunc(),
                    // Truncated like Go, C and JavaScript: -7 % 3 is -1.
                    _ => a - (a / b).trunc() * b,
                })?,
                _ => {
                    let (a, b) = (left.to_f64(), right.to_f64());
                    Number::float(match op {
                        "+" => a + b,
                        "-" => a - b,
                        "*" => a * b,
                        "/" => a / b,
                        "//" => (a / b).trunc(),
                        _ => a % b,
                    })?
                }
            }
        }
        "**" => power(left, right)?,
        "<<" | ">>" | ">>>" => return shift(op, left, right),
        _ => {
            let (a, b) = (integer(left)?, integer(right)?);
            Number::integer(match op {
                "&" => a & b,
                "|" => a | b,
                _ => a ^ b,
            })
        }
    };
    // Dividing two sizes gives a plain ratio; scaling or adding keeps the unit.
    let bytes = match op {
        "*" => left.bytes != right.bytes,
        "/" | "//" => left.bytes && !right.bytes,
        "%" => left.bytes,
        "**" => false,
        _ => left.bytes || right.bytes,
    };
    Ok(Value::Number(result.with_width(width).with_bytes(bytes)))
}

fn shift(op: &str, left: &Number, right: &Number) -> CalcResult<Value> {
    let value = integer(left)?;
    let Some(count) = integer(right)?.to_u64() else { return err("err_shift", right.display()) };
    let result = match op {
        "<<" => {
            // Bits past the width are dropped anyway.
            let count = left.width.map_or(count, |width| count.min(u64::from(width.bits)));
            if value.bits().saturating_add(count) > MAX_BITS && !value.is_zero() {
                return err("err_too_large", "");
            }
            value << count.min(MAX_BITS)
        }
        ">>" => value >> count.min(MAX_BITS),
        _ => {
            // A logical shift needs a size; a plain negative integer is taken as 64-bit.
            let width = left.width.unwrap_or(Width { bits: 64, signed: false });
            let bits = if value.is_negative() { Width { signed: false, ..width }.wrap(&value) } else { value };
            bits >> count.min(MAX_BITS)
        }
    };
    Ok(Value::Number(Number::integer(result).with_width(left.width).with_bytes(left.bytes)))
}

pub fn power(base: &Number, exponent: &Number) -> CalcResult<Number> {
    if let (Real::Exact(base), Some(exponent)) = (&base.real, exponent.as_integer()) {
        if base.is_zero() && exponent.is_negative() {
            return err("err_zero", "");
        }
        if base.is_zero() || base.abs().is_one() {
            let odd = exponent.bit(0);
            let zero_power = exponent.is_zero();
            return Number::exact(if zero_power || (base.is_negative() && !odd) { BigRational::one() } else { base.clone() });
        }
        let size = base.numer().bits().max(base.denom().bits());
        let exact = exponent.to_i32().filter(|e| (size - 1).saturating_mul(u64::from(e.unsigned_abs())) <= MAX_BITS);
        match exact {
            Some(exponent) => return Number::exact(num_traits::Pow::pow(base, exponent)),
            None if base.is_integer() && exponent.is_positive() => return err("err_too_large", ""),
            None => {}
        }
        // Rates such as 1.0001 lose digits as a float, so keep the part above one separate.
        let above = base - BigRational::one();
        if above.abs() < BigRational::new(1.into(), 2.into()) {
            let above = above.to_f64().unwrap_or(0.0);
            return Number::float((above.ln_1p() * exponent.to_f64().unwrap_or(f64::NAN)).exp());
        }
    }
    Number::float(base.to_f64().powf(exponent.to_f64()))
}
