//! Terminal colour themes dropped into the app's themes folder.
//!
//! The format is the Windows Terminal colour scheme: one JSON object with a
//! `name`, `background`, `foreground`, optional `cursorColor` and
//! `selectionBackground`, and the sixteen colours `black`, `red`, `green`,
//! `yellow`, `blue`, `purple`, `cyan`, `white` plus their `bright…` versions.
//! That is what the `windowsterminal` folder of the iTerm2-Color-Schemes
//! collection holds. A file may also hold a list of schemes, or a Windows
//! Terminal settings file or fragment with a `schemes` list.

use serde_json::{Map, Value};
use std::path::Path;

pub const COLOR_KEYS: [&str; 20] = [
    "background", "foreground", "cursorColor", "selectionBackground", "black", "red", "green", "yellow", "blue", "purple", "cyan",
    "white", "brightBlack", "brightRed", "brightGreen", "brightYellow", "brightBlue", "brightPurple", "brightCyan", "brightWhite",
];

fn is_hex_color(s: &str) -> bool {
    let h = s.strip_prefix('#').unwrap_or("");
    matches!(h.len(), 3 | 4 | 6 | 8) && h.chars().all(|c| c.is_ascii_hexdigit())
}

/// Keeps a scheme's name and its well-formed colours; None if it lacks a
/// background or foreground.
fn clean(obj: &Map<String, Value>, fallback_name: &str) -> Option<Value> {
    let mut out = Map::new();
    for key in COLOR_KEYS {
        if let Some(v) = obj.get(key).and_then(Value::as_str).map(str::trim).filter(|v| is_hex_color(v)) {
            out.insert(key.to_string(), Value::String(v.to_string()));
        }
    }
    if !out.contains_key("background") || !out.contains_key("foreground") {
        return None;
    }
    let name = obj.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()).unwrap_or(fallback_name);
    out.insert("name".into(), Value::String(name.chars().take(80).collect()));
    Some(Value::Object(out))
}

fn collect(value: &Value, fallback_name: &str, out: &mut Vec<Value>) {
    match value {
        Value::Array(items) => items.iter().for_each(|v| collect(v, fallback_name, out)),
        Value::Object(obj) => match obj.get("schemes") {
            Some(schemes @ Value::Array(_)) => collect(schemes, fallback_name, out),
            _ => out.extend(clean(obj, fallback_name)),
        },
        _ => {}
    }
}

/// All themes in the folder's .json files, sorted by name. Files that are
/// not valid JSON or hold no scheme are skipped.
pub fn load_themes(dir: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.extension().and_then(|x| x.to_str()).map_or(false, |x| x.eq_ignore_ascii_case("json")) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let Ok(value) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { continue };
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        collect(&value, &stem, &mut out);
    }
    out.sort_by_key(|t| t["name"].as_str().unwrap_or("").to_lowercase());
    out.dedup_by_key(|t| t["name"].as_str().unwrap_or("").to_lowercase());
    out
}
