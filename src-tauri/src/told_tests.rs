//! What an agent is told, held to what the MCP serves it (ESC-90): with a feature of the app or a part of the project
//! switched off, no instruction an agent is given names one of its tools, the instructions of an agent made before the
//! switch included; the user's setting is only read.

use crate::asks::{Ask, AskAnswer};
use crate::core::AgentOptions;
use crate::core_tests::{harness, Harness};
use crate::features::{Feature, TOOLS};
use crate::i18n::Lang;
use crate::model::{Project, Ticket};
use crate::parts::Part;

const OLD: &str = "# Portail\n\nIntro.\n\n## Paiement\n\nCarte.\n";

/// A project whose spec is in Escouade, imported from a SPEC.md.
async fn with_spec(h: &Harness) -> Project {
    let (p, repo) = h.project(false).await;
    std::fs::write(repo.join("SPEC.md"), OLD).unwrap();
    h.core
        .docs_space(&p.id, None)
        .await
        .unwrap()
        .import("SPEC.md", None)
        .unwrap();
    p
}

fn ticket(p: &Project) -> Ticket {
    Ticket {
        id: "t1".into(),
        project_id: p.id.clone(),
        key: "DEM-7".into(),
        title: "Quatre échéances".into(),
        max_loops: 3,
        ..Default::default()
    }
}

