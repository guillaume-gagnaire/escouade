//! What a module may take of the machine when it is instantiated (ESC-931, docs/PLUGINS-DESIGN.md §5.4): its start runs
//! under the time of a turn, and its store holds no more tables, elements nor memories than the host's bounds. The
//! modules are made here by hand, the smallest that show each bound: a reactor (an `escouade-turn`, no `_start`).

use crate::i18n::Lang;
use crate::paths::DataDir;
use crate::runtime::{Limits, Runtime};
use crate::secrets::MemoryStore;
use crate::wasm::{self, Fault, Instance};
use crate::Plugins;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn leb(mut n: u64, out: &mut Vec<u8>) {
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        out.push(if n == 0 { b } else { b | 0x80 });
        if n == 0 {
            break;
        }
    }
}

/// The operand of `i32.const`: a signed LEB128 (a positive `n` whose last byte has its sign bit set takes one more).
fn sleb(n: u64, out: &mut Vec<u8>) {
    let mut n = n as i64;
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        let done = (n == 0 && b & 0x40 == 0) || (n == -1 && b & 0x40 != 0);
        out.push(if done { b } else { b | 0x80 });
        if done {
            break;
        }
    }
}

fn section(id: u8, content: &[u8], out: &mut Vec<u8>) {
    out.push(id);
    leb(content.len() as u64, out);
    out.extend_from_slice(content);
}

/// A reactor: `tables` funcref tables of `elements` entries at first, `memories` memories of one page, and, when `start`
/// is given, a start function of that body (its locals, its code, its `end`). Its `escouade-turn` does nothing.
fn reactor(tables: u64, elements: u64, memories: u64, start: Option<&[u8]>) -> Vec<u8> {
    let mut m = vec![0x00, 0x61, 0x73, 0x6d, 1, 0, 0, 0];
    section(1, &[1, 0x60, 0, 0], &mut m);
    let funcs: &[u8] = if start.is_some() { &[2, 0, 0] } else { &[1, 0] };
    section(3, funcs, &mut m);
    if tables > 0 {
        let mut t = Vec::new();
        leb(tables, &mut t);
        for _ in 0..tables {
            t.extend([0x70, 0x00]);
            leb(elements, &mut t);
        }
        section(4, &t, &mut m);
    }
    if memories > 0 {
        let mut s = Vec::new();
        leb(memories, &mut s);
        for _ in 0..memories {
            s.extend([0x00, 0x01]);
        }
        section(5, &s, &mut m);
    }
    let turn = if start.is_some() { 1 } else { 0 };
    let mut e = vec![1, 13];
    e.extend(b"escouade-turn");
    e.extend([0x00, turn]);
    section(7, &e, &mut m);
    if start.is_some() {
        section(8, &[0], &mut m);
    }
    let mut code = Vec::new();
    let bodies: Vec<&[u8]> = match start {
        Some(s) => vec![s, &[0x00, 0x0b]],
        None => vec![&[0x00, 0x0b]],
    };
    leb(bodies.len() as u64, &mut code);
    for b in bodies {
        leb(b.len() as u64, &mut code);
        code.extend(b);
    }
    section(10, &code, &mut m);
    m
}

/// A start that never ends.
const ENDLESS: &[u8] = &[0x00, 0x03, 0x40, 0x0c, 0x00, 0x0b, 0x0b];

/// A start that grows its first table by `n` entries, and traps when that is refused.
fn growing_table(n: u64) -> Vec<u8> {
    let mut b = vec![0x00, 0xd0, 0x70, 0x41];
    sleb(n, &mut b);
    // table.grow 0 ; i32.const -1 ; i32.eq ; if unreachable end ; end
    b.extend([
        0xfc, 0x0f, 0x00, 0x41, 0x7f, 0x46, 0x04, 0x40, 0x00, 0x0b, 0x0b,
    ]);
    b
}

/// A start that grows each of its `count` memories by `pages`, and traps when one is refused.
fn growing_memories(count: u64, pages: u64) -> Vec<u8> {
    let mut b = vec![0x00];
    for i in 0..count {
        b.push(0x41);
        sleb(pages, &mut b);
        b.push(0x40);
        leb(i, &mut b);
        b.extend([0x41, 0x7f, 0x46, 0x04, 0x40, 0x00, 0x0b]);
    }
    b.push(0x0b);
    b
}

