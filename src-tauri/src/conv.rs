//! Normalized conversation of an agent, persisted as a JSONL log of append/patch operations.

use crate::model::ConvOp;
use crate::paths;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

pub struct Conv {
    dir: PathBuf,
    agent_id: String,
    loaded: bool,
    items: Vec<Value>,
    index: HashMap<String, usize>,
    writer: Option<BufWriter<File>>,
}

impl Conv {
    pub fn new(dir: &Path, agent_id: &str) -> Self {
        Self {
            dir: dir.to_path_buf(),
            agent_id: agent_id.to_string(),
            loaded: false,
            items: Vec::new(),
            index: HashMap::new(),
            writer: None,
        }
    }

    fn path(&self) -> PathBuf {
        log_path(&self.dir, &self.agent_id)
    }

    pub fn ensure_loaded(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        if let Some(log) = replay(&self.path()) {
            self.take(log);
        }
    }

    /// Takes the conversation as its log was read, and compacts the log when it holds many more
    /// operations than items. Not a log read in part only: rewritten from what was read, it would
    /// lose the rest for good. The operations to come are appended to it all the same.
    fn take(&mut self, log: Replayed) {
        self.loaded = true;
        self.items = log.items;
        self.index = log.index;
        if log.partial {
            log::warn!(
                "conversation of {} read in part only: its log is not compacted",
                self.agent_id
            );
        } else if log.ops > self.items.len() * 2 + 64 {
            self.compact();
        }
    }

    /// Rewrites the log as one append per item.
    fn compact(&mut self) {
        self.writer = None;
        if let Err(e) = paths::write_atomic(&self.path(), appends(&self.items).as_bytes()) {
            log::warn!("conversation compaction failed: {e}");
        }
    }

    fn apply_append(&mut self, item: Value) {
        append_item(&mut self.items, &mut self.index, item);
    }

    fn apply_patch(&mut self, id: &str, patch: &Value) {
        patch_item(&mut self.items, &self.index, id, patch);
    }

    /// Applies an operation in memory and persists it (streaming deltas are memory-only;
    /// the final text is persisted by a later patch).
    pub fn apply(&mut self, op: &ConvOp) {
        self.ensure_loaded();
        match op {
            ConvOp::Append { item } => self.apply_append(item.clone()),
            ConvOp::Patch { id, patch } => self.apply_patch(id, patch),
            ConvOp::Delta { id, text } => {
                if let Some(&i) = self.index.get(id) {
                    let cur = self.items[i]["text"].as_str().unwrap_or("").to_string();
                    self.items[i]["text"] = Value::String(cur + text);
                }
                return;
            }
        }
        self.persist(op);
    }

    fn persist(&mut self, op: &ConvOp) {
        if self.writer.is_none() {
            let _ = std::fs::create_dir_all(&self.dir);
            match OpenOptions::new()
                .create(true)
                .append(true)
                .read(true)
                .open(self.path())
            {
                Ok(mut f) => {
                    // A log a power cut ended with zeros, or a line cut short: the next operation goes on a line of
                    // its own, which reads (ESC-469); the damaged end is skipped by `replay`.
                    if ends_mid_line(&mut f) {
                        let _ = f.write_all(b"\n");
                    }
                    self.writer = Some(BufWriter::new(f));
                }
                Err(e) => {
                    log::warn!("cannot open conversation log: {e}");
                    return;
                }
            }
        }
        if let (Some(w), Ok(line)) = (self.writer.as_mut(), serde_json::to_string(op)) {
            let _ = w.write_all(line.as_bytes());
            let _ = w.write_all(b"\n");
            let _ = w.flush();
        }
    }

    /// The log forced onto the disk, at the end of each turn (ESC-469): written line by line, a power cut costs it at
    /// most what the turn under way wrote. A few milliseconds once a turn (one `fsync` of what the turn appended).
    pub fn sync(&mut self) {
        if let Some(w) = self.writer.as_mut() {
            let _ = w.flush();
            if let Err(e) = w.get_ref().sync_data() {
                log::warn!(
                    "conversation of {} not forced onto the disk: {e}",
                    self.agent_id
                );
            }
        }
    }

    pub fn items(&mut self) -> Vec<Value> {
        self.ensure_loaded();
        self.items.clone()
    }

    /// `f` of the items, read in place: a whole conversation is never copied for a part of it (ESC-99).
    pub fn with_items<R>(&mut self, f: impl FnOnce(&[Value]) -> R) -> R {
        self.ensure_loaded();
        f(&self.items)
    }

