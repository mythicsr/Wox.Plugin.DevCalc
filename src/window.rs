//! The multi-line calculator window.

use crate::sheet::{with_unit, Line, Outcome, Sheet};
use crate::state::{bases, clip, error_text, save, tr, with, State};
use crate::highlight::{defined_name, highlight, Kind};
use crate::value::{preview, PreviewKind};
use serde_json::{json, Value as Json};
use std::collections::HashSet;
use wox_plugin::*;

const LEASE: &str = "window";
const RESULT_CHARS: usize = 400;
const TAG_CHARS: usize = 28;
/// Fixed, so moving between lines never resizes the list and hides the focused one.
const DETAILS_HEIGHT: u32 = 124;
const UNIT_BUTTONS: [&str; 9] = ["B", "KB", "MB", "GB", "TB", "KiB", "MiB", "GiB", "TiB"];

fn handler(id: &str) -> Json {
    json!({ "$handler": id })
}

fn button(key: &str, label: String, disabled: bool) -> Json {
    json!({"type": "button", "key": key, "props": {"label": label, "variant": "secondary", "disabled": disabled, "onPress": handler(key)}})
}

/// Line numbers and base names. The theme's accent can be plain white or black.
fn label_color() -> Json {
    json!({"light": "#7c3aed", "dark": "#b69cff"})
}

fn part_color(kind: Kind) -> Json {
    match kind {
        Kind::Number | Kind::Constant => json!({"light": "#0550ae", "dark": "#79c0ff"}),
        Kind::Unit => json!({"light": "#0f766e", "dark": "#5eead4"}),
        Kind::Variable => json!({"light": "#9a3412", "dark": "#ffa657"}),
        Kind::Function => json!({"light": "#b3128a", "dark": "#ff8fd0"}),
        Kind::Line => label_color(),
        Kind::Text => json!({"light": "#1a7f37", "dark": "#8ddb8c"}),
        Kind::Operator | Kind::Space => json!("$text"),
        Kind::Comment => json!("$textSecondary"),
    }
}

/// A tinted tag, so that 1,000-based and 1,024-based sizes are told apart by colour as well as by unit.
fn preview_tag(kind: PreviewKind, text: &str) -> Json {
    let (color, fill) = match kind {
        PreviewKind::Decimal | PreviewKind::Grouped => (json!({"light": "#0550ae", "dark": "#9ecbff"}), "#388bfd2e"),
        PreviewKind::Binary | PreviewKind::Hex => (json!({"light": "#9a3412", "dark": "#ffc08a"}), "#f0883e2e"),
    };
    json!({"type": "text", "props": {"text": text, "style": {"color": color, "backgroundColor": fill, "maxLines": 1, "fontSize": 13,
        "fontWeight": "semibold", "padding": {"horizontal": 6, "vertical": 1}, "borderRadius": 5}}})
}

fn result_cell(ctx: &Context, api: &WoxApi, outcome: &Outcome, id: u32, copied: bool) -> Json {
    let (text, color, monospace) = match outcome {
        Outcome::Empty => (String::new(), json!("$textSecondary"), false),
        Outcome::Value { value, .. } => (value.display(), json!("$text"), true),
        Outcome::Function(signature) => (format!("ƒ {signature}"), json!("$accent"), true),
        Outcome::Error(error) => (error_text(ctx, api, error), json!("$error"), false),
    };
    let copyable = matches!(outcome, Outcome::Value { .. });
    let mut children = Vec::new();
    if copied {
        children.push(json!({"type": "text", "props": {"text": tr(ctx, api, "copied"), "style": {"color": "$success", "fontSize": 12}}}));
    }
    let main = json!({"type": "text", "props": {"text": clip(&text, RESULT_CHARS), "style": {
        "color": color, "maxLines": 1, "fontSize": if monospace { 16 } else { 12 }, "fontFamily": if monospace { "monospace" } else { "ui" }}}});
    // Tags past the edge of the cell are left out; the details panel has every form.
    let mut room = TAG_CHARS;
    let tags: Vec<Json> = match outcome {
        Outcome::Value { value, .. } => preview(value).iter().take_while(|(_, text)| {
            let fits = text.len() <= room;
            room = room.saturating_sub(text.len());
            fits
        }).map(|(kind, text)| preview_tag(*kind, text)).collect(),
        _ => Vec::new(),
    };
    children.push(if tags.is_empty() {
        main
    } else {
        json!({"type": "column", "props": {"style": {"alignItems": "end", "gap": 2}}, "children": [main,
            {"type": "row", "props": {"style": {"gap": 6}}, "children": tags}]})
    });
    let mut props = json!({"style": {"flex": 4, "gap": 8, "alignItems": "center", "justifyContent": "end",
        "padding": {"horizontal": 8, "vertical": 2}, "borderRadius": 6, "overflow": "hidden"}});
    if copyable {
        props["onPress"] = handler("copy");
        props["label"] = json!(tr(ctx, api, "copy"));
        props["hoverStyle"] = json!({"backgroundColor": "$hover"});
    }
    json!({"type": "row", "key": format!("c{id}"), "props": props, "children": children})
}