fn start(bytes: &[u8], limits: wasm::Limits) -> Result<(), Fault> {
    let module = wasm::reactor(bytes).expect("a reactor");
    Instance::start_with(&module, &BTreeMap::new(), limits, None).map(|_| ())
}

fn small() -> wasm::Limits {
    wasm::Limits {
        memory: 2 << 20,
        ..wasm::Limits::default()
    }
}

// ---- The time of its start -----------------------------------------------------------------------------------------

/// Its start runs under the time of a turn: past it, the instance is refused with the turn's own fault, and the thread
/// that made it is given back (it returns: nothing of the module runs on it any more).
#[test]
fn a_start_that_never_ends_is_refused_within_the_time_of_a_turn() {
    let module = wasm::reactor(&reactor(0, 0, 1, Some(ENDLESS))).expect("a reactor");
    let limits = wasm::Limits {
        turn: Duration::from_millis(200),
        ..wasm::Limits::default()
    };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let began = Instant::now();
        let r = Instance::start_with(&module, &BTreeMap::new(), limits, None).map(|_| ());
        let _ = tx.send((r, began.elapsed()));
    });
    let (r, took) = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the start of the module never gave its thread back");
    assert_eq!(r, Err(Fault::Timeout(Duration::from_millis(200))));
    assert!(took < Duration::from_secs(3), "{took:?}");
}

/// The same on the processor's side: the thread's own time stops growing once its start is refused, read on the thread
/// itself (a counter, not a sleep).
#[test]
fn a_start_refused_keeps_no_processor() {
    let module = wasm::reactor(&reactor(0, 0, 1, Some(ENDLESS))).expect("a reactor");
    let limits = wasm::Limits {
        turn: Duration::from_millis(100),
        ..wasm::Limits::default()
    };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let r = Instance::start_with(&module, &BTreeMap::new(), limits, None).map(|_| ());
        let _ = tx.send((r, escouade_model::cputime::thread()));
    });
    let (r, cpu) = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the start of the module never gave its thread back");
    assert!(matches!(r, Err(Fault::Timeout(_))), "{r:?}");
    if let Some(cpu) = cpu {
        // Its budget, and the epoch's tick past it: never the loop's endless time.
        assert!(cpu < Duration::from_secs(2), "{cpu:?}");
    }
}

/// A start within its time is not cut, and the turns after it keep their own time.
#[test]
fn a_start_within_its_time_is_not_cut() {
    assert_eq!(
        start(&reactor(1, 4, 1, None), wasm::Limits::default()),
        Ok(())
    );
    assert_eq!(
        start(&reactor(1, 4, 1, Some(&growing_table(100))), small()),
        Ok(())
    );
}

fn fixture() -> PathBuf {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../src-tauri"))
        .join("../tests/fixtures/plugins/reactor")
}

const MANIFEST: &str = r#"{
  "id": "dev.test.endless",
  "name": "A start without end",
  "version": "1.0.0",
  "description": { "en": "its start never ends", "fr": "son start ne finit pas" },
  "license": "MIT",
  "escouade": { "api": "1", "min": "2.1.0" },
  "run": { "wasm": "Cargo.toml" },
  "activation": ["event:ticket.column"],
  "permissions": { "events": ["ticket.column"] }
}"#;