/// An agent made now, with a ticket's protocol as a ticket's agent is: the instructions it keeps.
async fn made(h: &Harness, p: &Project) -> Option<String> {
    let project = h.core.project(&p.id).unwrap();
    let protocol =
        h.core
            .ticket_instructions(&project, Lang::Fr, &ticket(p), Some(4130), false, None);
    let id = h
        .core
        .create_agent_with(
            &p.id,
            AgentOptions {
                append_prompt: Some(protocol),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .meta
        .id;
    let kept = h.core.agent(&id).unwrap().lock().meta.append_prompt.clone();
    kept
}

fn features_off(h: &Harness, off: &[Feature]) {
    let mut s = h.core.settings.write();
    let f = s.features.get_or_insert_with(Default::default);
    for g in off {
        f.set(*g, false);
    }
}

/// Who is told: an agent of the project, or an Overseer, which follows every project.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Who {
    Agent,
    Overseer,
}

/// Every instruction an agent would be given now, in both languages: those an agent of `p` made earlier (`stale`) is
/// started with, those of an agent made now, a ticket's, the answer of a request that settles a decision, the
/// discussions of the Docs while they may start, the MCP server's; the Overseer's while it may run, and the team's
/// Overseer's.
async fn everything_told(h: &Harness, p: &Project, stale: &Option<String>) -> Vec<(Who, String)> {
    let project = h.core.project(&p.id).unwrap();
    let kanban = h.core.feature_on(Feature::Kanban);
    let mut out = vec![
        crate::mcp::tools::INSTRUCTIONS.to_string(),
        h.core.told_now(&p.id, stale.clone()).unwrap_or_default(),
        h.core.told_now(&p.id, made(h, p).await).unwrap_or_default(),
    ];
    let mut overseers = Vec::new();
    for lang in [Lang::Fr, Lang::En] {
        let follow = h.core.docs_follow(&project, lang).await;
        let protocol = h.core.ticket_instructions(
            &project,
            lang,
            &ticket(p),
            Some(4130),
            false,
            follow.as_deref(),
        );
        out.push(
            crate::core::with_memory_of(
                lang,
                crate::core::with_follow(Some(protocol), follow.as_deref()),
                h.core.told_of(&project),
            )
            .unwrap_or_default(),
        );
        // The Overseer runs only while its feature is on.
        if h.core.feature_on(Feature::Overseer) {
            overseers.push(crate::overseer::instructions(lang, kanban));
            overseers.push(crate::overseer::wake_text(lang, &[], 3, kanban));
        }
        overseers.push(crate::teamoverseer::instructions(
            lang,
            "Acme",
            h.core.feature_on(Feature::Overseer),
        ));
        let ask = Ask {
            id: "a-1".into(),
            project_id: p.id.clone(),
            decision: true,
            ..Default::default()
        };
        out.push(crate::asks::answer_text(
            lang,
            &ask,
            &AskAnswer {
                text: Some("B".into()),
                ..Default::default()
            },
            h.core.docs_served(&p.id),
        ));
        // A discussion of the Docs starts only while they are served.
        if h.core.part_check(&p.id, Part::Docs).is_ok() {
            for kind in [
                crate::discussion::Kind::Discussion,
                crate::discussion::Kind::Brainstorm,
            ] {
                out.push(crate::discussion::instructions_of(
                    lang,
                    kind,
                    &p.name,
                    h.core.part_on(&p.id, Part::Kanban),
                ));
            }
        }
    }
    out.into_iter()
        .map(|t| (Who::Agent, t))
        .chain(overseers.into_iter().map(|t| (Who::Overseer, t)))
        .collect()
}

/// No instruction of `told` names a tool the MCP does not serve to the agents of `p`: of a feature off, or of a part
/// off in the project.
fn none_off(h: &Harness, p: &Project, told: &[String], case: &str) {
    for (f, _) in TOOLS {
        let served = |t: &str| {
            h.core.tool_refusal(t).is_none() && h.core.tool_refusal_in(t, &p.id).is_none()
        };
        for text in told {
            let named: Vec<_> = crate::told::named_of(text, *f)
                .into_iter()
                .filter(|t| !served(t))
                .collect();
            assert!(
                named.is_empty(),
                "{case}: {f:?} off, yet {named:?} told in: {text}"
            );
        }
    }
}

#[tokio::test]
async fn the_docs_off_in_the_app_take_the_documents_from_what_agents_are_told_never_the_spec() {
    let h = harness("told-docs-app");
    let p = with_spec(&h).await;
    let project = h.core.project(&p.id).unwrap();
    // Served: the spec's line (and the old file it replaced), the documents.
    assert!(h.core.docs_served(&p.id));
    let follow = h.core.docs_follow(&project, Lang::Fr).await.unwrap();
    assert!(
        follow.starts_with(&crate::docsimport::follow_head(Lang::Fr)) && follow.contains("SPEC.md"),
        "{follow}"
    );
    let earlier = made(&h, &p).await.unwrap();
    for said in [
        crate::docsimport::follow_head(Lang::Fr),
        crate::memory::docs_line(Lang::Fr),
    ] {
        assert!(earlier.contains(&said), "{earlier}");
    }
    // ESC-844: no decision asked at each ticket.
    assert!(!earlier.contains("propose_decision"), "{earlier}");
    assert_eq!(
        h.core.told_now(&p.id, Some(earlier.clone())),
        Some(earlier.clone())
    );

    features_off(&h, &[Feature::Docs]);
    let settings = serde_json::to_value(&*h.core.settings.read()).unwrap();
    // The project's own switch stays on: the feature of the app takes them all the same.
    assert!(crate::parts::on(
        &h.core.project(&p.id).unwrap(),
        Part::Docs
    ));
    assert!(!h.core.docs_served(&p.id));
    // The spec's line stays, whatever the Docs (ESC-844).
    assert_eq!(h.core.docs_follow(&project, Lang::Fr).await, Some(follow));
    assert!(h.core.docs_follow(&project, Lang::En).await.is_some());
    // The agent made before the switch: started without the documents, the spec's line and the rest kept word for word.
    let now = h.core.told_now(&p.id, Some(earlier.clone())).unwrap();
    assert!(
        crate::told::named_of(&now, Feature::Docs).is_empty(),
        "{now}"
    );
    assert!(
        now.contains(&crate::docsimport::follow_head(Lang::Fr)) && now.contains("SPEC.md"),
        "{now}"
    );
    assert!(!now.contains(&crate::memory::docs_line(Lang::Fr)), "{now}");
    assert!(
        now.contains("DEM-7") && now.contains("search_memory"),
        "{now}"
    );
    assert!(!now.contains("  "), "{now}");
    // Made now: none either, and the spec's line.
    let fresh = made(&h, &p).await.unwrap();
    assert!(
        crate::told::named_of(&fresh, Feature::Docs).is_empty(),
        "{fresh}"
    );
    assert!(fresh.contains(&crate::docsimport::follow_head(Lang::Fr)));
    // The user's setting only read: Docs still off, nothing else changed, no part turned on or off.
    assert_eq!(
        serde_json::to_value(&*h.core.settings.read()).unwrap(),
        settings
    );
    assert!(!h.core.feature_on(Feature::Docs));
}

#[tokio::test]
async fn each_feature_off_its_tools_are_named_in_no_instruction_of_an_agent() {
    for (f, _) in TOOLS {
        let h = harness(&format!("told-off-{}", format!("{f:?}").to_lowercase()));
        let p = with_spec(&h).await;
        let stale = made(&h, &p).await;
        // Everything on: the instructions name the Docs' tools and the Kanban's (else this test proves nothing).
        let all = everything_told(&h, &p, &stale)
            .await
            .into_iter()
            .map(|(_, t)| t)
            .collect::<Vec<_>>()
            .join(" ");
        assert!(!crate::told::named_of(&all, Feature::Docs).is_empty());
        assert!(!crate::told::named_of(&all, Feature::Kanban).is_empty());
        assert!(!crate::told::named_of(&all, Feature::Overseer).is_empty());

        features_off(&h, &[*f]);
        let told: Vec<String> = everything_told(&h, &p, &stale)
            .await
            .into_iter()
            .map(|(_, t)| t)
            .collect();
        none_off(&h, &p, &told, &format!("{f:?}"));
        // What it names nowhere: its tools.
        for text in &told {
            assert!(crate::told::named_of(text, *f).is_empty(), "{f:?}: {text}");
        }
    }
}

#[tokio::test]
async fn each_part_off_in_the_project_its_tools_are_named_in_no_instruction_of_its_agents() {
    for part in [Part::Docs, Part::Kanban] {
        let h = harness(&format!("told-part-{}", format!("{part:?}").to_lowercase()));
        let p = with_spec(&h).await;
        let stale = made(&h, &p).await;
        h.core.set_project_part(&p.id, part, Some(false)).unwrap();
        // The Overseers follow every project: theirs follow the features of the app alone.
        let told: Vec<String> = everything_told(&h, &p, &stale)
            .await
            .into_iter()
            .filter(|(who, _)| *who == Who::Agent)
            .map(|(_, t)| t)
            .collect();
        none_off(&h, &p, &told, &format!("{part:?}"));
        let feature = part.feature().unwrap();
        for text in &told {
            assert!(
                crate::told::named_of(text, feature).is_empty(),
                "{part:?}: {text}"
            );
        }
    }
}

#[test]
fn a_tool_is_named_as_a_whole_word_alone() {
    assert_eq!(
        crate::told::named_of("lis get_ticket_file (index)", Feature::Kanban),
        vec!["get_ticket_file"]
    );
    assert!(
        crate::told::named_of("get_workflows et get_workflow_tracks", Feature::Workflows)
            .is_empty()
    );
    assert_eq!(
        crate::told::named_of("(get_workflow)", Feature::Workflows),
        vec!["get_workflow"]
    );
}

#[test]
fn what_is_taken_out_of_the_docs_leaves_the_rest_word_for_word_in_both_languages() {
    for lang in [Lang::Fr, Lang::En] {
        let follow = format!(
            "{}{}",
            crate::docsimport::follow_head(lang),
            crate::docsimport::follow_imports(lang, "SPEC.md (2026-11-01), docs ; a, b")
        );
        let prompt = format!(
            "Début. {follow} Milieu. {} Fin.",
            crate::memory::docs_line(lang)
        );
        // The spec's line is not the Docs' (ESC-844): it stays.
        assert_eq!(
            crate::told::without_docs(&prompt),
            format!("Début. {follow} Milieu. Fin.")
        );
        assert_eq!(
            crate::told::without_docs(&crate::memory::docs_line(lang)),
            ""
        );
    }
    // Nothing of the Docs: untouched.
    assert_eq!(crate::told::without_docs("a  b"), "a  b");
}

/// ESC-844: an agent made before keeps its instructions (given again at each start); what they said of the spec becomes
/// the one line, and the decision asked at each ticket goes, whatever the Docs.
#[test]
fn what_an_agent_made_before_was_told_of_the_spec_becomes_the_one_line() {
    for lang in [Lang::Fr, Lang::En] {
        let imports = crate::docsimport::follow_imports(lang, "SPEC.md (2026-11-01), docs ; a, b");
        let old = format!(
            "Début. {} {}{imports} Fin.",
            crate::told::former_spec_rule(lang),
            crate::told::former_head(lang)
        );
        let now = crate::told::brought_up(&old);
        assert_eq!(
            now,
            format!(
                "Début. {}{imports} Fin.",
                crate::docsimport::follow_head(lang)
            )
        );
        for tool in ["propose_decision", "list_decisions", "search_spec"] {
            assert!(!now.contains(tool), "{now}");
        }
        // Made since: untouched.
        assert_eq!(crate::told::brought_up(&now), now);
    }
    assert_eq!(crate::told::brought_up("a  b"), "a  b");
}

#[tokio::test]
async fn an_agent_made_before_is_started_with_the_spec_line_and_no_decision_docs_on_or_off() {
    let h = harness("told-brought-up");
    let p = with_spec(&h).await;
    let old = format!(
        "Ticket DEM-7. {} {}",
        crate::told::former_spec_rule(Lang::Fr),
        crate::told::former_head(Lang::Fr)
    );
    for off in [false, true] {
        if off {
            features_off(&h, &[Feature::Docs]);
        }
        let now = h.core.told_now(&p.id, Some(old.clone())).unwrap();
        assert_eq!(
            now,
            format!("Ticket DEM-7. {}", crate::docsimport::follow_head(Lang::Fr)),
            "Docs off: {off}"
        );
    }
}