const LINE_HEIGHT: u32 = 20;
/// Longer lines scroll inside their field, where coloured parts could not follow.
const COLORED_ROWS: u32 = 6;
/// Coloured parts in the whole window; later lines stay plain. Wox accepts 5,000 nodes, 200 lines need
/// about 2,650 without colours, and every part slows down typing a little.
const MAX_PARTS: usize = 1_200;
const MIN_WIDTH: f64 = 720.0;
/// Room for text in the expression field of a window `MIN_WIDTH` wide.
const FIELD_WIDTH: f64 = 310.0;

/// Rows the text can wrap to, estimated generously because the plugin cannot measure fonts.
fn field_rows(text: &str) -> u32 {
    let width: f64 = text
        .chars()
        .map(|c| match c {
            ' ' | '.' | ',' | ':' | ';' | '\'' | '!' | '|' | '(' | ')' | '[' | ']' | 'f' | 'i' | 'j' | 'l' | 'r' | 't' | 'I' => 6.5,
            'm' | 'w' | 'M' | 'W' | '@' | '%' => 15.0,
            'A'..='Z' | '+' | '<' | '>' | '=' | '~' | '#' | '&' => 11.5,
            c if c.is_ascii() => 10.0,
            _ => 17.0,
        })
        .sum();
    // Wrapping at words leaves part of each row empty.
    if width <= FIELD_WIDTH { 1 } else { (width * 1.25 / FIELD_WIDTH).ceil() as u32 }
}

fn field_height(text: &str) -> u32 {
    field_rows(text).min(COLORED_ROWS) * LINE_HEIGHT + 14
}

/// Wox fields have one text colour, so the coloured parts are drawn over a field with faint text.
/// The faint text shows what an input method is composing before the plugin hears of it.
fn expression_field(ctx: &Context, api: &WoxApi, index: usize, line: &Line, state: &State, names: &HashSet<String>, budget: &mut usize) -> Json {
    let id = line.id;
    let height = field_height(&line.text);
    let mut parts: Vec<(Kind, String)> = Vec::new();
    if field_rows(&line.text) <= COLORED_ROWS {
        for (kind, text) in highlight(&line.text, names) {
            match parts.last_mut() {
                Some((_, joined)) if kind == Kind::Space => joined.push_str(&text),
                _ => parts.push((kind, text)),
            }
        }
    }
    let colored = !parts.is_empty() && parts.len() <= *budget;
    let field = json!({"type": "text-field", "key": format!("f{id}"), "props": {
        "value": line.text, "label": format!("${}", index + 1), "autofocus": state.focused == id,
        "placeholder": if index == 0 && state.sheet.is_blank() { tr(ctx, api, "placeholder") } else { String::new() },
        // At least two, so that pasted line breaks survive and `edit` can split them.
        "maxLines": COLORED_ROWS, "onChange": handler("edit"),
        "style": {"top": 0, "left": 0, "right": 0, "bottom": 0, "height": height, "fontSize": 16, "color": if colored { "#80808040" } else { "$text" }, "borderColor": "#00000000", "backgroundColor": "#00000000"}}});
    let mut layers = vec![field];
    if colored {
        *budget -= parts.len();
        let spans: Vec<Json> = parts.into_iter()
            .map(|(kind, text)| json!({"type": "span", "props": {"text": text, "style": {"color": part_color(kind)}}})).collect();
        layers.push(json!({"type": "text", "key": format!("h{id}"), "props": {"text": "",
            "style": {"top": 6, "left": 8, "right": 8, "fontSize": 16, "lineHeight": LINE_HEIGHT}}, "children": spans}));
    }
    json!({"type": "stack", "props": {"style": {"flex": 5, "height": height}}, "children": layers})
}

