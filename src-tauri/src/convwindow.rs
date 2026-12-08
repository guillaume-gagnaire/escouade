//! A conversation read by pages, the end first (ESC-829): the window asks for its latest items, then for the ones before
//! as the reader goes up. A conversation of tens of megabytes read whole, then held and watched in the page, was what a
//! long use made slow. A page counts its items by those drawn on their own (without `parent`: a subagent's items are
//! drawn inside its call) and by their weight, and always starts on one of them.

use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

/// The most items drawn on their own a page holds.
pub(crate) const PAGE_TOP: usize = 120;

/// About the most bytes of text a page holds: a page of very long items is shorter.
pub(crate) const PAGE_BYTES: usize = 2 * 1024 * 1024;

/// The items drawn on their own a page reaches back to before the one asked for (`until`): the view draws a few before
/// it, for it to sit in the middle (`LEAD` of Conversation.svelte).
pub(crate) const LEAD: usize = 10;

/// A run of a conversation's items: `items` are those of ranks `start..start + items.len()` among `total`.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConvPage {
    pub items: Vec<Value>,
    pub start: usize,
    pub total: usize,
}

/// The rough weight of an item: the length of its strings (its text, a tool's input and result).
fn weight(v: &Value) -> usize {
    match v {
        Value::String(s) => s.len(),
        Value::Array(a) => a.iter().map(weight).sum::<usize>() + 2,
        Value::Object(o) => {
            o.iter()
                .map(|(k, v)| k.len() + weight(v) + 4)
                .sum::<usize>()
                + 2
        }
        _ => 8,
    }
}

fn drawn_alone(v: &Value) -> bool {
    v.get("parent").is_none_or(Value::is_null)
}

/// The rank of the item drawn on its own that shows `id`: itself, or the call its subagent's item is drawn in.
fn shown_rank(items: &[Value], index: &HashMap<String, usize>, id: &str) -> Option<usize> {
    let mut i = *index.get(id)?;
    // A depth limit rather than trust: a damaged log could loop.
    for _ in 0..16 {
        match items[i].get("parent").and_then(Value::as_str) {
            Some(p) => i = *index.get(p)?,
            None => return Some(i),
        }
    }
    None
}

/// The page that ends before the rank `end` (the end of the conversation when None): back to `PAGE_TOP` items drawn on
/// their own, or `PAGE_BYTES`, at least one. With `until`, it reaches back to the item that shows that one too (a search
/// result, a call a card names) and `LEAD` before it, whatever its length; an item the conversation does not have changes
/// nothing.
pub(crate) fn page(
    items: &[Value],
    index: &HashMap<String, usize>,
    end: Option<usize>,
    until: Option<&str>,
) -> ConvPage {
    let total = items.len();
    let end = end.unwrap_or(total).min(total);
    let mut start = end;
    let mut tops = 0;
    let mut bytes = 0;
    while start > 0 && tops < PAGE_TOP && (bytes < PAGE_BYTES || tops == 0) {
        start -= 1;
        bytes += weight(&items[start]);
        if drawn_alone(&items[start]) {
            tops += 1;
        }
    }
    // It starts on an item drawn on its own: a subagent's items before it would come without their call.
    while start > 0 && start < end && !drawn_alone(&items[start]) {
        start -= 1;
    }
    if let Some(mut at) = until.and_then(|id| shown_rank(items, index, id)) {
        let mut lead = 0;
        while at > 0 && lead < LEAD {
            at -= 1;
            if drawn_alone(&items[at]) {
                lead += 1;
            }
        }
        start = start.min(at);
    }
    ConvPage {
        items: items[start..end].to_vec(),
        start,
        total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn conv(n: usize, text: usize) -> (Vec<Value>, HashMap<String, usize>) {
        let items: Vec<Value> = (0..n)
            .map(|i| json!({ "kind": "text", "id": format!("i{i}"), "text": "x".repeat(text) }))
            .collect();
        let index = items
            .iter()
            .enumerate()
            .map(|(i, v)| (v["id"].as_str().unwrap().to_string(), i))
            .collect();
        (items, index)
    }

    #[test]
    fn a_long_conversation_is_read_from_its_end_a_page_at_a_time() {
        let (items, index) = conv(10_000, 100);
        let last = page(&items, &index, None, None);
        assert_eq!(last.total, 10_000);
        assert_eq!(last.items.len(), PAGE_TOP);
        assert_eq!(last.start, 10_000 - PAGE_TOP);
        assert_eq!(last.items.last().unwrap()["id"], "i9999");
        let before = page(&items, &index, Some(last.start), None);
        assert_eq!(before.start, 10_000 - 2 * PAGE_TOP);
        assert_eq!(
            before.items.last().unwrap()["id"],
            format!("i{}", last.start - 1)
        );
        // Back to the first item, then nothing more.
        let mut at = last.start;
        let mut pages = 1;
        while at > 0 {
            at = page(&items, &index, Some(at), None).start;
            pages += 1;
        }
        assert_eq!(pages, 10_000usize.div_ceil(PAGE_TOP));
        assert!(page(&items, &index, Some(0), None).items.is_empty());
    }

    #[test]
    fn a_page_of_heavy_items_is_shorter_but_holds_one_at_least() {
        let (items, index) = conv(100, 300 * 1024);
        let p = page(&items, &index, None, None);
        assert!(p.items.len() < 10, "{} items", p.items.len());
        let (items, index) = conv(3, 4 * PAGE_BYTES);
        assert_eq!(page(&items, &index, None, None).items.len(), 1);
    }

    #[test]
    fn a_page_starts_on_an_item_drawn_alone_and_reaches_back_to_the_one_asked_for() {
        let mut items = vec![json!({ "kind": "tool", "id": "call", "name": "Agent" })];
        for i in 0..PAGE_TOP + 5 {
            items.push(
                json!({ "kind": "text", "id": format!("s{i}"), "parent": "call", "text": "x" }),
            );
        }
        for i in 0..PAGE_TOP + 5 {
            items.push(json!({ "kind": "text", "id": format!("t{i}"), "text": "y" }));
        }
        let index: HashMap<String, usize> = items
            .iter()
            .enumerate()
            .map(|(i, v)| (v["id"].as_str().unwrap().to_string(), i))
            .collect();
        let last = page(&items, &index, None, None);
        assert!(drawn_alone(&items[last.start]));
        // A subagent's item: back to its call.
        let found = page(&items, &index, Some(last.start), Some("s3"));
        assert_eq!(found.start, 0);
        assert_eq!(found.items[0]["id"], "call");
        // An item the conversation does not have: the page is the usual one.
        let usual = page(&items, &index, Some(last.start), None);
        assert_eq!(page(&items, &index, Some(last.start), Some("nope")), usual);
    }
}
