//! The audit machine in the core (AU-5), against the real `escouade-team-server`: Alice the administrator emits the
//! team's audit from her desk while the team has no machine (A2-A's recourse), to a file; switching it on writes « l'audit
//! est allumé » in the journal, which Bob, a member, sees with who switched it and what goes out; what happens while her
//! app is closed (no pass) goes at her return, in the journal's order, Bob's station facts among it; a member sets
//! nothing; switched off, its last checkpoint goes to the file and to the team's stream.

use std::collections::BTreeMap;

use escouade_audit::{OutputConfig, Record};
use serde_json::json;

use crate::locks::{Managed, MODES_KEY};
use crate::teamauditor::{self, MachineConfig};
use crate::teamdocs_tests::{pair, Side};

fn modes(only: &[&str]) -> Managed {
    Managed {
        values: [(
            MODES_KEY.to_owned(),
            (json!(only), "the machine's policy".to_owned()),
        )]
        .into(),
        warnings: Vec::new(),
    }
}

fn records(path: &std::path::Path) -> Vec<Record> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|l| Record::from_line(l).unwrap())
        .collect()
}

fn config(path: &std::path::Path, on: bool) -> MachineConfig {
    MachineConfig {
        on,
        outputs: OutputConfig {
            file: Some(path.to_path_buf()),
            ..Default::default()
        },
        server_keys: BTreeMap::new(),
    }
}