fn line_row(ctx: &Context, api: &WoxApi, index: usize, line: &Line, outcome: &Outcome, state: &State, names: &HashSet<String>, budget: &mut usize) -> Json {
    let id = line.id;
    let mut shortcuts = vec![
        json!({"key": "enter", "onPress": handler("enter")}),
        json!({"key": "up", "onPress": handler("up")}),
        json!({"key": "down", "onPress": handler("down")}),
        json!({"key": "mod+d", "onPress": handler("remove")}),
        json!({"key": "mod+enter", "onPress": handler("copy")}),
    ];
    if line.text.is_empty() {
        shortcuts.push(json!({"key": "backspace", "onPress": handler("remove_back")}));
    }
    let focused = state.focused == id;
    let copied = state.copied.as_deref() == Some(format!("c{id}").as_str());
    let striped = if index % 2 == 0 { json!("#80808014") } else { json!("#00000000") };
    json!({"type": "row", "key": format!("r{id}"), "props": {
        "shortcuts": shortcuts,
        "onFocusChange": handler("focus"),
        "style": {"gap": 6, "alignItems": "center", "padding": {"left": 10, "right": 6, "vertical": 5}, "borderRadius": 8,
            "backgroundColor": striped, "borderWidth": 1, "borderColor": if focused { "$accent" } else { "#00000000" }}
    }, "children": [
        {"type": "text", "props": {"text": format!("${}", index + 1), "style": {"width": 34, "fontSize": 12, "color": label_color(), "fontWeight": "semibold"}}},
        expression_field(ctx, api, index, line, state, names, budget),
        {"type": "text", "props": {"text": if *outcome == Outcome::Empty { "" } else { "=" }, "style": {"color": "$textSecondary", "fontSize": 16}}},
        result_cell(ctx, api, outcome, id, copied),
        {"type": "icon-button", "key": format!("x{id}"), "props": {"icon": "control.close", "label": tr(ctx, api, "remove_line"),
            "onPress": handler("remove"), "style": {"width": 28}}}
    ]})
}

/// Details of the focused line: every base of an integer, or the whole message or text.
fn details(ctx: &Context, api: &WoxApi, outcome: Option<&Outcome>, copied: Option<&str>) -> Json {
    let note = |text: String, color: Json| json!({"type": "text", "props": {"text": text, "selectable": true, "style": {"color": color, "fontSize": 13, "maxLines": 4}}});
    let mut children = Vec::new();
    match outcome {
        Some(Outcome::Value { value, suspicious_xor }) => {
            if *suspicious_xor {
                children.push(note(tr(ctx, api, "note_xor"), json!("$warning")));
            }
            for base in bases(value) {
                let mut row = vec![
                    json!({"type": "text", "props": {"text": base.name, "style": {"width": 40, "fontSize": 12, "color": label_color(), "fontWeight": "semibold"}}}),
                    json!({"type": "text", "props": {"text": base.shown, "style": {"flex": 1, "fontFamily": "monospace", "fontSize": 13, "maxLines": 1}}}),
                ];
                if copied == Some(base.name) {
                    row.push(json!({"type": "text", "props": {"text": tr(ctx, api, "copied"), "style": {"color": "$success", "fontSize": 12}}}));
                }
                children.push(json!({"type": "row", "key": base.name, "props": {"label": format!("{} {}", tr(ctx, api, "copy"), base.name),
                    "onPress": handler("copy_base"), "hoverStyle": {"backgroundColor": "$hover"},
                    "style": {"gap": 8, "alignItems": "center", "padding": {"horizontal": 6, "vertical": 3}, "borderRadius": 4}}, "children": row}));
            }
            if children.is_empty() {
                children.push(note(clip(&value.display(), 2_000), json!("$text")));
            }
        }
        Some(Outcome::Error(error)) => children.push(note(error_text(ctx, api, error), json!("$error"))),
        Some(Outcome::Function(_)) => children.push(note(tr(ctx, api, "function_hint"), json!("$textSecondary"))),
        _ => children.push(note(tr(ctx, api, "keys_hint"), json!("$textSecondary"))),
    }
    json!({"type": "column", "key": "details", "props": {"style": {"height": DETAILS_HEIGHT, "gap": 1, "padding": 8, "overflow": "hidden", "backgroundColor": "$surface", "borderRadius": 8, "alignItems": "stretch"}}, "children": children})
}