    /// A page of the items, the end first (ESC-829): `convwindow::page`.
    pub fn page(&mut self, end: Option<usize>, until: Option<&str>) -> crate::convwindow::ConvPage {
        self.ensure_loaded();
        crate::convwindow::page(&self.items, &self.index, end, until)
    }

    pub fn contains(&mut self, id: &str) -> bool {
        self.ensure_loaded();
        self.index.contains_key(id)
    }

    pub fn get(&mut self, id: &str) -> Option<&Value> {
        self.ensure_loaded();
        self.index.get(id).map(|&i| &self.items[i])
    }

    /// Items a turn left open: streaming text blocks (with their text so far, `Some`) and tools
    /// still running (`None`).
    pub fn open_items(&mut self) -> Vec<(String, Option<String>)> {
        self.ensure_loaded();
        self.items
            .iter()
            .filter_map(|v| {
                let id = v["id"].as_str()?.to_string();
                if v["streaming"] == true {
                    Some((id, Some(v["text"].as_str().unwrap_or("").to_string())))
                } else if v["kind"] == "tool" && v["status"] == "running" {
                    Some((id, None))
                } else {
                    None
                }
            })
            .collect()
    }

    /// The latest item `pred` takes, without copying the others.
    pub fn last_where(&mut self, pred: impl Fn(&Value) -> bool) -> Option<&Value> {
        self.ensure_loaded();
        self.items.iter().rev().find(|v| pred(v))
    }

    pub fn ids_where(&mut self, pred: impl Fn(&Value) -> bool) -> Vec<String> {
        self.ensure_loaded();
        self.items
            .iter()
            .filter(|v| pred(v))
            .filter_map(|v| v["id"].as_str().map(str::to_string))
            .collect()
    }

    pub fn delete_file(&mut self) {
        self.writer = None;
        let _ = std::fs::remove_file(self.path());
    }

    /// Lets go of the log's file, which stays: its agent leaves with its project's history.
    pub fn close_log(&mut self) {
        self.writer = None;
    }

    /// Whether the log was read (tests only: reading it is what a closing must not do for
    /// nothing).
    #[cfg(test)]
    pub(crate) fn is_loaded(&self) -> bool {
        self.loaded
    }
}

/// Whether the file `f` holds something and its last byte ends no line.
fn ends_mid_line(f: &mut File) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    if f.metadata().map_or(true, |m| m.len() == 0) {
        return false;
    }
    let mut last = [0u8];
    f.seek(SeekFrom::End(-1)).is_ok() && f.read_exact(&mut last).is_ok() && last[0] != b'\n'
}

/// The log of an agent's conversation in the conversations' folder `dir`.
pub fn log_path(dir: &Path, agent_id: &str) -> PathBuf {
    dir.join(format!("{agent_id}.jsonl"))
}

/// `items` as a log: one append each, in order.
fn appends(items: &[Value]) -> String {
    let mut out = String::new();
    for item in items {
        out.push_str(&json!({ "op": "append", "item": item }).to_string());
        out.push('\n');
    }
    out
}

/// Writes the log of a new agent's conversation, which starts with `items` (a copy of another
/// agent's): one append each, the history of how they were written left out.
pub fn write_log(dir: &Path, agent_id: &str, items: &[Value]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    paths::write_atomic(&log_path(dir, agent_id), appends(items).as_bytes())
}

/// What a conversation's log leaves once its operations are applied in order.
pub struct Replayed {
    pub items: Vec<Value>,
    /// Each item's place in `items`, by id.
    pub index: HashMap<String, usize>,
    /// The operations read.
    pub ops: usize,
    /// The reading failed before the end of the log (a disk error, not a damaged line): what
    /// follows is not in `items`.
    pub partial: bool,
}

/// Reads a log back, without writing anything: the search reads the logs of agents that are
/// writing theirs. A line that is no operation (cut short as the app stopped while writing it,
/// damaged, not even UTF-8) is skipped and the reading goes on: the log is compacted from what is
/// read. None when there is no log.
pub fn replay(path: &Path) -> Option<Replayed> {
    let file = File::open(path).ok()?;
    Some(replay_from(BufReader::new(file)))
}

/// `replay` of the log `reader` gives.
fn replay_from(reader: impl BufRead) -> Replayed {
    let mut log = Replayed {
        items: Vec::new(),
        index: HashMap::new(),
        ops: 0,
        partial: false,
    };
    // Lines as bytes: reading them as text would stop at the first one that is not UTF-8.
    for line in reader.split(b'\n') {
        let line = match line {
            Ok(line) => line,
            Err(e) => {
                log::warn!("conversation log read in part only: {e}");
                log.partial = true;
                break;
            }
        };
        let Ok(v) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        log.ops += 1;
        match v["op"].as_str() {
            Some("append") => append_item(&mut log.items, &mut log.index, v["item"].clone()),
            Some("patch") => {
                if let Some(id) = v["id"].as_str() {
                    patch_item(&mut log.items, &log.index, id, &v["patch"]);
                }
            }
            _ => {}
        }
    }
    log
}

