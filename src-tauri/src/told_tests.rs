//! What an agent is told, held to what the MCP serves it (ESC-90): with a feature of the app or a part of the project
//! switched off, no instruction an agent is given names one of its tools, the instructions of an agent made before the
//! switch included; the user's setting is only read. And none names a tool retired with the Docs (ESC-848).

use crate::asks::{Ask, AskAnswer};
use crate::core::AgentOptions;
use crate::core_tests::{harness, Harness};
use crate::features::{Feature, TOOLS};
use crate::i18n::Lang;
use crate::model::{Project, Ticket};
use crate::parts::Part;

const OLD: &str = "# Portail\n\nIntro.\n\n## Paiement\n\nCarte.\n";

/// A project whose spec is in Escouade, imported from a SPEC.md by the Docs of before.
async fn with_spec(h: &Harness) -> Project {
    let (p, repo) = h.project(false).await;
    std::fs::write(repo.join("SPEC.md"), OLD).unwrap();
    crate::docsfollow_tests::imported(&repo, &["SPEC.md"]);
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
/// started with, those of an agent made now, a ticket's, the answer of a request that settles a decision, the MCP
/// server's; the Overseer's while it may run, and the team's Overseer's.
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
        ));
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
    none_retired(told, case);
}

/// No instruction of `told` names a tool retired with the Docs (ESC-848): an agent would call it for nothing.
fn none_retired(told: &[String], case: &str) {
    for text in told {
        for r in crate::mcp::retired::RETIRED {
            let named = text
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .any(|w| w == r.name);
            assert!(!named, "{case}: {} told in: {text}", r.name);
        }
    }
}

#[tokio::test]
async fn the_documents_of_before_leave_what_agents_are_told_and_the_spec_line_stays() {
    let h = harness("told-docs-app");
    let p = with_spec(&h).await;
    let project = h.core.project(&p.id).unwrap();
    // The spec's line (and the old file it replaced), whatever the Docs of before.
    let follow = h.core.docs_follow(&project, Lang::Fr).await.unwrap();
    assert!(
        follow.starts_with(&crate::docsimport::follow_head(Lang::Fr)) && follow.contains("SPEC.md"),
        "{follow}"
    );
    let fresh = made(&h, &p).await.unwrap();
    assert!(
        fresh.contains(&crate::docsimport::follow_head(Lang::Fr)),
        "{fresh}"
    );
    // ESC-848: the documents are no tool any more, never told; nor a decision asked at each ticket (ESC-844).
    assert!(
        !fresh.contains(&crate::memory::docs_line(Lang::Fr)),
        "{fresh}"
    );
    assert!(!fresh.contains("propose_decision"), "{fresh}");
    // An agent made before, told of the documents: started without them, the spec's line and the rest word for word.
    let earlier = format!(
        "Ticket DEM-7. {follow} {} {}",
        crate::memory::docs_line(Lang::Fr),
        crate::core::with_memory(Lang::Fr, None).unwrap_or_default()
    );
    let now = h.core.told_now(&p.id, Some(earlier.clone())).unwrap();
    assert!(!now.contains(&crate::memory::docs_line(Lang::Fr)), "{now}");
    assert!(
        now.contains(&follow) && now.contains("DEM-7") && now.contains("search_memory"),
        "{now}"
    );
    assert!(!now.contains("  "), "{now}");
    none_retired(&[now, fresh], "made before");
    // The Docs of before off in the settings: the same, and the user's setting only read.
    h.core
        .settings
        .write()
        .features
        .get_or_insert_with(Default::default)
        .docs = Some(false);
    let settings = serde_json::to_value(&*h.core.settings.read()).unwrap();
    assert_eq!(h.core.docs_follow(&project, Lang::Fr).await, Some(follow));
    let _ = made(&h, &p).await.unwrap();
    assert_eq!(
        serde_json::to_value(&*h.core.settings.read()).unwrap(),
        settings
    );
}

#[tokio::test]
async fn each_feature_off_its_tools_are_named_in_no_instruction_of_an_agent() {
    for (f, _) in TOOLS {
        let h = harness(&format!("told-off-{}", format!("{f:?}").to_lowercase()));
        let p = with_spec(&h).await;
        let stale = made(&h, &p).await;
        // Everything on: the instructions name the Kanban's tools and the Overseer's (else this test proves nothing).
        let all = everything_told(&h, &p, &stale)
            .await
            .into_iter()
            .map(|(_, t)| t)
            .collect::<Vec<_>>()
            .join(" ");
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
    for part in [Part::Kanban] {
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
            h.core
                .settings
                .write()
                .features
                .get_or_insert_with(Default::default)
                .docs = Some(false);
        }
        let now = h.core.told_now(&p.id, Some(old.clone())).unwrap();
        assert_eq!(
            now,
            format!("Ticket DEM-7. {}", crate::docsimport::follow_head(Lang::Fr)),
            "Docs off: {off}"
        );
    }
}
