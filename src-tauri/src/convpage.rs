//! An agent's conversation as a phone reads it (ESC-99): by pages, each bounded, and only what it shows.
//!
//! `get_conversation` answers the whole conversation: an agent that worked for days holds tens of megabytes of it
//! (42 MB for the user's overseer on 2026-12-07, three quarters of it the results of its tools), which a phone, through
//! its tunnel, reads far slower than it read it again every few seconds: its queue went past its hard bound and the
//! connection closed, again at each try.
//!
//! - **What a phone shows**: the items at the top of the thread (no `parent`) of the kinds `user`, `text`, `tool`, and
//!   the requests (`permission`, `question`); never a thinking, an event, a turn's mark, a tool's result.
//! - **Lightened**: a text past [`TEXT_MAX`] bytes cut, a tool's input reduced to its short fields ([`ARG_MAX`]), its
//!   result, report and run left out; an item still past [`ITEM_MAX`] reduced to what names it. Each item cut says
//!   so (`cut: true`): a permission cut is never one whose command is read whole.
//! - **By pages**: the last [`PAGE`] items before `before` (an index among the items shown), or the page that ends on
//!   the item `until`; at most [`MAX_PAGE`] items and [`PAGE_BYTES`] bytes, at least one.

use serde::Serialize;
use serde_json::{Map, Value};

/// The items of a page when the client asks for no number.
pub const PAGE: usize = 60;
/// The most items of a page.
pub const MAX_PAGE: usize = 200;
/// The most bytes of a page (its items, as JSON).
pub const PAGE_BYTES: usize = 512 << 10;
/// The longest text of an item (a message, the agent's answer).
pub const TEXT_MAX: usize = 32 << 10;
/// The longest field of a tool's input (a command, a path, a pattern).
pub const ARG_MAX: usize = 600;
/// The largest item: past it, what names it alone.
pub const ITEM_MAX: usize = 128 << 10;

/// The kinds of item a phone shows.
const SHOWN: &[&str] = &["user", "text", "tool", "permission", "question"];

/// A page of the conversation.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    /// The items, oldest first, lightened.
    pub items: Vec<Value>,
    /// The index of the first among the items shown: those before it are read by `before: start`.
    pub start: usize,
    /// The items shown in all.
    pub total: usize,
}

/// Whether a phone shows `item`.
fn shown(item: &Value) -> bool {
    item["parent"].as_str().is_none_or(str::is_empty)
        && item["kind"].as_str().is_some_and(|k| SHOWN.contains(&k))
}

