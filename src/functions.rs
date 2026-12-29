//! Built-in functions. `f(x, y)` and `x.f(y)` are the same call.

use crate::eval::{arithmetic, compare, integer, number, power, MAX_TEXT};
use crate::value::*;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{Num as _, One, Signed, ToPrimitive, Zero};
use sha2::Digest;
use std::cmp::Ordering;

/// Name, accepted argument counts and the form shown in errors.
const FUNCTIONS: &[(&str, usize, usize, &str)] = &[
    ("hex", 1, 1, "hex(n)"),
    ("bin", 1, 1, "bin(n)"),
    ("oct", 1, 1, "oct(n)"),
    ("dec", 1, 1, "dec(n)"),
    ("int", 1, 2, "int(\"ff\", 16)"),
    ("float", 1, 1, "float(x)"),
    ("abs", 1, 1, "abs(x)"),
    ("sign", 1, 1, "sign(x)"),
    ("floor", 1, 1, "floor(x)"),
    ("ceil", 1, 1, "ceil(x)"),
    ("trunc", 1, 1, "trunc(x)"),
    ("round", 1, 2, "round(x, digits)"),
    ("sqrt", 1, 1, "sqrt(x)"),
    ("cbrt", 1, 1, "cbrt(x)"),
    ("pow", 2, 2, "pow(x, y)"),
    ("exp", 1, 1, "exp(x)"),
    ("ln", 1, 1, "ln(x)"),
    ("log", 1, 2, "log(x, base)"),
    ("log2", 1, 1, "log2(x)"),
    ("log10", 1, 1, "log10(x)"),
    ("sin", 1, 1, "sin(x)"),
    ("cos", 1, 1, "cos(x)"),
    ("tan", 1, 1, "tan(x)"),
    ("asin", 1, 1, "asin(x)"),
    ("acos", 1, 1, "acos(x)"),
    ("atan", 1, 1, "atan(x)"),
    ("atan2", 2, 2, "atan2(y, x)"),
    ("sinh", 1, 1, "sinh(x)"),
    ("cosh", 1, 1, "cosh(x)"),
    ("tanh", 1, 1, "tanh(x)"),
    ("deg", 1, 1, "deg(radians)"),
    ("rad", 1, 1, "rad(degrees)"),
    ("hypot", 2, 2, "hypot(x, y)"),
    ("fact", 1, 1, "fact(n)"),
    ("max", 1, 99, "max(a, b, …)"),
    ("min", 1, 99, "min(a, b, …)"),
    ("sum", 1, 99, "sum(a, b, …)"),
    ("avg", 1, 99, "avg(a, b, …)"),
    ("gcd", 2, 99, "gcd(a, b, …)"),
    ("lcm", 2, 99, "lcm(a, b, …)"),
    ("popcount", 1, 1, "popcount(n)"),
    ("clz", 1, 1, "clz(n)"),
    ("ctz", 1, 1, "ctz(n)"),
    ("bitlen", 1, 1, "bitlen(n)"),
    ("bit", 2, 2, "bit(n, index)"),
    ("rotl", 2, 2, "rotl(u32(n), count)"),
    ("rotr", 2, 2, "rotr(u32(n), count)"),
    ("bswap", 1, 1, "bswap(u32(n))"),
    ("kb", 1, 1, "kb(size)"),
    ("mb", 1, 1, "mb(size)"),
    ("gb", 1, 1, "gb(size)"),
    ("tb", 1, 1, "tb(size)"),
    ("kib", 1, 1, "kib(size)"),
    ("mib", 1, 1, "mib(size)"),
    ("gib", 1, 1, "gib(size)"),
    ("tib", 1, 1, "tib(size)"),
    ("len", 1, 1, "len(text)"),
    ("upper", 1, 1, "upper(text)"),
    ("lower", 1, 1, "lower(text)"),
    ("trim", 1, 1, "trim(text)"),
    ("reverse", 1, 1, "reverse(text)"),
    ("ord", 1, 1, "ord(\"A\")"),
    ("chr", 1, 1, "chr(65)"),
    ("base64", 1, 1, "base64(text)"),
    ("unbase64", 1, 1, "unbase64(text)"),
    ("tohex", 1, 1, "tohex(text)"),
    ("fromhex", 1, 1, "fromhex(text)"),
    ("urlencode", 1, 1, "urlencode(text)"),
    ("urldecode", 1, 1, "urldecode(text)"),
    ("md5", 1, 1, "md5(text)"),
    ("sha1", 1, 1, "sha1(text)"),
    ("sha256", 1, 1, "sha256(text)"),
    ("crc32", 1, 1, "crc32(text)"),
];