async fn read(s: &Side, team: &str) {
    s.teams.sync(team).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_administrators_desk_emits_the_audit_and_says_at_its_return_what_happened_while_closed()
{
    let (_server, alice, bob, team) = pair("auditor-desk").await;
    read(&alice, &team).await;
    read(&bob, &team).await;
    let out = tempfile::tempdir().unwrap();
    let file = out.path().join("audit.jsonl");

    // A member sets nothing: the team's audit is the emitter's (here Alice's device, an administrator's).
    let refused = teamauditor::machine_set(&bob.h.core, &team, config(&file, true)).await;
    assert!(refused.is_err(), "{refused:?}");
    let v = teamauditor::machine_view(&bob.h.core, &team).await.unwrap();
    assert!(!v.screen.on && !v.screen.emitter);

    // Alice switches it on, to a file: « l'audit est allumé » goes in the journal, and the first pass names the team.
    let v = teamauditor::machine_set(&alice.h.core, &team, config(&file, true))
        .await
        .unwrap();
    assert!(v.screen.on && v.screen.emitter && v.screen.admin, "{v:?}");
    assert!(v.status.emitting, "{:?}", v.status);
    assert!(v.status.outputs == ["file"], "{:?}", v.status);
    let first = records(&file);
    assert!(first.iter().any(|r| r.fact.name() == "stream.written"));
    assert!(first.iter().all(|r| r.emitter.device.as_str().len() == 32));

    // Bob sees it on, who switched it, and what goes out.
    read(&bob, &team).await;
    let b = teamauditor::machine_view(&bob.h.core, &team).await.unwrap();
    assert!(b.screen.on, "{:?}", b.screen);
    assert!(b.screen.switched_by.is_some());
    assert!(b.kinds.contains(&"settings.changed") && b.kinds.contains(&"lock.refused"));
    assert!(
        b.config == MachineConfig::default(),
        "a member's view holds no output"
    );

    // Alice's app « closed » (no pass): Bob's core refuses a mode the policy does not allow, and Alice raises a
    // breaker. At her return, both go, in the journal's order.
    bob.h.core.set_managed(modes(&["plan", "default"]));
    read(&bob, &team).await;
    let mut p = bob.h.core.project(&bob.p.id).unwrap();
    p.board.mode = "auto".into();
    assert!(bob.h.core.update_project(p).is_err());
    for _ in 0..100 {
        if bob.teams.audit_of(&team).await.unwrap().sent.len() == 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    alice
        .teams
        .breaker_set(
            &team,
            crate::teams::BreakerAsk {
                scope: escouade_team::breaker::Scope::Team,
                what: escouade_team::breaker::What::Agents,
                reason: "Incident en cours".into(),
                by: "Alice Martin".into(),
            },
        )
        .await
        .unwrap();
    read(&alice, &team).await;
    alice.h.core.team_auditor_pass().await;
    let after = records(&file);
    let new: Vec<&Record> = after[first.len()..].iter().collect();
    let names: Vec<&str> = new.iter().map(|r| r.fact.name()).collect();
    assert!(names.contains(&"lock.refused"), "{names:?}");
    let raised = new
        .iter()
        .find(|r| r.fact.name() == "killswitch.raised")
        .expect("the breaker named");
    assert!(
        raised.to_line().contains("Incident en cours"),
        "its reason, an administrator's"
    );
    let station = new
        .iter()
        .find(|r| r.fact.name() == "lock.refused")
        .unwrap();
    assert_eq!(station.source, escouade_audit::Source::Device);
    assert_eq!(
        station.anchor.as_ref().unwrap().stream.as_str(),
        "escouade.audit.f"
    );
    // In the journal's order (the hour of each entry), one chain.
    let ats: Vec<i64> = new
        .iter()
        .filter(|r| r.fact.name() != "audit.checkpoint")
        .map(|r| r.at.millis())
        .collect();
    let mut sorted = ats.clone();
    sorted.sort();
    assert_eq!(ats, sorted);
    for w in after.windows(2) {
        assert_eq!(w[1].emitter.seq, w[0].emitter.seq + 1);
    }

    // Switched off: the last checkpoint goes to the file and to the team's stream, which Bob reads.
    teamauditor::machine_set(&alice.h.core, &team, config(&file, false))
        .await
        .unwrap();
    let last = records(&file);
    assert_eq!(last.last().unwrap().fact.name(), "audit.checkpoint");
    read(&bob, &team).await;
    let b = teamauditor::machine_view(&bob.h.core, &team).await.unwrap();
    assert!(!b.screen.on, "switched off in the journal");
    assert_eq!(b.screen.heads, 1);
    // The exports of verify: Alice's signing key among the keys, and the chain whole against the checkpoint.
    let (keys, heads) = alice.teams.audit_exports(&team).await.unwrap();
    let parsed = escouade_audit::verify::Keys::parse(&keys).unwrap();
    let lines: Vec<(escouade_audit::verify::Place, String)> = std::fs::read_to_string(&file)
        .unwrap()
        .lines()
        .enumerate()
        .map(|(i, l)| {
            (
                escouade_audit::verify::Place {
                    file: "audit.jsonl".into(),
                    line: i + 1,
                },
                l.to_owned(),
            )
        })
        .collect();
    let checkpoints = heads
        .iter()
        .map(|l| {
            (
                escouade_audit::verify::Place {
                    file: "team".into(),
                    line: 1,
                },
                l.clone(),
            )
        })
        .collect();
    let r = escouade_audit::verify::verify(lines, Some(&parsed), checkpoints);
    assert!(r.ok(), "{r}");
}

#[test]
fn the_memory_and_the_budgets_are_said_once_never_their_text() {
    use crate::teammemory::{Entry, Provenance, Resolved, RuleView, Standing};
    let mut entry = Entry::default();
    entry.id = "0a".repeat(16);
    entry.name = "deploiement-secret".into();
    entry.body = "Le mot de passe est hunter2".into();
    entry.standing = Standing::Accepted;
    entry.reviewed_by = Some("11".repeat(16));
    entry.provenance = Provenance {
        device: "22".repeat(16),
        ..Default::default()
    };
    let resolved = Resolved {
        entries: vec![entry],
        rules: vec![RuleView {
            id: "0b".repeat(16),
            by: "11".repeat(16),
            by_name: "Alice".into(),
            count: 3,
            rule: crate::teammemory::Rule {
                ticket: Some("DEM-41".into()),
                ..Default::default()
            },
            ..Default::default()
        }],
        ..Default::default()
    };
    let names: BTreeMap<String, String> = [("11".repeat(16), "Alice Martin".to_owned())].into();
    let (mut told, mut rules) = (Default::default(), Default::default());
    let facts = teamauditor::memory_facts(&resolved, &names, &mut told, &mut rules);
    let text = format!("{facts:?}");
    assert_eq!(facts.len(), 2);
    assert!(
        text.contains("DEM-41") && text.contains("Alice Martin"),
        "{text}"
    );
    assert!(
        !text.contains("hunter2") && !text.contains("deploiement"),
        "{text}"
    );
    assert!(teamauditor::memory_facts(&resolved, &names, &mut told, &mut rules).is_empty());

    let budgets = vec![crate::teamcosts::BudgetState {
        scope: "project".into(),
        of: "p1".into(),
        name: "api".into(),
        spent: 92.0,
        budget: 100.0,
        pct: 92.0,
        text: String::new(),
    }];
    let mut seen = Default::default();
    let b = teamauditor::budget_facts(&budgets, true, "2026-11", &mut seen);
    assert_eq!(b.len(), 1);
    assert!(format!("{b:?}").contains("percent: 80"));
    assert!(teamauditor::budget_facts(&budgets, true, "2026-11", &mut seen).is_empty());
}

#[test]
fn no_tool_of_the_mcp_server_switches_reads_or_exports_the_audit() {
    let names: Vec<String> = crate::mcp::tools::Tools::tool_router()
        .list_all()
        .into_iter()
        .map(|t| t.name.to_string())
        .collect();
    assert!(names.len() > 20, "the tools are listed");
    for n in &names {
        assert!(!n.contains("audit") && !n.contains("siem"), "{n}");
    }
}

#[test]
fn an_output_asked_is_checked_before_anything_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let on_without = MachineConfig {
        on: true,
        ..Default::default()
    };
    assert!(teamauditor::save_config(dir.path(), None, &on_without).is_err());
    let udp = MachineConfig {
        on: true,
        outputs: OutputConfig {
            syslog: Some("udp://siem:514".into()),
            ..Default::default()
        },
        ..Default::default()
    };
    assert!(teamauditor::save_config(dir.path(), Some("t1"), &udp).is_err());
    let ok = config(&dir.path().join("a.jsonl"), true);
    teamauditor::save_config(dir.path(), None, &ok).unwrap();
    assert_eq!(teamauditor::load_config(dir.path(), "any"), ok);
    let mine = config(&dir.path().join("b.jsonl"), true);
    teamauditor::save_config(dir.path(), Some("t1"), &mine).unwrap();
    assert_eq!(teamauditor::load_config(dir.path(), "t1"), mine);
    assert_eq!(
        teamauditor::load_config(dir.path(), "t2"),
        ok,
        "the setting of every team"
    );
}
