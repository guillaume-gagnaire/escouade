//! The MCP tools Escouade no longer has (ESC-848, Docs B5, `docs/DOCS-B5.md`): absent from the list the server gives,
//! but a client that still calls one (a harness that kept an old list, an agent's habit, a skill or a prompt written
//! before) is answered why, and what to do instead, rather than « unknown tool ». The answer is an error result of the
//! tool, as a feature switched off gives, never a refusal of the protocol: the agent reads it and goes on.

use crate::i18n::Lang;

/// A tool retired, and what replaces it.
pub struct Retired {
    pub name: &'static str,
    /// What to do instead, in French and in English.
    pub instead: (&'static str, &'static str),
}

const DECISIONS: (&str, &str) = (
    "Le registre des décisions reste lisible dans `.escouade/decisions/` du dépôt, mais Escouade n’en écrit plus : un choix à faire se demande dans « À toi » (ask_user), et le pourquoi d’un changement se dit dans le ticket.",
    "The register of the decisions stays readable in `.escouade/decisions/` of the repository, but Escouade writes no more of it: a choice to make is asked in “Your turn” (ask_user), and the why of a change is told in the ticket.",
);
const DOCUMENTS: (&str, &str) = (
    "Les fichiers de `.escouade/documents/` restent dans le dépôt : lis-les comme n’importe quel fichier. Un fichier à joindre passe par le ticket, l’agent ou « À toi ».",
    "The files of `.escouade/documents/` stay in the repository: read them as any file. A file to join goes through the ticket, the agent or “Your turn”.",
);
const SHARE: (&str, &str) = (
    "La spec part avec le code, dans le commit du ticket : il n’y a plus de docs à partager à part.",
    "The spec goes with the code, in the ticket's commit: there are no docs to share apart any more.",
);

/// Every tool retired by ESC-848.
pub const RETIRED: &[Retired] = &[
    Retired {
        name: "list_decisions",
        instead: DECISIONS,
    },
    Retired {
        name: "read_decision",
        instead: DECISIONS,
    },
    Retired {
        name: "propose_decision",
        instead: DECISIONS,
    },
    Retired {
        name: "replace_decision",
        instead: DECISIONS,
    },
    Retired {
        name: "list_documents",
        instead: DOCUMENTS,
    },
    Retired {
        name: "read_document",
        instead: DOCUMENTS,
    },
    Retired {
        name: "search_documents",
        instead: DOCUMENTS,
    },
    Retired {
        name: "add_document",
        instead: DOCUMENTS,
    },
    Retired {
        name: "get_docs_to_share",
        instead: SHARE,
    },
    Retired {
        name: "share_docs",
        instead: SHARE,
    },
];

/// Why `tool` is answered by an error, when it is one Escouade retired; None for any other.
pub fn why(tool: &str, lang: Lang) -> Option<String> {
    let r = RETIRED.iter().find(|r| r.name == tool)?;
    let (fr, en) = r.instead;
    Some(match lang {
        Lang::Fr => format!(
            "L’outil « {tool} » a été retiré d’Escouade avec l’espace Docs (2.3, ESC-848) : il ne fait plus rien. {fr} La spec du produit se lit et se tient dans `.escouade/spec/` (get_spec_tree, read_spec_page, write_spec_page, search_spec, ou les fichiers)."
        ),
        Lang::En => format!(
            "The tool “{tool}” was retired from Escouade with the Docs space (2.3, ESC-848): it does nothing any more. {en} The product's spec is read and kept in `.escouade/spec/` (get_spec_tree, read_spec_page, write_spec_page, search_spec, or the files)."
        ),
    })
}