/// One press adds a unit to the focused line.
fn unit_bar(ctx: &Context, api: &WoxApi) -> Json {
    let mut children = vec![json!({"type": "text", "props": {"text": tr(ctx, api, "add_unit"), "style": {"color": "$textSecondary", "fontSize": 12, "padding": {"top": 6, "right": 4}}}})];
    children.extend(UNIT_BUTTONS.map(|unit| {
        json!({"type": "button", "key": format!("u{unit}"), "props": {"label": unit, "variant": "secondary", "onPress": handler("unit"),
            "style": {"height": 28, "fontSize": 12, "borderColor": "#80808066", "borderWidth": 1, "borderRadius": 6},
            "hoverStyle": {"backgroundColor": "#80808044"}}})
    }));
    json!({"type": "row", "key": "units", "props": {"wrap": true, "style": {"gap": 4, "alignItems": "center"}}, "children": children})
}

/// Keeps the window above other windows.
fn pin_button(ctx: &Context, api: &WoxApi, pinned: bool) -> Json {
    json!({"type": "icon-button", "key": "pin", "props": {"icon": if pinned { "control.pin-filled" } else { "control.pin" },
        "label": tr(ctx, api, if pinned { "unpin" } else { "pin" }), "onPress": handler("pin"),
        "style": {"width": 34, "color": if pinned { label_color() } else { json!("$textSecondary") }}}})
}

fn set_pinned(ctx: &Context, api: &WoxApi, window: &str, pinned: bool) {
    let mut options = WindowSetOptionsOption::default();
    options.topmost = Some(pinned);
    let result = api.window_set_options(ctx, window, options);
    if !result.success {
        api.show_toast_msg(ctx, ShowToastMsgOption::new(result.err_msg));
    }
}

fn render(ctx: &Context, api: &WoxApi, state: &State) -> String {
    let title = tr(ctx, api, "plugin_name");
    let outcomes = state.sheet.run();
    let content = if state.help {
        json!({"type": "scroll", "key": "help_text", "props": {"style": {"flex": 1}}, "children": [
            {"type": "markdown", "key": "guide", "props": {"content": tr(ctx, api, "help_text")}}]})
    } else {
        let names = state.sheet.lines.iter().filter_map(|line| defined_name(&line.text)).collect();
        let mut budget = MAX_PARTS;
        let rows: Vec<Json> = state.sheet.lines.iter().zip(&outcomes).enumerate().map(|(i, (line, outcome))| line_row(ctx, api, i, line, outcome, state, &names, &mut budget)).collect();
        json!({"type": "scroll", "key": "lines", "props": {"style": {"flex": 1, "gap": 4, "alignItems": "stretch"}}, "children": rows})
    };
    let mut body = vec![content];
    if !state.help {
        let focused = state.sheet.position(state.focused).and_then(|at| outcomes.get(at));
        body.push(unit_bar(ctx, api));
        body.push(details(ctx, api, focused, state.copied.as_deref()));
    }
    body.push(json!({"type": "row", "key": "footer", "props": {"style": {"gap": 6, "alignItems": "center"}}, "children": [
        button("help", tr(ctx, api, if state.help { "back" } else { "help" }), false),
        {"type": "spacer"},
        button("restore", tr(ctx, api, "restore"), state.sheet.cleared.is_empty()),
        button("clear", tr(ctx, api, "clear"), state.sheet.is_blank())
    ]}));
    json!({"version": 1, "root": {"type": "column", "props": {"style": {"flex": 1, "alignItems": "stretch"},
        "shortcuts": [{"key": "mod+l", "onPress": handler("clear")}]}, "children": [
        {"type": "window-titlebar", "key": "titlebar", "props": {"title": title}, "children": [
            // The first slot sits left of the title.
            {"type": "text", "props": {"text": "", "style": {"width": 1}}},
            pin_button(ctx, api, state.sheet.pinned)]},
        {"type": "column", "key": "body", "props": {"style": {"flex": 1, "padding": 10, "gap": 8, "alignItems": "stretch"}}, "children": body}
    ]}})
    .to_string()
}

fn command(ctx: &Context, api: &WoxApi, window: &str, name: &str, key: String) {
    api.window_content_command(ctx, window, WindowContentCommandOption { command: name.into(), key, ..Default::default() });
}