fn width_named(name: &str) -> Option<Width> {
    let signed = name.starts_with('i');
    let bits = name.strip_prefix(['i', 'u'])?;
    matches!(bits, "8" | "16" | "32" | "64" | "128").then(|| Width { bits: bits.parse().unwrap_or(64), signed })
}

pub fn exists(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    width_named(&name).is_some() || FUNCTIONS.iter().any(|f| f.0 == name)
}

#[inline(never)]
pub fn call(written: &str, args: &[Value]) -> CalcResult<Value> {
    let name = written.to_ascii_lowercase();
    if let Some(width) = width_named(&name) {
        return match args {
            [value] => {
                let value = number(value)?;
                // Casting drops the fraction, as in C.
                let whole = Number::integer(whole(&value, |v| v.trunc(), f64::trunc)?);
                Ok(Value::Number(whole.with_width(Some(width))))
            }
            _ => err("err_arguments", format!("{name}(n)")),
        };
    }
    let Some((_, least, most, usage)) = FUNCTIONS.iter().find(|f| f.0 == name) else {
        return err("err_function", written);
    };
    if args.len() < *least || args.len() > *most {
        return err("err_arguments", usage);
    }
    match &args[0] {
        Value::Text(text) if name != "max" && name != "min" => text_function(&name, text, args, usage),
        _ => number_function(&name, args, usage),
    }
}

fn text(value: impl Into<String>) -> CalcResult<Value> {
    Ok(Value::Text(value.into()))
}

