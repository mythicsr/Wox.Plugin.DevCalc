//! Instant results in the Wox search box.

use crate::sheet::{run_line, Outcome};
use crate::state::{bases, clip, error_text, tr, with};
use crate::window;
use wox_plugin::*;

const RECENT_LINES: usize = 5;

fn icon() -> WoxImage {
    WoxImage::relative_path("images/app.svg")
}

pub fn query(ctx: &Context, api: &WoxApi, query: &Query) -> QueryResponse {
    let text = query.search.trim();
    let results = if text.is_empty() { recent(ctx, api) } else { calculate(ctx, api, text) };
    let count = results.len() as i64;
    let ordered = results.into_iter().zip(0..).map(|(result, rank)| result.with_score(count - rank)).collect();
    QueryResponse::from_results(ordered)
}

fn copy_action(ctx: &Context, api: &WoxApi, text: String) -> QueryResultAction {
    api.action(ctx, tr(ctx, api, "copy"), move |ctx, api, _| api.copy(ctx, CopyParams::text(text.clone())))
        .with_icon(WoxImage::emoji("📋"))
        .with_default(true)
}

/// Opens the window, adding `text` to it as new lines.
fn window_action(ctx: &Context, api: &WoxApi, text: Vec<String>) -> QueryResultAction {
    let name = if text.is_empty() { "open_window" } else { "add_to_window" };
    api.action(ctx, tr(ctx, api, name), move |ctx, api, _| window::open(ctx, api, &text)).with_icon(WoxImage::emoji("🧮"))
}

fn open_result(ctx: &Context, api: &WoxApi, text: Vec<String>) -> QueryResult {
    let name = if text.is_empty() { "open_window" } else { "add_to_window" };
    QueryResult::new(tr(ctx, api, name))
        .with_id("window")
        .with_subtitle(tr(ctx, api, "window_hint"))
        .with_icon(icon())
        .with_actions(vec![window_action(ctx, api, text).with_default(true)])
}

fn recent(ctx: &Context, api: &WoxApi) -> Vec<QueryResult> {
    let mut results = vec![open_result(ctx, api, Vec::new())];
    let lines: Vec<(usize, String, Outcome)> = with(ctx, api, |state| {
        let outcomes = state.sheet.run();
        state.sheet.lines.iter().zip(outcomes).enumerate().map(|(i, (line, outcome))| (i + 1, line.text.clone(), outcome)).collect()
    });
    let values = lines.into_iter().rev().filter_map(|(n, text, outcome)| match outcome {
        Outcome::Value { value, .. } => Some((n, text, value)),
        _ => None,
    });
    for (n, text, value) in values.take(RECENT_LINES) {
        results.push(
            QueryResult::new(clip(&value.display(), 200))
                .with_id(format!("line-{n}"))
                .with_subtitle(format!("${n}  {}", clip(&text, 200)))
                .with_icon(icon())
                .with_actions(vec![copy_action(ctx, api, value.copy_text()), window_action(ctx, api, Vec::new())]),
        );
    }
    results
}

/// Splits `a = 5; a * 2` into lines, leaving semicolons in strings alone.
fn statements(text: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut quote = None;
    for c in text.chars() {
        match (quote, c) {
            (None, ';' | '；' | '\n') => {
                parts.push(String::new());
                continue;
            }
            (None, '"' | '\'') => quote = Some(c),
            (Some(open), c) if open == c => quote = None,
            _ => {}
        }
        if let Some(part) = parts.last_mut() {
            part.push(c);
        }
    }
    parts.into_iter().map(|part| part.trim().to_string()).filter(|part| !part.is_empty()).collect()
}

fn calculate(ctx: &Context, api: &WoxApi, text: &str) -> Vec<QueryResult> {
    let statements = statements(text);
    // Variables, formulas and `$n` from the window also work here.
    let mut scope = with(ctx, api, |state| state.sheet.scope());
    let mut outcome = Outcome::Empty;
    for statement in &statements {
        outcome = run_line(statement, &mut scope);
        if matches!(outcome, Outcome::Error(_)) {
            break;
        }
    }
    let open = open_result(ctx, api, statements.clone());
    let value = match outcome {
        Outcome::Value { value, suspicious_xor } => (value, suspicious_xor),
        Outcome::Empty => return vec![open],
        Outcome::Function(signature) => {
            return vec![QueryResult::new(format!("ƒ {signature}"))
                .with_id("function")
                .with_subtitle(tr(ctx, api, "function_hint"))
                .with_icon(icon())
                .with_actions(vec![window_action(ctx, api, statements).with_default(true)])];
        }
        Outcome::Error(error) => {
            return vec![
                QueryResult::new(error_text(ctx, api, &error)).with_id("error").with_subtitle(clip(text, 200)).with_icon(icon()),
                open,
            ];
        }
    };
    let (value, suspicious_xor) = value;
    let (shown, copied) = (value.display(), value.copy_text());
    let subtitle = if suspicious_xor { tr(ctx, api, "note_xor") } else { clip(text, 200) };
    let mut results = vec![QueryResult::new(clip(&shown, 200))
        .with_id("result")
        .with_subtitle(subtitle)
        .with_icon(icon())
        .with_actions(vec![copy_action(ctx, api, copied.clone()), window_action(ctx, api, statements)])];
    for base in bases(&value).into_iter().filter(|base| base.copied != copied) {
        results.push(
            QueryResult::new(base.shown)
                .with_id(base.name)
                .with_subtitle(match base.name {
                    "1000" => tr(ctx, api, "units_1000"),
                    "1024" => tr(ctx, api, "units_1024"),
                    name => name.to_string(),
                })
                .with_icon(icon())
                .with_actions(vec![copy_action(ctx, api, base.copied)]),
        );
    }
    results.push(open);
    results
}