fn focus(ctx: &Context, api: &WoxApi, window: &str, line: u32) {
    command(ctx, api, window, "focus", format!("f{line}"));
    command(ctx, api, window, "scrollTo", format!("r{line}"));
}

/// Shows the window, adding `texts` as new lines and leaving a blank line to type in.
pub fn open(ctx: &Context, api: &WoxApi, texts: &[String]) {
    let (existing, data, line, pinned) = with(ctx, api, |state| {
        for text in texts {
            state.sheet.append(text);
        }
        let sheet = &mut state.sheet;
        if sheet.lines.last().is_some_and(|line| !line.text.trim().is_empty()) {
            sheet.append("");
        }
        state.focused = sheet.lines.last().map_or(0, |line| line.id);
        state.copied = None;
        state.help = false;
        if !texts.is_empty() {
            save(ctx, api, &state.sheet);
        }
        (state.window.clone(), render(ctx, api, state), state.focused, state.sheet.pinned)
    });
    if let Some(window) = existing {
        if api.window_content_update(ctx, &window, WindowContentUpdateOption { data: data.clone(), ..Default::default() }).success {
            api.window_show(ctx, &window, WindowShowOption { activate: true });
            focus(ctx, api, &window, line);
            return;
        }
    }
    let created = api.create_window(
        ctx,
        CreateWindowOption {
            content: WindowContent::wox_view(data),
            window: WindowOptions {
                title: tr(ctx, api, "plugin_name"),
                presentation: Some(WindowPresentation::Window),
                anchor: Some(WindowAnchor::Center),
                offset_x: Some(0.0),
                offset_y: Some(0.0),
                width: Some(760.0),
                height: Some(620.0),
                min_width: Some(MIN_WIDTH),
                min_height: Some(360.0),
                topmost: Some(pinned),
                resizable: Some(true),
                movable: Some(true),
                ..Default::default()
            },
        },
        on_event,
    );
    if !created.success {
        api.show_toast_msg(ctx, ShowToastMsgOption::new(created.err_msg));
        return;
    }
    // Wox unloads idle plugins, which would leave an open window without its state.
    let mut lease = AcquireKeepAliveOption::new(tr(ctx, api, "keep_alive_reason"));
    lease.key = LEASE.into();
    api.acquire_keep_alive(ctx, lease);
    with(ctx, api, |state| state.window = Some(created.window_id.clone()));
    api.window_show(ctx, &created.window_id, WindowShowOption { activate: true });
    if pinned {
        // Some window managers ignore the option until the window is visible.
        set_pinned(ctx, api, &created.window_id, true);
    }
    focus(ctx, api, &created.window_id, line);
}

#[derive(Default)]
struct Effect {
    changed: bool,
    redraw: bool,
    focus: bool,
    /// Bring the focused line back into view, since wrapping and previews make it taller.
    scroll: bool,
}

const EDITED: Effect = Effect { changed: true, redraw: true, focus: false, scroll: true };
const MOVED: Effect = Effect { changed: false, redraw: true, focus: true, scroll: false };
const RESHAPED: Effect = Effect { changed: true, redraw: true, focus: true, scroll: false };

fn on_event(ctx: &Context, api: &WoxApi, event: WindowEvent) {
    match event.event_type {
        WindowEventType::Closed => {
            with(ctx, api, |state| state.window = None);
            api.release_keep_alive(ctx, ReleaseKeepAliveOption { lease_id: LEASE.into() });
            return;
        }
        WindowEventType::Error => {
            api.log(ctx, LogLevel::Error, format!("window error: {}", event.err_msg));
            return;
        }
        WindowEventType::WoxViewEvent => {}
        _ => return,
    }
    let text = |field: &str| event.data.get(field).and_then(Json::as_str).unwrap_or_default();
    let (name, key, argument) = (text("Handler"), text("Key"), &event.data["Args"][0]);
    let mut changed = false;
    let update = with(ctx, api, |state| {
        let effect = apply(ctx, api, state, name, key, argument);
        changed = effect.changed;
        effect.redraw.then(|| (render(ctx, api, state), state.focused, effect))
    });
    let Some((data, line, effect)) = update else { return };
    let updated = api.window_content_update(ctx, &event.window_id, WindowContentUpdateOption { data, ..Default::default() });
    if !updated.success {
        api.log(ctx, LogLevel::Error, format!("window update failed: {}", updated.err_msg));
    } else if effect.focus {
        focus(ctx, api, &event.window_id, line);
    } else if effect.scroll {
        command(ctx, api, &event.window_id, "scrollTo", format!("r{line}"));
    }
    // Saved last, so the window never waits for the disk.
    if changed {
        with(ctx, api, |state| save(ctx, api, &state.sheet));
    }
}

