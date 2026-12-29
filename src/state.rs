//! The sheet held in memory, its saved copy, and shared text helpers.

use crate::sheet::Sheet;
use crate::value::{bit_view, format_radix, format_size, grouped, CalcError, Value};
use std::sync::{Mutex, MutexGuard};
use wox_plugin::*;

const FILE: &str = "sheet.json";

pub struct State {
    pub sheet: Sheet,
    /// The open calculator window, if any.
    pub window: Option<String>,
    /// Line whose details are shown.
    pub focused: u32,
    /// What was copied last, marked until the next change.
    pub copied: Option<String>,
    pub help: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Runs `work` with the state, loading the saved sheet on first use.
pub fn with<T>(ctx: &Context, api: &WoxApi, work: impl FnOnce(&mut State) -> T) -> T {
    let mut guard: MutexGuard<Option<State>> = STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let state = guard.get_or_insert_with(|| {
        let saved = api.read_data_file(ctx, ReadDataFileOption::new(FILE));
        let sheet = Sheet::load(&saved.data);
        let focused = sheet.lines.last().map_or(0, |line| line.id);
        State { sheet, window: None, focused, copied: None, help: false }
    });
    work(state)
}

pub fn save(ctx: &Context, api: &WoxApi, sheet: &Sheet) {
    let saved = api.write_data_file(ctx, WriteDataFileOption::text(FILE, sheet.save()));
    if !saved.success {
        api.log(ctx, LogLevel::Error, format!("saving the sheet failed: {}", saved.err_msg));
    }
}

pub fn tr(ctx: &Context, api: &WoxApi, key: &str) -> String {
    api.get_translation(ctx, key)
}

pub fn error_text(ctx: &Context, api: &WoxApi, error: &CalcError) -> String {
    tr(ctx, api, error.key).replace("{0}", &error.detail)
}

/// Shorten to `max` characters on one line.
pub fn clip(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).map(|c| if c.is_control() { ' ' } else { c }).collect();
    if text.chars().nth(max).is_some() {
        out.push('…');
    }
    out
}

pub struct Base {
    pub name: &'static str,
    /// Grouped for reading.
    pub shown: String,
    pub copied: String,
}

/// A size in decimal and binary units, or an integer in the four common bases. Negative values show their two's complement bits.
pub fn bases(value: &Value) -> Vec<Base> {
    let Value::Number(number) = value else { return Vec::new() };
    if number.bytes {
        let (decimal, binary) = (format_size(number.to_f64(), false), format_size(number.to_f64(), true));
        let mut sizes = vec![
            Base { name: "1000", copied: decimal.clone(), shown: decimal },
            Base { name: "1024", copied: binary.clone(), shown: binary },
        ];
        if let Some((integer, width)) = bit_view(number).filter(|(integer, _)| integer.bits() <= 128) {
            let digits = format_radix(&integer, width, 16, false);
            sizes.push(Base { name: "DEC", shown: grouped(&integer.to_string(), 3, ','), copied: integer.to_string() });
            sizes.push(Base { name: "HEX", shown: grouped(&digits, 4, ' '), copied: format_radix(&integer, width, 16, true) });
        }
        return sizes;
    }
    let Some((integer, width)) = bit_view(number) else { return Vec::new() };
    if integer.bits() > 128 {
        return Vec::new();
    }
    [("HEX", 16, 4), ("DEC", 10, 3), ("OCT", 8, 3), ("BIN", 2, 4)]
        .into_iter()
        .map(|(name, radix, group)| {
            if radix == 10 {
                let text = integer.to_string();
                return Base { name, shown: grouped(&text, group, ','), copied: text };
            }
            let digits = format_radix(&integer, width, radix, false);
            let digits = if radix == 2 { format!("{digits:0>size$}", size = digits.len().next_multiple_of(4)) } else { digits };
            Base { name, shown: grouped(&digits, group, ' '), copied: format_radix(&integer, width, radix, true) }
        })
        .collect()
}