fn float(value: f64) -> CalcResult<Value> {
    Ok(Value::Number(Number::float(value)?))
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn utf8(bytes: Option<Vec<u8>>, name: &str) -> CalcResult<Value> {
    match bytes.map(String::from_utf8) {
        Some(Ok(decoded)) => text(decoded),
        _ => err("err_decode", name),
    }
}

#[inline(never)]
fn text_function(name: &str, input: &str, args: &[Value], usage: &str) -> CalcResult<Value> {
    match name {
        "len" => Ok(Value::integer(input.chars().count())),
        "upper" => text(input.to_uppercase()),
        "lower" => text(input.to_lowercase()),
        "trim" => text(input.trim()),
        "reverse" => text(input.chars().rev().collect::<String>()),
        "ord" => match input.chars().next() {
            Some(c) => Ok(Value::integer(c as u32)),
            None => err("err_arguments", usage),
        },
        "base64" => text(STANDARD.encode(input)),
        "unbase64" => {
            let compact: String = input.split_whitespace().collect();
            let decoded = [STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD].iter().find_map(|engine| engine.decode(&compact).ok());
            utf8(decoded, name)
        }
        "tohex" => text(to_hex(input.as_bytes())),
        "fromhex" => {
            let digits: Vec<u32> = match input.chars().filter(|c| !c.is_whitespace()).map(|c| c.to_digit(16)).collect() {
                Some(digits) => digits,
                None => return err("err_decode", name),
            };
            let bytes = (digits.len() % 2 == 0).then(|| digits.chunks(2).map(|pair| (pair[0] * 16 + pair[1]) as u8).collect());
            utf8(bytes, name)
        }
        "urlencode" => {
            let mut out = String::new();
            for byte in input.bytes() {
                if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                    out.push(byte as char);
                } else {
                    out.push_str(&format!("%{byte:02X}"));
                }
            }
            if out.len() > MAX_TEXT { err("err_too_large", "") } else { text(out) }
        }
        "urldecode" => {
            let bytes = input.as_bytes();
            let mut out = Vec::new();
            let mut i = 0;
            while i < bytes.len() {
                let pair = bytes.get(i + 1..i + 3).filter(|_| bytes[i] == b'%');
                let decoded = pair.and_then(|p| std::str::from_utf8(p).ok()).and_then(|p| u8::from_str_radix(p, 16).ok());
                out.push(match (decoded, bytes[i]) {
                    (Some(byte), _) => byte,
                    (None, b'+') => b' ',
                    (None, byte) => byte,
                });
                i += if decoded.is_some() { 3 } else { 1 };
            }
            utf8(Some(out), name)
        }
        "md5" => text(to_hex(&md5::Md5::digest(input))),
        "sha1" => text(to_hex(&sha1::Sha1::digest(input))),
        "sha256" => text(to_hex(&sha2::Sha256::digest(input))),
        "crc32" => text(format!("{:08x}", crc32fast::hash(input.as_bytes()))),
        "int" => {
            let radix = match args.get(1) {
                Some(radix) => integer(&number(radix)?)?.to_u32().filter(|r| (2..=36).contains(r)),
                None => Some(10),
            };
            let Some(radix) = radix else { return err("err_arguments", usage) };
            let lower = input.trim().to_ascii_lowercase();
            let digits = match radix {
                16 => lower.strip_prefix("0x").unwrap_or(&lower),
                8 => lower.strip_prefix("0o").unwrap_or(&lower),
                2 => lower.strip_prefix("0b").unwrap_or(&lower),
                _ => &lower,
            };
            match BigInt::from_str_radix(digits, radix) {
                Ok(value) => Ok(Value::Number(Number::exact(BigRational::from_integer(value))?)),
                Err(_) => err("err_number", input),
            }
        }
        _ => err("err_needs_number", format!("\"{input}\"")),
    }
}

/// Rounds to an integer, exactly where the value is exact.
fn whole(value: &Number, exact: fn(&BigRational) -> BigRational, float: fn(f64) -> f64) -> CalcResult<BigInt> {
    match &value.real {
        Real::Exact(value) => Ok(exact(value).to_integer()),
        Real::Float(value) => match num_traits::FromPrimitive::from_f64(float(*value)) {
            Some(value) => Ok(value),
            None => err("err_too_large", ""),
        },
    }
}

/// Rounds away the noise that makes `sin(180°)` print as 1.2e-16.
fn trigonometric(value: f64) -> CalcResult<Value> {
    if value.abs() > 1e15 {
        return err("err_undefined", "");
    }
    float(if value.abs() < 1e-15 { 0.0 } else { value })
}

fn logarithm(value: &Number, base: Option<f64>) -> CalcResult<Value> {
    if value.is_zero() || value.to_f64() < 0.0 {
        return err("err_undefined", "");
    }
    // An exact integer can exceed the range of a float, so take out its magnitude first.
    let (scaled, shift) = match (&value.real, value.to_f64().is_finite()) {
        (Real::Exact(exact), false) => {
            let shift = exact.numer().bits() - 64;
            ((exact.numer() >> shift).to_f64().unwrap_or(1.0), shift as f64)
        }
        _ => (value.to_f64(), 0.0),
    };
    float(match base {
        None => scaled.ln() + shift * std::f64::consts::LN_2,
        Some(2.0) => scaled.log2() + shift,
        Some(10.0) => scaled.log10() + shift * std::f64::consts::LOG10_2,
        Some(base) if base > 0.0 && base != 1.0 => (scaled.ln() + shift * std::f64::consts::LN_2) / base.ln(),
        Some(_) => return err("err_undefined", ""),
    })
}

