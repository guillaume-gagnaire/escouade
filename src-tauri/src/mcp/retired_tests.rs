//! The tools retired with the Docs (ESC-848, `docs/DOCS-B5.md`): out of the list, and a client that still calls one is
//! answered an error that says why and what to do instead, in its language, the call in the activity log as refused.

use super::retired::{why, RETIRED};
use super::tests::names;
use super::tools_tests::{as_agent, call, external, last_entry, project, put_agent};
use crate::core_tests::harness;
use crate::i18n::Lang;
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn a_retired_tool_is_listed_nowhere_and_answers_a_clear_error() {
    let h = harness("mcp-retired");
    let p = project(&h).await;
    let a = put_agent(&h, &p, "Alice", 1);
    for c in [external(&h).await, as_agent(&h, &a.id).await] {
        let listed = names(&c.list_all_tools().await.unwrap());
        for r in RETIRED {
            assert!(!listed.iter().any(|n| n == r.name), "{} listed", r.name);
            let (text, error) = call(&c, r.name, json!({ "project": p.id })).await;
            assert!(error, "{}: {text}", r.name);
            assert!(
                text.contains(r.name)
                    && text.contains(".escouade/spec/")
                    && text.contains("search_spec"),
                "{}: {text}",
                r.name
            );
            let (_, tool, _, outcome) = last_entry(&h);
            assert_eq!((tool.as_str(), outcome), (r.name, "refused"));
        }
        // The spec's tools are still served.
        for tool in [
            "get_spec_tree",
            "read_spec_page",
            "write_spec_page",
            "search_spec",
        ] {
            assert!(listed.iter().any(|n| n == tool), "{tool}");
        }
        c.cancel().await.unwrap();
    }
    h.core.mcp.stop();
}

#[test]
fn each_retired_tool_says_why_in_both_languages_and_another_tool_is_none() {
    for r in RETIRED {
        let fr = why(r.name, Lang::Fr).unwrap();
        let en = why(r.name, Lang::En).unwrap();
        assert!(fr.contains("retiré") && fr.contains(r.name), "{fr}");
        assert!(en.contains("retired") && en.contains(r.name), "{en}");
        assert!(crate::i18n::check::french_in(&en).is_none(), "{en}");
    }
    assert_eq!(RETIRED.len(), 10);
    for tool in ["get_spec_tree", "search_memory", "nothing"] {
        assert_eq!(why(tool, Lang::Fr), None, "{tool}");
    }
    // None of them is still a tool of a feature or a part: the server would list it again.
    for r in RETIRED {
        assert_eq!(crate::features::of_tool(r.name), None, "{}", r.name);
        assert_eq!(crate::parts::of_tool(r.name), None, "{}", r.name);
    }
}