/// Through the runtime, as the app starts a plugin: it is stopped, the threads that made its instances are given back
/// (no instance of it is being made any more, `wasm::starting`), and its removal leaves none.
#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_whose_start_never_ends_is_stopped_and_keeps_no_thread() {
    let root =
        std::env::temp_dir().join(format!("plugin-endless-{}", uuid::Uuid::new_v4().simple()));
    let folder = root.join("endless");
    std::fs::create_dir_all(&folder).unwrap();
    for f in ["Cargo.toml", "Cargo.lock"] {
        std::fs::copy(fixture().join(f), folder.join(f)).unwrap();
    }
    std::fs::write(
        folder.join(wasm::MODULE_FILE),
        reactor(0, 0, 1, Some(ENDLESS)),
    )
    .unwrap();
    std::fs::write(folder.join("escouade-plugin.json"), MANIFEST).unwrap();
    let data = DataDir::new(root.join("data"));
    let plugins = Plugins::load(data.clone(), "2.3.0");
    plugins.load_dev(&folder, Lang::En).unwrap();
    let limits = Limits {
        initialize: Duration::from_secs(5),
        wasm: wasm::Limits {
            turn: Duration::from_millis(200),
            ..wasm::Limits::default()
        },
        ..Limits::default()
    };
    let rt = Runtime::new(
        plugins.clone(),
        Arc::new(MemoryStore::default()),
        &data,
        "2.3.0",
        limits,
    );
    let id = "dev.test.endless";
    let r = rt
        .call_within(id, "probe/sync", json!({}), Duration::from_secs(30))
        .await;
    assert!(r.is_err(), "{r:?}");
    // Each instance it was given ended within its time: none is left being made.
    let began = Instant::now();
    while wasm::starting() > 0 {
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "{} instances still being made",
            wasm::starting()
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    rt.forget(id);
    assert!(plugins.remove(id, false).unwrap());
    assert_eq!(wasm::starting(), 0);
    let _ = std::fs::remove_dir_all(&root);
}

// ---- Its tables and its memories -----------------------------------------------------------------------------------

/// The witness: its linear memory was bounded before, and stays so.
#[test]
fn linear_memory_past_its_bound_is_refused() {
    assert!(matches!(
        start(&reactor(0, 0, 1, Some(&growing_memories(1, 40))), small()),
        Err(Fault::Crashed(_))
    ));
    assert_eq!(
        start(&reactor(0, 0, 1, Some(&growing_memories(1, 20))), small()),
        Ok(())
    );
}

/// A table grows within the host's bound, never past it: the elements count, whatever the memory of the module.
#[test]
fn a_table_past_its_bound_is_refused() {
    let n = wasm::TABLE_ELEMENTS as u64;
    assert_eq!(
        start(&reactor(1, 0, 1, Some(&growing_table(n))), small()),
        Ok(())
    );
    assert!(matches!(
        start(&reactor(1, 0, 1, Some(&growing_table(n + 1))), small()),
        Err(Fault::Crashed(_))
    ));
    // Declared so at first, the same.
    assert!(matches!(
        start(&reactor(1, n + 1, 1, None), small()),
        Err(Fault::Crashed(_))
    ));
}

/// The bound holds for all its tables together.
#[test]
fn tables_together_are_bounded() {
    let half = wasm::TABLE_ELEMENTS as u64 / 2;
    assert_eq!(start(&reactor(2, half, 1, None), small()), Ok(()));
    assert!(matches!(
        start(&reactor(2, half + 1, 1, None), small()),
        Err(Fault::Crashed(_))
    ));
}

/// How many tables, and how many memories, a module may have.
#[test]
fn tables_and_memories_past_their_number_are_refused() {
    let tables = wasm::TABLES as u64;
    let memories = wasm::MEMORIES as u64;
    assert_eq!(start(&reactor(tables, 1, 1, None), small()), Ok(()));
    assert!(matches!(
        start(&reactor(tables + 1, 1, 1, None), small()),
        Err(Fault::Crashed(_))
    ));
    assert_eq!(start(&reactor(0, 0, memories, None), small()), Ok(()));
    assert!(matches!(
        start(&reactor(0, 0, memories + 1, None), small()),
        Err(Fault::Crashed(_))
    ));
}

/// Its memory is one budget, all its memories together: several memories never get more than one would.
#[test]
fn memories_together_stay_within_its_memory() {
    let memories = wasm::MEMORIES as u64;
    // 2 MiB in all: one page each at first, then 32 pages of 64 KiB is 2 MiB, which no two of them get.
    assert!(matches!(
        start(
            &reactor(0, 0, memories, Some(&growing_memories(memories, 16))),
            small()
        ),
        Err(Fault::Crashed(_))
    ));
    assert_eq!(
        start(
            &reactor(0, 0, memories, Some(&growing_memories(memories, 2))),
            small()
        ),
        Ok(())
    );
}