/// `text` cut to `max` bytes at most, on a character's boundary; whether it was.
fn cut_text(text: &str, max: usize) -> (String, bool) {
    if text.len() <= max {
        return (text.to_string(), false);
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (format!("{}…", &text[..end]), true)
}

/// The fields of `item` named by `keys`, as they are.
fn keep(item: &Map<String, Value>, keys: &[&str]) -> Map<String, Value> {
    keys.iter()
        .filter_map(|k| item.get(*k).map(|v| (k.to_string(), v.clone())))
        .collect()
}

/// An input's fields reduced: a string cut to [`ARG_MAX`], a number or a boolean kept, anything else kept when short.
fn short_input(input: &Value, cut: &mut bool) -> Value {
    let Some(fields) = input.as_object() else {
        return Value::Object(Map::new());
    };
    let mut out = Map::new();
    for (k, v) in fields {
        match v {
            Value::String(s) => {
                let (s, c) = cut_text(s, ARG_MAX);
                *cut |= c;
                out.insert(k.clone(), Value::String(s));
            }
            Value::Number(_) | Value::Bool(_) | Value::Null => {
                out.insert(k.clone(), v.clone());
            }
            other => {
                if serde_json::to_string(other).map_or(usize::MAX, |t| t.len()) <= ARG_MAX {
                    out.insert(k.clone(), other.clone());
                } else {
                    *cut = true;
                }
            }
        }
    }
    Value::Object(out)
}

/// `item` as a phone reads it.
pub fn lighten(item: &Value) -> Value {
    let Some(o) = item.as_object() else {
        return item.clone();
    };
    let mut cut = false;
    let mut out = match o.get("kind").and_then(Value::as_str) {
        Some("tool") => {
            let mut m = keep(o, &["id", "kind", "name", "status", "ts"]);
            m.insert(
                "input".into(),
                short_input(o.get("input").unwrap_or(&Value::Null), &mut cut),
            );
            cut |= o.contains_key("result") || o.contains_key("report") || o.contains_key("run");
            m
        }
        Some("user" | "text") => {
            let mut m = o.clone();
            for field in ["text", "spoken"] {
                if let Some(Value::String(s)) = o.get(field) {
                    let (s, c) = cut_text(s, TEXT_MAX);
                    cut |= c;
                    m.insert(field.into(), Value::String(s));
                }
            }
            m
        }
        _ => o.clone(),
    };
    if serde_json::to_string(&out).map_or(usize::MAX, |t| t.len()) > ITEM_MAX {
        out = keep(
            o,
            &[
                "id",
                "kind",
                "name",
                "toolName",
                "toolUseId",
                "status",
                "ts",
            ],
        );
        if o.get("kind").and_then(Value::as_str) == Some("permission") {
            out.insert("input".into(), short_input(&o["input"], &mut cut));
        }
        cut = true;
    }
    if cut {
        out.insert("cut".into(), Value::Bool(true));
    }
    Value::Object(out)
}

/// The page of `items` (the whole conversation) that ends before the shown item `before` (none: at the end), or on the
/// item `until` (its id; one that is not shown, or not there: the end), of `limit` items at most.
pub fn page(
    items: &[Value],
    before: Option<usize>,
    until: Option<&str>,
    limit: Option<usize>,
) -> Page {
    let shown: Vec<&Value> = items.iter().filter(|i| shown(i)).collect();
    let total = shown.len();
    let end = match (until, before) {
        (Some(id), _) => shown
            .iter()
            .position(|i| i["id"].as_str() == Some(id))
            .map_or(total, |at| at + 1),
        (None, Some(b)) => b.min(total),
        (None, None) => total,
    };
    let limit = limit.unwrap_or(PAGE).clamp(1, MAX_PAGE);
    let mut out = Vec::new();
    let mut bytes = 0;
    let mut start = end;
    while start > 0 && out.len() < limit {
        let item = lighten(shown[start - 1]);
        let size = serde_json::to_string(&item).map_or(0, |t| t.len()) + 1;
        if !out.is_empty() && bytes + size > PAGE_BYTES {
            break;
        }
        bytes += size;
        out.push(item);
        start -= 1;
    }
    out.reverse();
    Page {
        items: out,
        start,
        total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tool(n: usize, result: usize) -> Value {
        json!({ "id": format!("t{n}"), "kind": "tool", "name": "Bash", "status": "ok", "ts": n,
                "input": { "command": format!("cargo test {n}"), "description": "x".repeat(2000), "env": { "A": "b".repeat(5000) } },
                "result": { "content": "r".repeat(result) } })
    }

    #[test]
    fn a_tools_result_never_goes_and_its_input_is_cut_short() {
        let t = lighten(&tool(1, 1 << 20));
        assert!(t.get("result").is_none());
        assert_eq!(t["input"]["command"], "cargo test 1");
        assert_eq!(
            t["input"]["description"].as_str().unwrap().len(),
            ARG_MAX + "…".len()
        );
        assert!(t["input"].get("env").is_none());
        assert_eq!(t["cut"], true);
        assert!(serde_json::to_string(&t).unwrap().len() < 2 * ARG_MAX);
    }

    #[test]
    fn a_long_text_is_cut_on_a_characters_boundary_and_says_so() {
        let text = "é".repeat(TEXT_MAX);
        let t = lighten(&json!({ "id": "x", "kind": "text", "text": text, "streaming": false }));
        let got = t["text"].as_str().unwrap();
        assert!(got.len() <= TEXT_MAX + "…".len());
        assert!(got.ends_with('…'));
        assert_eq!(t["cut"], true);
        let short = lighten(&json!({ "id": "y", "kind": "text", "text": "court" }));
        assert_eq!(short, json!({ "id": "y", "kind": "text", "text": "court" }));
    }

    #[test]
    fn a_permission_is_kept_whole_unless_it_is_huge() {
        let p = json!({ "id": "p", "kind": "permission", "toolName": "Bash", "input": { "command": "rm -rf build" } });
        assert_eq!(lighten(&p), p);
        let huge = json!({ "id": "p", "kind": "permission", "toolName": "Bash", "input": { "command": "x".repeat(ITEM_MAX) } });
        let l = lighten(&huge);
        assert_eq!(l["cut"], true);
        assert!(serde_json::to_string(&l).unwrap().len() < 2 * ARG_MAX);
    }

    #[test]
    fn a_page_holds_the_last_items_shown_and_the_earlier_ones_by_the_next() {
        let mut items = Vec::new();
        for n in 0..500 {
            items.push(json!({ "id": format!("u{n}"), "kind": "user", "text": format!("m{n}") }));
            items.push(json!({ "id": format!("h{n}"), "kind": "thinking", "text": "pense" }));
            items.push(
                json!({ "id": format!("s{n}"), "kind": "text", "parent": "t0", "text": "sub" }),
            );
        }
        let last = page(&items, None, None, None);
        assert_eq!(last.total, 500);
        assert_eq!(last.items.len(), PAGE);
        assert_eq!(last.start, 500 - PAGE);
        assert_eq!(last.items.last().unwrap()["id"], "u499");
        let earlier = page(&items, Some(last.start), None, Some(1000));
        assert_eq!(earlier.items.len(), MAX_PAGE);
        assert_eq!(
            earlier.items.last().unwrap()["id"],
            format!("u{}", 500 - PAGE - 1)
        );
        // Ending on an item: the page that leads to it.
        let on = page(&items, None, Some("u10"), Some(5));
        assert_eq!(on.start, 6);
        assert_eq!(on.items.last().unwrap()["id"], "u10");
        // The first page: nothing before it.
        assert_eq!(page(&items, Some(3), None, None).start, 0);
        assert!(page(&[], None, None, None).items.is_empty());
    }

    #[test]
    fn a_page_stays_under_its_bytes_whatever_its_items() {
        let items: Vec<Value> = (0..400)
            .map(|n| json!({ "id": format!("x{n}"), "kind": "text", "text": "y".repeat(TEXT_MAX * 2) }))
            .collect();
        let p = page(&items, None, None, Some(MAX_PAGE));
        assert!(!p.items.is_empty());
        assert!(serde_json::to_string(&p).unwrap().len() <= PAGE_BYTES + 1024);
        assert!(p.items.iter().all(|i| i["cut"] == true));
    }
}