pub fn factorial(value: &Number) -> CalcResult<Value> {
    match integer(value)?.to_u32() {
        // 1700! still fits the integer limit.
        Some(n) if n <= 1_700 => {
            let product = (2..=n).fold(BigInt::one(), |product, factor| product * factor);
            Ok(Value::Number(Number::exact(BigRational::from_integer(product))?))
        }
        Some(_) => err("err_too_large", ""),
        None => err("err_undefined", ""),
    }
}

/// The unsigned bits of an integer and its size, 64 unless given.
fn bits_of(value: &Number) -> CalcResult<(BigInt, Width)> {
    let raw = integer(value)?;
    let width = value.width.unwrap_or(Width { bits: 64, signed: false });
    let unsigned = Width { signed: false, ..width }.wrap(&raw);
    if value.width.is_none() && !raw.is_negative() && raw != unsigned {
        return err("err_width", "");
    }
    Ok((unsigned, width))
}

fn number_function(name: &str, args: &[Value], usage: &str) -> CalcResult<Value> {
    if name == "max" || name == "min" {
        let wanted = if name == "max" { Ordering::Greater } else { Ordering::Less };
        let mut best = &args[0];
        for value in &args[1..] {
            if compare(value, best)? == wanted {
                best = value;
            }
        }
        return Ok(best.clone());
    }
    let first = number(&args[0])?;
    let x = first.to_f64();
    let second = args.get(1).map(number).transpose()?;
    let same_unit = |value: Number| Ok(Value::Number(value.with_bytes(first.bytes)));
    let integers = || args.iter().map(|arg| integer(&number(arg)?)).collect::<CalcResult<Vec<_>>>();
    match name {
        "hex" | "bin" | "oct" | "dec" => {
            integer(&first)?;
            let radix = match name {
                "hex" => 16,
                "bin" => 2,
                "oct" => 8,
                _ => 10,
            };
            Ok(Value::Number(Number { radix, ..first }))
        }
        "int" | "trunc" => same_unit(Number::integer(whole(&first, |v| v.trunc(), f64::trunc)?)),
        "floor" => same_unit(Number::integer(whole(&first, |v| v.floor(), f64::floor)?)),
        "ceil" => same_unit(Number::integer(whole(&first, |v| v.ceil(), f64::ceil)?)),
        "float" => float(x),
        "round" => {
            let Some(digits) = second.as_ref().map_or(Some(0), |d| d.as_integer().and_then(|d| d.to_i32())).filter(|d| d.abs() <= 30) else {
                return err("err_arguments", usage);
            };
            let scale = num_traits::Pow::pow(&BigRational::from_integer(10.into()), digits);
            let exact = match &first.real {
                Real::Exact(value) => value.clone(),
                // Rounding the displayed digits gives 1.01 for round(1.005 as float, 2), as people expect.
                Real::Float(value) => exact_from_decimal(format_float(*value).trim_start_matches('-'))
                    .map(|v| if *value < 0.0 { -v } else { v })
                    .unwrap_or_default(),
            };
            same_unit(Number::exact((exact * &scale).round() / scale)?)
        }
        "abs" => match &first.real {
            Real::Exact(value) => same_unit(Number::exact(value.abs())?.with_width(first.width)),
            Real::Float(value) => float(value.abs()),
        },
        "sign" => Ok(Value::integer(if first.is_zero() { 0 } else if x < 0.0 { -1 } else { 1 })),
        "sqrt" => {
            if let Real::Exact(value) = &first.real {
                if !value.is_negative() {
                    let (top, bottom) = (value.numer().sqrt(), value.denom().sqrt());
                    if &(&top * &top) == value.numer() && &(&bottom * &bottom) == value.denom() {
                        return Ok(Value::Number(Number::exact(BigRational::new(top, bottom))?));
                    }
                }
            }
            float(x.sqrt())
        }
        "cbrt" => float(x.cbrt()),
        "pow" => Ok(Value::Number(power(&first, &second.unwrap_or(first.clone()))?.with_width(first.width))),
        "exp" => float(x.exp()),
        "ln" => logarithm(&first, None),
        "log2" => logarithm(&first, Some(2.0)),
        "log10" => logarithm(&first, Some(10.0)),
        "log" => logarithm(&first, Some(second.map_or(10.0, |base| base.to_f64()))),
        "sin" => trigonometric(x.sin()),
        "cos" => trigonometric(x.cos()),
        "tan" => trigonometric(x.tan()),
        "asin" => float(x.asin()),
        "acos" => float(x.acos()),
        "atan" => float(x.atan()),
        "atan2" => float(x.atan2(second.map_or(1.0, |v| v.to_f64()))),
        "sinh" => float(x.sinh()),
        "cosh" => float(x.cosh()),
        "tanh" => float(x.tanh()),
        "deg" => float(x.to_degrees()),
        "rad" => float(x.to_radians()),
        "hypot" => float(x.hypot(second.map_or(0.0, |v| v.to_f64()))),
        "fact" => factorial(&first),
        "sum" | "avg" => {
            let mut total = first;
            for value in &args[1..] {
                total = number(&arithmetic("+", &total, &number(value)?)?)?;
            }
            if name == "sum" {
                return Ok(Value::Number(total));
            }
            arithmetic("/", &total, &Number::integer(args.len()))
        }
        "gcd" => Ok(Value::integer(integers()?.iter().fold(BigInt::zero(), |a, b| a.gcd(b)))),
        "lcm" => {
            let mut total = BigInt::one();
            for value in integers()? {
                total = total.lcm(&value);
                if total.bits() > MAX_BITS {
                    return err("err_too_large", "");
                }
            }
            Ok(Value::integer(total))
        }
        "popcount" => Ok(Value::integer(bits_of(&first)?.0.magnitude().count_ones())),
        "clz" => {
            let (bits, width) = bits_of(&first)?;
            Ok(Value::integer(u64::from(width.bits) - bits.bits()))
        }
        "ctz" => {
            let (bits, width) = bits_of(&first)?;
            Ok(Value::integer(bits.trailing_zeros().unwrap_or(u64::from(width.bits))))
        }
        "bitlen" => Ok(Value::integer(integer(&first)?.bits())),
        "bit" => {
            let index = integers()?[1].to_u64();
            match index {
                Some(index) => Ok(Value::integer(i32::from(integer(&first)?.bit(index)))),
                None => err("err_arguments", usage),
            }
        }
        "rotl" | "rotr" => {
            let (bits, width) = bits_of(&first)?;
            let size = BigInt::from(width.bits);
            let left = if name == "rotl" { integers()?[1].clone() } else { -integers()?[1].clone() };
            let count = left.mod_floor(&size).to_u32().unwrap_or(0);
            let rotated = (&bits << count) | (&bits >> (width.bits - count));
            Ok(Value::Number(Number::integer(rotated).with_width(Some(width))))
        }
        "bswap" => {
            let (bits, width) = bits_of(&first)?;
            let mut bytes = bits.to_bytes_le().1;
            bytes.resize(width.bits as usize / 8, 0);
            let swapped = BigInt::from_bytes_be(num_bigint::Sign::Plus, &bytes);
            Ok(Value::Number(Number { radix: first.radix, ..Number::integer(swapped).with_width(Some(width)) }))
        }
        // `1GB.mib` is a plain number of MiB.
        "kb" | "mb" | "gb" | "tb" | "kib" | "mib" | "gib" | "tib" => {
            let unit = Number::integer(unit_bytes(name).unwrap_or_default());
            arithmetic("/", &first.with_bytes(false), &unit)
        }
        "chr" => match integer(&first)?.to_u32().and_then(char::from_u32) {
            Some(c) => text(c),
            None => err("err_arguments", usage),
        },
        _ => err("err_needs_text", usage),
    }
}