/// An item appended again (same id) replaces the one in place.
fn append_item(items: &mut Vec<Value>, index: &mut HashMap<String, usize>, item: Value) {
    let Some(id) = item["id"].as_str().map(str::to_string) else {
        return;
    };
    if let Some(&i) = index.get(&id) {
        items[i] = item;
    } else {
        index.insert(id, items.len());
        items.push(item);
    }
}

fn patch_item(items: &mut [Value], index: &HashMap<String, usize>, id: &str, patch: &Value) {
    let Some(&i) = index.get(id) else { return };
    if let (Some(target), Some(fields)) = (items[i].as_object_mut(), patch.as_object()) {
        for (k, v) in fields {
            target.insert(k.clone(), v.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::test_dir;

    /// ESC-829: the window reads a long conversation the end first, a page at a time.
    #[test]
    fn a_long_log_is_read_by_pages_from_its_end() {
        let dir = test_dir("conv-pages");
        let items: Vec<Value> = (0..1000)
            .map(|i| json!({ "kind": "text", "id": format!("i{i}"), "text": "x" }))
            .collect();
        write_log(&dir, "long", &items).unwrap();
        let mut conv = Conv::new(&dir, "long");
        let last = conv.page(None, None);
        assert_eq!(last.total, 1000);
        assert_eq!(last.start, 1000 - crate::convwindow::PAGE_TOP);
        assert_eq!(last.items.last().unwrap()["id"], "i999");
        // Back to the one asked for, and a few before it.
        let found = conv.page(Some(last.start), Some("i50"));
        assert_eq!(found.start, 50 - crate::convwindow::LEAD);
        assert_eq!(found.items.len(), last.start - found.start);
    }

    #[test]
    fn a_new_log_holds_the_items_given_one_append_each() {
        let dir = test_dir("conv-write-log");
        let items: Vec<Value> = (0..3)
            .map(|i| json!({ "kind": "user", "id": format!("u{i}"), "text": format!("m{i}") }))
            .collect();
        // Its folder is made when there is none yet.
        let conversations = dir.join("conversations");
        write_log(&conversations, "copy", &items).unwrap();
        let log = replay(&log_path(&conversations, "copy")).unwrap();
        assert_eq!(log.items, items);
        assert_eq!(log.ops, 3);
        assert_eq!(Conv::new(&conversations, "copy").items(), items);
    }

    #[test]
    fn reads_on_past_a_line_that_is_not_utf8_and_compacts_without_losing_what_follows() {
        let dir = test_dir("conv-utf8");
        let op = |v: Value| format!("{v}\n").into_bytes();
        let mut bytes = op(
            json!({ "op": "append", "item": { "kind": "text", "id": "m1", "text": "", "streaming": true } }),
        );
        // Enough operations for the log to be compacted once read.
        for i in 0..70 {
            bytes.extend(op(
                json!({ "op": "patch", "id": "m1", "patch": { "text": format!("v{i}") } }),
            ));
        }
        bytes
            .extend_from_slice(b"{\"op\":\"patch\",\"id\":\"m1\",\"patch\":{\"text\":\"\xff\"}}\n");
        bytes.extend(op(
            json!({ "op": "append", "item": { "kind": "user", "id": "u2", "text": "après" } }),
        ));
        std::fs::write(log_path(&dir, "a1"), bytes).unwrap();
        let ids = |items: &[Value]| -> Vec<String> {
            items
                .iter()
                .map(|i| i["id"].as_str().unwrap().to_string())
                .collect()
        };
        let mut conv = Conv::new(&dir, "a1");
        assert_eq!(ids(&conv.items()), ["m1", "u2"]);
        assert_eq!(conv.get("m1").unwrap()["text"], "v69");
        // Compacted: one append per item, the one after the bad line included.
        let log = replay(&log_path(&dir, "a1")).unwrap();
        assert_eq!(log.ops, 2);
        assert_eq!(ids(&log.items), ["m1", "u2"]);
    }

    /// Gives `bytes` up to `fail_at`, then fails as a disk can: not the end of the file.
    struct FailsMidway {
        bytes: Vec<u8>,
        at: usize,
        fail_at: usize,
    }

    impl std::io::Read for FailsMidway {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.at >= self.fail_at {
                return Err(std::io::Error::other("the disk went away"));
            }
            let n = buf.len().min(self.fail_at - self.at);
            buf[..n].copy_from_slice(&self.bytes[self.at..self.at + n]);
            self.at += n;
            Ok(n)
        }
    }

    #[test]
    fn a_log_whose_reading_fails_midway_is_not_rewritten_from_the_part_read() {
        let dir = test_dir("conv-read-fails-midway");
        let op = |v: Value| format!("{v}\n").into_bytes();
        let mut bytes =
            op(json!({ "op": "append", "item": { "kind": "user", "id": "u1", "text": "avant" } }));
        // Enough operations for the log to be compacted once read.
        for i in 0..70 {
            bytes.extend(op(
                json!({ "op": "patch", "id": "u1", "patch": { "text": format!("v{i}") } }),
            ));
        }
        // The reading fails in the middle of the next line.
        let fail_at = bytes.len() + 10;
        bytes.extend(op(
            json!({ "op": "append", "item": { "kind": "user", "id": "u2", "text": "après" } }),
        ));
        let path = log_path(&dir, "a1");
        std::fs::write(&path, &bytes).unwrap();

        let log = replay_from(BufReader::new(FailsMidway {
            bytes: bytes.clone(),
            at: 0,
            fail_at,
        }));
        assert!(log.partial);
        assert_eq!(log.ops, 71);
        let mut conv = Conv::new(&dir, "a1");
        conv.take(log);
        // What was read is shown, and the log keeps all it holds.
        assert_eq!(conv.items().len(), 1);
        assert_eq!(conv.get("u1").unwrap()["text"], "v69");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            String::from_utf8(bytes).unwrap()
        );

        // Read whole, the same log is compacted.
        assert!(!replay(&path).unwrap().partial);
        assert_eq!(Conv::new(&dir, "a1").items().len(), 2);
        assert_eq!(replay(&path).unwrap().ops, 2);
    }

    /// A log as a power cut leaves it (ESC-469): its end in zeros, or its last line cut short.
    #[test]
    fn a_log_whose_end_is_zeros_or_cut_reads_to_its_last_whole_line_and_goes_on_cleanly() {
        let dir = test_dir("conv-damaged-end");
        let op = |id: &str| {
            format!(
                "{}\n",
                json!({ "op": "append", "item": { "kind": "user", "id": id, "text": id } })
            )
        };
        let ids = |items: &[Value]| -> Vec<String> {
            items
                .iter()
                .map(|i| i["id"].as_str().unwrap().to_string())
                .collect()
        };
        let zeros = {
            let mut b = format!("{}{}", op("u1"), op("u2")).into_bytes();
            b.extend(vec![0u8; 4096]);
            b
        };
        let cut = {
            let mut b = format!("{}{}", op("u1"), op("u2")).into_bytes();
            b.extend_from_slice(br#"{"op":"append","item":{"kind":"user","id":"u3","te"#);
            b
        };
        for (name, bytes) in [("zeros", zeros), ("cut", cut)] {
            let path = log_path(&dir, name);
            std::fs::write(&path, &bytes).unwrap();
            let log = replay(&path).unwrap();
            assert!(!log.partial, "{name}");
            assert_eq!(
                ids(&log.items),
                ["u1", "u2"],
                "{name}: up to its last whole line"
            );
            // Written on: the next operation is on a line of its own.
            let mut conv = Conv::new(&dir, name);
            assert_eq!(ids(&conv.items()), ["u1", "u2"]);
            conv.apply(&ConvOp::Append {
                item: json!({ "kind": "user", "id": "u4", "text": "après" }),
            });
            conv.sync();
            conv.close_log();
            assert_eq!(
                ids(&replay(&path).unwrap().items),
                ["u1", "u2", "u4"],
                "{name}: the operation after the damage reads"
            );
            assert_eq!(ids(&Conv::new(&dir, name).items()), ["u1", "u2", "u4"]);
        }
        // A log that ends whole gets no empty line.
        let path = log_path(&dir, "whole");
        std::fs::write(&path, op("u1")).unwrap();
        let mut conv = Conv::new(&dir, "whole");
        conv.apply(&ConvOp::Append {
            item: json!({ "kind": "user", "id": "u2", "text": "x" }),
        });
        conv.close_log();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with(&op("u1")) && text.ends_with('\n'));
        assert_eq!(text.lines().count(), 2, "{text}");
        assert!(text.lines().all(|l| !l.is_empty()));
        assert_eq!(ids(&replay(&path).unwrap().items), ["u1", "u2"]);
    }
}