fn apply(ctx: &Context, api: &WoxApi, state: &mut State, name: &str, key: &str, argument: &Json) -> Effect {
    let copied = state.copied.take();
    let at = key.get(1..).and_then(|id| id.parse().ok()).and_then(|id| state.sheet.position(id));
    let line_id = |sheet: &Sheet, at: usize| sheet.lines[at.min(sheet.lines.len() - 1)].id;
    match (name, at) {
        ("edit", Some(at)) => {
            let last = state.sheet.edit(at, argument.as_str().unwrap_or_default());
            state.focused = line_id(&state.sheet, last);
            if last == at { EDITED } else { RESHAPED }
        }
        ("unit", _) => {
            let Some(at) = state.sheet.position(state.focused) else { return Effect::default() };
            let unit = key.get(1..).unwrap_or_default();
            state.sheet.lines[at].text = with_unit(&state.sheet.lines[at].text, unit);
            RESHAPED
        }
        ("enter", Some(at)) => {
            let blank_next = state.sheet.lines.get(at + 1).is_some_and(|line| line.text.trim().is_empty());
            if state.sheet.lines[at].text.trim().is_empty() || (!blank_next && state.sheet.insert(at + 1, "").is_none()) {
                return Effect::default();
            }
            state.focused = line_id(&state.sheet, at + 1);
            RESHAPED
        }
        ("up", Some(at)) if at > 0 => {
            state.focused = line_id(&state.sheet, at - 1);
            MOVED
        }
        ("down", Some(at)) if at + 1 < state.sheet.lines.len() => {
            state.focused = line_id(&state.sheet, at + 1);
            MOVED
        }
        ("remove" | "remove_back", Some(at)) => {
            // An edit may still be on its way when the key arrives.
            if name == "remove_back" && (!state.sheet.lines[at].text.is_empty() || state.sheet.lines.len() == 1) {
                return Effect::default();
            }
            state.sheet.remove(at);
            let next = if name == "remove_back" { at.saturating_sub(1) } else { at };
            state.focused = line_id(&state.sheet, next);
            RESHAPED
        }
        ("focus", Some(at)) => {
            let id = line_id(&state.sheet, at);
            if argument.as_bool() != Some(true) || state.focused == id {
                state.copied = copied;
                return Effect::default();
            }
            state.focused = id;
            Effect { redraw: true, ..Default::default() }
        }
        ("copy", Some(at)) => {
            if let Some(Outcome::Value { value, .. }) = state.sheet.run().get(at) {
                api.copy(ctx, CopyParams::text(value.copy_text()));
                state.copied = Some(format!("c{}", line_id(&state.sheet, at)));
            }
            Effect { redraw: true, ..Default::default() }
        }
        ("copy_base", _) => {
            let outcomes = state.sheet.run();
            if let Some(Outcome::Value { value, .. }) = state.sheet.position(state.focused).and_then(|at| outcomes.get(at)) {
                if let Some(base) = bases(value).into_iter().find(|base| base.name == key) {
                    api.copy(ctx, CopyParams::text(base.copied));
                    state.copied = Some(base.name.into());
                }
            }
            Effect { redraw: true, ..Default::default() }
        }
        ("clear" | "restore", _) => {
            if name == "clear" {
                state.sheet.clear();
            } else {
                state.sheet.restore();
            }
            state.help = false;
            state.focused = line_id(&state.sheet, usize::MAX);
            RESHAPED
        }
        ("pin", _) => {
            state.sheet.pinned = !state.sheet.pinned;
            if let Some(window) = &state.window {
                set_pinned(ctx, api, window, state.sheet.pinned);
            }
            Effect { changed: true, redraw: true, focus: !state.help, ..Default::default() }
        }
        ("help", _) => {
            state.help = !state.help;
            Effect { redraw: true, focus: !state.help, ..Default::default() }
        }
        _ => Effect::default(),
    }
}
