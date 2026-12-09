//! What every agent of a project with a spec is told of it (ESC-278, ESC-844, `docs/SPEC-AGENTS.md`): one line on the
//! folder of the repository, and the old spec files an import of the Docs once took in (`.escouade/spec/.imports.json`),
//! which are not the spec any more. The import itself went with the Docs' core (ESC-848, `docs/DOCS-B5.md`); what it
//! recorded is still read.

use serde::Serialize;

use crate::docs::{self, Space};
use crate::i18n::Lang;

/// Where the imports are kept, in `.escouade/spec/` (shared like the pages, which skip dot files).
const IMPORTS: &str = ".imports.json";

/// An import: where the spec came from (relative to the project) and the day.
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
pub struct ImportedFrom {
    pub path: String,
    pub at: String,
}

#[derive(Serialize, serde::Deserialize)]
struct ImportsFile {
    imports: Vec<ImportedFrom>,
}

/// The first sentence of `Space::follow_rule`, the whole of what an agent is told of the spec (ESC-844,
/// docs/SPEC-AGENTS.md): one line, on the folder of the repository, naming no tool and asking no decision, so that it
/// holds whatever the Docs and the harness.
pub(crate) fn follow_head(lang: Lang) -> String {
    tr_in!(
        lang,
        "La spec du produit est dans `.escouade/spec/` : lis la page du sujet, et mets-la à jour si ton ticket change \
         ce que fait le produit.",
        "The product's spec is in `.escouade/spec/`: read the page of the subject, and update it if your ticket changes \
         what the product does."
    )
}

/// Its second, after it: the old spec files (`from`) are not the spec any more.
pub(crate) fn follow_imports(lang: Lang, from: &str) -> String {
    tr_in!(
        lang,
        " Ancienne spec, importée dans Escouade : {from} ; ne la lis pas comme spec, ne la mets pas à jour.",
        " Old spec, imported into Escouade: {from}; don’t read it as the spec, don’t update it."
    )
}

impl Space {
    /// What was imported into this spec: the paths (files or folders) it came from, with the day.
    pub fn imported(&self) -> Vec<ImportedFrom> {
        docs::DocFile::of(IMPORTS)
            .and_then(|f| self.raw_read(docs::SPEC, &f))
            .ok()
            .and_then(|t| serde_json::from_str::<ImportsFile>(&t).ok())
            .map(|f| f.imports)
            .unwrap_or_default()
    }

    /// What every agent of a project with a spec (one page at least) is told: its one line (`follow_head`), and the
    /// old spec files (`imported`), which are not the spec any more. None for a project with no spec.
    pub fn follow_rule(&self, lang: Lang) -> Option<String> {
        if self.spec_tree().is_empty() {
            return None;
        }
        let mut rule = follow_head(lang);
        let imports = self.imported();
        if !imports.is_empty() {
            let from = imports
                .iter()
                .map(|i| format!("{} ({})", i.path, i.at))
                .collect::<Vec<_>>()
                .join(", ");
            rule.push_str(&follow_imports(lang, &from));
        }
        Some(rule)
    }
}
