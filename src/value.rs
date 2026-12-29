//! Values, integer widths and how results are written out.

use num_bigint::{BigInt, Sign};
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

/// A translation key and the text that fills its placeholder.
#[derive(Debug, Clone, PartialEq)]
pub struct CalcError {
    pub key: &'static str,
    pub detail: String,
}

pub type CalcResult<T> = Result<T, CalcError>;

pub fn err<T>(key: &'static str, detail: impl ToString) -> CalcResult<T> {
    Err(CalcError { key, detail: detail.to_string() })
}

/// Largest exact integer. 16,384 bits is about 4,900 digits.
pub const MAX_BITS: u64 = 16_384;
/// Fractions with larger terms continue as floating point.
const MAX_FRACTION_BITS: u64 = 1_024;
const FLOAT_DIGITS: usize = 15;
const EXACT_FRACTION_DIGITS: usize = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Width {
    pub bits: u32,
    pub signed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Real {
    Exact(BigRational),
    Float(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Number {
    pub real: Real,
    /// Set by `u8()`, `i32()` and so on; arithmetic then wraps like in C or Go.
    pub width: Option<Width>,
    /// Base used to display the value.
    pub radix: u32,
    /// A number of bytes, from `10MB` and arithmetic on it.
    pub bytes: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(Number),
    Text(String),
    Bool(bool),
}

impl Width {
    pub fn wrap(self, value: &BigInt) -> BigInt {
        let modulus = BigInt::one() << self.bits;
        let value = value.mod_floor(&modulus);
        if self.signed && value.bit(u64::from(self.bits) - 1) {
            value - modulus
        } else {
            value
        }
    }

    pub fn name(self) -> String {
        format!("{}{}", if self.signed { 'i' } else { 'u' }, self.bits)
    }
}

impl Number {
    pub fn integer(value: impl Into<BigInt>) -> Number {
        Number { real: Real::Exact(BigRational::from_integer(value.into())), width: None, radix: 10, bytes: false }
    }

    pub fn exact(value: BigRational) -> CalcResult<Number> {
        if value.is_integer() {
            if value.numer().bits() > MAX_BITS {
                return err("err_too_large", "");
            }
        } else if value.numer().bits().max(value.denom().bits()) > MAX_FRACTION_BITS {
            return Number::float(value.to_f64().unwrap_or(f64::NAN));
        }
        Ok(Number { real: Real::Exact(value), width: None, radix: 10, bytes: false })
    }

    pub fn float(value: f64) -> CalcResult<Number> {
        if value.is_nan() {
            return err("err_undefined", "");
        }
        if value.is_infinite() {
            return err("err_too_large", "");
        }
        Ok(Number { real: Real::Float(value), width: None, radix: 10, bytes: false })
    }

    pub fn with_bytes(self, bytes: bool) -> Number {
        Number { bytes, ..self }
    }

    /// Applies a width, wrapping the value. Fractions keep their value and lose the width.
    pub fn with_width(mut self, width: Option<Width>) -> Number {
        self.width = None;
        if let (Some(width), Some(value)) = (width, self.as_integer()) {
            self.real = Real::Exact(BigRational::from_integer(width.wrap(&value)));
            self.width = Some(width);
        }
        self
    }

    pub fn to_f64(&self) -> f64 {
        match &self.real {
            Real::Exact(value) => value.to_f64().unwrap_or(f64::NAN),
            Real::Float(value) => *value,
        }
    }

    pub fn as_integer(&self) -> Option<BigInt> {
        match &self.real {
            Real::Exact(value) => value.is_integer().then(|| value.numer().clone()),
            // Above 2^53 a float no longer identifies one integer.
            Real::Float(value) => (value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_992.0).then(|| BigInt::from(*value as i64)),
        }
    }

    pub fn is_zero(&self) -> bool {
        match &self.real {
            Real::Exact(value) => value.is_zero(),
            Real::Float(value) => *value == 0.0,
        }
    }

    pub fn display(&self) -> String {
        if self.radix != 10 {
            if let Some(value) = self.as_integer() {
                return format_radix(&value, self.width, self.radix, true);
            }
        }
        let digits = self.decimal();
        if self.bytes { digits + " B" } else { digits }
    }

    /// The value in base 10 without a unit.
    pub fn decimal(&self) -> String {
        match &self.real {
            Real::Exact(value) => format_exact(value),
            Real::Float(value) => format_float(*value),
        }
    }
}

impl Value {
    pub fn integer(value: impl Into<BigInt>) -> Value {
        Value::Number(Number::integer(value))
    }

    /// The text placed on the clipboard. Sizes leave out the unit, ready to paste into code.
    pub fn copy_text(&self) -> String {
        match self {
            Value::Number(number) if number.bytes && number.radix == 10 => number.decimal(),
            value => value.display(),
        }
    }

    /// The text shown in the result column.
    pub fn display(&self) -> String {
        match self {
            Value::Number(number) => number.display(),
            Value::Text(text) => text.clone(),
            Value::Bool(value) => value.to_string(),
        }
    }
}

/// Parses `12.5e-3` without rounding.
pub fn exact_from_decimal(text: &str) -> Option<BigRational> {
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, exponent.parse::<i32>().ok().filter(|e| e.abs() <= 4_000)?),
        None => (text, 0),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{whole}{fraction}");
    if digits.is_empty() || digits.len() > 4_000 {
        return None;
    }
    let value: BigInt = digits.parse().ok()?;
    let shift = exponent - fraction.len() as i32;
    let scale = num_traits::pow(BigInt::from(10), shift.unsigned_abs() as usize);
    Some(if shift >= 0 { BigRational::from_integer(value * scale) } else { BigRational::new(value, scale) })
}

pub fn format_exact(value: &BigRational) -> String {
    if value.is_integer() {
        return value.numer().to_string();
    }
    // A fraction terminates in decimal only when its denominator is made of twos and fives.
    let mut denominator = value.denom().clone();
    let mut count = |factor: u32| {
        let mut times = 0;
        while times <= EXACT_FRACTION_DIGITS && (&denominator % factor).is_zero() {
            denominator /= factor;
            times += 1;
        }
        times
    };
    let places = count(2).max(count(5));
    if !denominator.is_one() || places > EXACT_FRACTION_DIGITS {
        return format_float(value.to_f64().unwrap_or(f64::NAN));
    }
    let scaled = (value * BigRational::from_integer(num_traits::pow(BigInt::from(10), places))).to_integer();
    let digits = format!("{:0>width$}", scaled.abs().to_string(), width = places + 1);
    let (whole, fraction) = digits.split_at(digits.len() - places);
    format!("{}{whole}.{fraction}", if scaled.is_negative() { "-" } else { "" })
}

/// Fifteen significant digits, which hides noise such as `0.49999999999999994`.
pub fn format_float(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let text = format!("{:.*e}", FLOAT_DIGITS - 1, value.abs());
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits = mantissa.replace('.', "");
    let digits = digits.trim_end_matches('0');
    let body = if (-7..21).contains(&exponent) {
        if exponent < 0 {
            format!("0.{}{digits}", "0".repeat((-exponent - 1) as usize))
        } else {
            let whole = exponent as usize + 1;
            if digits.len() <= whole {
                format!("{digits:0<whole$}")
            } else {
                format!("{}.{}", &digits[..whole], &digits[whole..])
            }
        }
    } else {
        let (first, rest) = digits.split_at(1);
        let dot = if rest.is_empty() { "" } else { "." };
        format!("{first}{dot}{rest}e{exponent}")
    };
    format!("{}{body}", if value < 0.0 { "-" } else { "" })
}

/// Digits in base 2, 8 or 16. A width shows two's complement padded to its size.
pub fn format_radix(value: &BigInt, width: Option<Width>, radix: u32, prefix: bool) -> String {
    let (negative, magnitude) = match width {
        Some(width) => (false, Width { signed: false, ..width }.wrap(value)),
        None => (value.sign() == Sign::Minus, value.abs()),
    };
    let mut digits = magnitude.to_str_radix(radix).to_uppercase();
    if let Some(width) = width {
        let per_digit = radix.trailing_zeros();
        digits = format!("{digits:0>size$}", size = width.bits.div_ceil(per_digit) as usize);
    }
    let mark = match (prefix, radix) {
        (true, 16) => "0x",
        (true, 8) => "0o",
        (true, 2) => "0b",
        _ => "",
    };
    format!("{}{mark}{digits}", if negative { "-" } else { "" })
}

/// Width used to show the bits of an integer: its own, or 64 or more bits for a plain negative one.
pub fn bit_view(number: &Number) -> Option<(BigInt, Option<Width>)> {
    let value = number.as_integer()?;
    let width = number.width.or_else(|| {
        value.is_negative().then(|| {
            let bits = [64, 128].into_iter().find(|bits| (&value + BigInt::one()).bits() < u64::from(*bits));
            Width { bits: bits.unwrap_or(value.bits() as u32 + 1), signed: true }
        })
    });
    Some((value, width))
}

const UNITS: [char; 6] = ['k', 'm', 'g', 't', 'p', 'e'];

/// Bytes in a unit such as `B`, `k`, `MB` or `GiB`, in any case. Exabytes need the `B`, since `e` is a constant.
pub fn unit_bytes(name: &str) -> Option<BigInt> {
    let name = name.to_ascii_lowercase();
    if name == "b" {
        return Some(BigInt::one());
    }
    let power = UNITS.iter().position(|unit| name.starts_with(*unit))? + 1;
    let base = match &name[1..] {
        "" if power < UNITS.len() => 1_000,
        "b" => 1_000,
        "ib" => 1_024,
        _ => return None,
    };
    Some(num_traits::pow(BigInt::from(base), power))
}

/// A size in the largest unit that keeps it at 1 or more, such as `1.7 GB` or `1.58 GiB`.
pub fn format_size(bytes: f64, binary: bool) -> String {
    let base: f64 = if binary { 1024.0 } else { 1000.0 };
    let mut amount = bytes;
    let mut power = 0;
    // 999,999 bytes would otherwise round to "1000 KB".
    while (amount.abs() * 100.0).round() / 100.0 >= base && power < UNITS.len() {
        amount /= base;
        power += 1;
    }
    let number = format_float((amount * 100.0).round() / 100.0);
    match power {
        0 => format!("{number} B"),
        _ => format!("{number} {}{}", UNITS[power - 1].to_ascii_uppercase(), if binary { "iB" } else { "B" }),
    }
}

/// Inserts separators from the right, as in `1,000,000`.
pub fn grouped(text: &str, size: usize, separator: char) -> String {
    let (sign, digits) = text.strip_prefix('-').map_or(("", text), |digits| ("-", digits));
    let mut out = String::from(sign);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % size == 0 {
            out.push(separator);
        }
        out.push(c);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewKind {
    /// A size in steps of 1,000, such as MB.
    Decimal,
    /// A size in steps of 1,024, such as MiB.
    Binary,
    /// An integer with digit separators.
    Grouped,
    Hex,
}

/// Small print under a result: readable sizes, or the other common forms of an integer.
pub fn preview(value: &Value) -> Vec<(PreviewKind, String)> {
    let Value::Number(number) = value else { return Vec::new() };
    let mut parts = Vec::new();
    if number.bytes {
        let bytes = number.to_f64();
        if bytes.abs() >= 1_000.0 {
            parts.push((PreviewKind::Decimal, format_size(bytes, false)));
        }
        if bytes.abs() >= 1_024.0 {
            parts.push((PreviewKind::Binary, format_size(bytes, true)));
        }
        return parts;
    }
    let Some(integer) = number.as_integer().filter(|value| value.bits() <= 128) else { return parts };
    if number.radix != 10 || integer.abs() >= BigInt::from(1_000) {
        parts.push((PreviewKind::Grouped, grouped(&integer.to_string(), 3, ',')));
    }
    if number.radix == 10 && integer.abs() >= BigInt::from(10) {
        parts.push((PreviewKind::Hex, format_radix(&integer, number.width, 16, true)));
    }
    parts
}
