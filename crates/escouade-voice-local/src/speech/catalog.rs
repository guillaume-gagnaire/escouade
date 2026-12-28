//! The voices the app offers: those of `voices.json`, shipped with the app, and no other. The list is kept by hand
//! (decided with the user, 2026-12-28): a voice enters it once checked, in a commit of its own; no script writes it from
//! a catalog.
//!
//! What is checked (decided with the user, 2026-10-15): the model's licence permissive (MIT, Apache-2.0, BSD, CC0, CC BY
//! and CC BY-SA with their attribution, public domain; the GPL family waits for a confirmation); its dataset's too when
//! it is known (no NC, no ND, no « research only »); whose voice it is, and that it is not a character's, a known
//! person's or a brand's. The licences are those of Hugging Face: the model's card, the MODEL_CARD of an official voice,
//! the card of the dataset. `allowed` checks again what the list itself can tell.
//!
//! `node scripts/piper-voices-check.mjs` checks the files of each voice at its revision.

use serde::{Deserialize, Serialize};

/// What a licence lets one do, as the rule sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Licence {
    /// Free to use; `attribution`: the author must be credited (CC BY, CC BY-SA).
    Permissive {
        attribution: bool,
    },
    /// GPL, AGPL, LGPL: compatible with Escouade's, but waiting for a confirmation.
    Copyleft,
    NonCommercial,
    NoDerivatives,
    /// For research only, or a company's name where a licence should be.
    Restricted,
    Unknown,
}

/// What a licence's text (an SPDX id, a name, an URL) says, as the rule sees it.
pub fn licence(text: Option<&str>) -> Licence {
    let Some(raw) = text.map(str::trim).filter(|t| !t.is_empty()) else {
        return Licence::Unknown;
    };
    let t = raw.to_lowercase().replace(['_', ' '], "-");
    let has = |s: &str| t.contains(s);
    if has("see-url") || has("see-license") || t == "other" || t == "unknown" {
        return Licence::Unknown;
    }
    if has("research") || has("blizzard") {
        return Licence::Restricted;
    }
    if has("-nd") || has("/nd") || has("noderiv") {
        return Licence::NoDerivatives;
    }
    if has("-nc") || has("/nc") || has("noncommercial") || has("non-commercial") {
        return Licence::NonCommercial;
    }
    if has("gpl") {
        return Licence::Copyleft;
    }
    if has("cc0") || has("publicdomain/zero") || has("public-domain") || t == "unlicense" {
        return Licence::Permissive { attribution: false };
    }
    if has("by-sa") || has("cc-by") || has("licenses/by/") || has("cc-by-4") {
        return Licence::Permissive { attribution: true };
    }
    if t == "mit" || t.starts_with("mit-") || has("apache") || t.starts_with("bsd") || has("isc") {
        return Licence::Permissive { attribution: false };
    }
    // A company's or a game's name (« Valve », « Riot Games »).
    Licence::Restricted
}

/// Names that are a character's, a known person's or a brand's, whatever their licence says.
const NOT_OURS: &[&str] = &[
    "glados",
    "wheatley",
    "cave_johnson",
    "cave-johnson",
    "announcer",
    "death",
    "eminem",
    "picard",
    "hal-9000",
    "hal9000",
    "bender",
    "jarvis",
    "huberman",
    "optimus",
    "ahsoka",
    "kronk",
    "bmo",
    "rocket",
    "tiktok",
    "candycrush",
    "babymetal",
    "overwatch",
    "subnautica",
    "fedcomp",
    "unclefred",
    "scaramouche",
    "kuroki",
    "patrick",
    "fortune",
    "fuze",
    "dota",
    "valorant",
    "counter-strike",
    "css-",
    "data_7024",
    "mattheo",
];

/// A voice the app offers: what `voices.json` holds for it.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInfo {
    /// The name of its file without `.onnx` for an official voice (`fr_FR-siwis-medium`), a name of its own otherwise.
    pub id: String,
    /// The language of the interface it speaks (`fr`, `en`), and its own locale (`en_GB`) when it is known.
    pub lang: String,
    pub locale: Option<String>,
    pub name: String,
    pub quality: String,
    #[serde(default)]
    pub speakers: u32,
    #[serde(default)]
    pub speaker_names: Vec<String>,
    #[serde(default)]
    pub sample_rate: u32,
    pub repo: String,
    /// The commit of `repo` it is downloaded at (ESC-664), where its files have the sizes and SHA-256 below: a file
    /// changed upstream (a voice retrained) never breaks its download.
    pub revision: String,
    pub onnx: String,
    pub json: String,
    pub onnx_size: u64,
    pub onnx_sha256: String,
    pub json_size: u64,
    pub json_sha256: String,
    pub license: String,
    pub dataset_license: Option<String>,
    pub dataset_url: Option<String>,
    /// What must be shown with it (CC BY): the work, its author or source, and the licence.
    pub attribution: Option<String>,
}

/// What the rule says of a voice of the list: its licences (the dataset's when known) permissive, and its name none of a
/// character, a person or a brand. A voice added by mistake, or that no longer passes (the rule made stricter), is not
/// offered.
pub fn allowed(v: &VoiceInfo) -> bool {
    let lower = format!("{} {} {}", v.id, v.name, v.repo).to_lowercase();
    matches!(licence(Some(&v.license)), Licence::Permissive { .. })
        && matches!(
            licence(v.dataset_license.as_deref()),
            Licence::Permissive { .. } | Licence::Unknown
        )
        && !NOT_OURS.iter().any(|n| lower.contains(n))
}

/// The voices the app ships.
pub fn shipped() -> &'static [VoiceInfo] {
    static LIST: std::sync::OnceLock<Vec<VoiceInfo>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        let all: Vec<VoiceInfo> =
            serde_json::from_str(include_str!("voices.json")).expect("voices.json is valid");
        all.into_iter().filter(allowed).collect()
    })
}

/// The voice of a first conversation in `lang`, when the settings name none (decided at implementation: an official
/// voice of medium quality, its dataset in the public domain or under CC BY, ~63 MB).
pub fn default_voice(lang: &str) -> &'static str {
    match lang {
        "fr" => "fr_FR-siwis-medium",
        _ => "en_US-ljspeech-medium",
    }
}

pub fn find(id: &str) -> Option<&'static VoiceInfo> {
    shipped().iter().find(|v| v.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_downloads_at_the_commit_its_repository_is_pinned_to() {
        // ESC-664: `main` of rhasspy/piper-voices was retrained (siwis's settings 6369 bytes, 4875 in the catalog).
        let v = find("fr_FR-siwis-medium").unwrap();
        assert_eq!(v.revision, "e7229f7d33a10e145e109b886d661984201ac3c4");
        assert_eq!(
            super::super::file_url("https://huggingface.co/", v, &v.json),
            "https://huggingface.co/rhasspy/piper-voices/resolve/e7229f7d33a10e145e109b886d661984201ac3c4/fr/fr_FR/siwis/medium/fr_FR-siwis-medium.onnx.json"
        );
        for v in shipped() {
            assert!(
                v.revision.len() == 40 && v.revision.chars().all(|c| c.is_ascii_hexdigit()),
                "{} is pinned to a commit, not {:?}",
                v.id,
                v.revision
            );
        }
        // One commit per repository.
        let mut by_repo = std::collections::HashMap::new();
        for v in shipped() {
            assert_eq!(
                by_repo
                    .entry(v.repo.as_str())
                    .or_insert(v.revision.as_str()),
                &v.revision.as_str(),
                "{}",
                v.repo
            );
        }
    }

    #[test]
    fn whisper_s_models_download_at_a_pinned_commit() {
        assert_eq!(crate::models::MODELS_REVISION.len(), 40);
        assert_eq!(
            crate::models::MODELS_URL,
            format!(
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/{}",
                crate::models::MODELS_REVISION
            )
        );
    }

    /// What Hugging Face says of `url` without downloading it: its size and, for a file in LFS, its SHA-256
    /// (`X-Linked-Size`, `X-Linked-ETag`, `client` not following redirections); a small file not in LFS is downloaded and hashed.
    pub(crate) async fn published(client: &reqwest::Client, url: &str) -> (u64, String) {
        let r = client
            .head(url)
            .header("User-Agent", "escouade")
            .send()
            .await
            .unwrap();
        let h = |k: &str| {
            r.headers()
                .get(k)
                .and_then(|v| v.to_str().ok())
                .map(|v| v.trim_matches('"').to_string())
        };
        if let (Some(size), Some(etag)) = (h("x-linked-size"), h("x-linked-etag")) {
            if etag.len() == 64 {
                return (size.parse().unwrap(), etag);
            }
        }
        // The small file itself, its redirection followed.
        let bytes = reqwest::Client::new()
            .get(url)
            .header("User-Agent", "escouade")
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .bytes()
            .await
            .unwrap();
        use sha2::Digest;
        let sha = sha2::Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        (bytes.len() as u64, sha)
    }

    /// The French voice of a first conversation, really downloaded the way the app does it, at its pinned revision:
    /// its settings are the 4875 bytes of the catalog, not the 6369 of the voice retrained on `main` (ESC-664).
    /// Run by hand: `ESCOUADE_TEST_REAL_VOICE=<folder> cargo test -p escouade-voice-local --lib -- --ignored
    /// a_real_french_voice` (63 MB).
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "downloads a real voice: ESCOUADE_TEST_REAL_VOICE=<folder>"]
    async fn a_real_french_voice_downloads_at_its_revision() {
        let Ok(dir) = std::env::var("ESCOUADE_TEST_REAL_VOICE") else {
            return;
        };
        let store = super::super::VoiceStore { dir: dir.into() };
        let v = find("fr_FR-siwis-medium").unwrap();
        let _ = store.delete(&v.id);
        let started = std::time::Instant::now();
        store
            .download(
                &reqwest::Client::new(),
                super::super::VOICES_URL,
                v,
                &std::sync::atomic::AtomicBool::new(false),
                |_| {},
            )
            .await
            .unwrap();
        assert!(store.has(v));
        assert_eq!(std::fs::metadata(store.config(&v.id)).unwrap().len(), 4875);
        eprintln!(
            "{} downloaded at {} in {:?}: {} + {} bytes, SHA-256 checked",
            v.id,
            v.revision,
            started.elapsed(),
            v.onnx_size,
            v.json_size
        );
    }

    /// Every file of `voices.json` and of whisper.cpp's `CATALOG`, at the commit it is pinned to, has the size and the
    /// SHA-256 the app checks (ESC-664). Run by hand, on the network: `cargo test -p escouade-voice-local --lib --
    /// --ignored the_pinned_files_are_the_catalog_s` (and `node scripts/piper-voices-check.mjs` does the same).
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "on the network: Hugging Face"]
    async fn the_pinned_files_are_the_catalog_s() {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let mut bad = Vec::new();
        let all: Vec<VoiceInfo> = serde_json::from_str(include_str!("voices.json")).unwrap();
        for v in &all {
            for (file, size, sha) in [
                (&v.onnx, v.onnx_size, &v.onnx_sha256),
                (&v.json, v.json_size, &v.json_sha256),
            ] {
                let url = super::super::file_url(super::super::VOICES_URL, v, file);
                let got = published(&client, &url).await;
                if got != (size, sha.clone()) {
                    bad.push(format!("{url}: {got:?}, ({size}, {sha}) expected"));
                }
            }
        }
        for m in crate::models::CATALOG {
            let url = format!("{}/ggml-{}.bin", crate::models::MODELS_URL, m.id);
            let got = published(&client, &url).await;
            if got != (m.size, m.sha256.to_string()) {
                bad.push(format!(
                    "{url}: {got:?}, ({}, {}) expected",
                    m.size, m.sha256
                ));
            }
        }
        eprintln!(
            "{} voices and {} models checked",
            all.len(),
            crate::models::CATALOG.len()
        );
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn licences_are_read_from_their_ids_names_and_urls() {
        let p = |a| Licence::Permissive { attribution: a };
        assert_eq!(licence(Some("MIT")), p(false));
        assert_eq!(licence(Some("apache-2.0")), p(false));
        assert_eq!(licence(Some("CC0")), p(false));
        assert_eq!(licence(Some("public domain")), p(false));
        assert_eq!(licence(Some("CC-BY 4.0")), p(true));
        assert_eq!(
            licence(Some("https://creativecommons.org/licenses/by/4.0/")),
            p(true)
        );
        assert_eq!(
            licence(Some("http://creativecommons.org/licenses/by-sa/4.0/")),
            p(true)
        );
        assert_eq!(licence(Some("CC BY-NC-SA 4.0")), Licence::NonCommercial);
        assert_eq!(
            licence(Some("https://creativecommons.org/licenses/by-nc/4.0/")),
            Licence::NonCommercial
        );
        assert_eq!(licence(Some("cc-by-nc-nd-4.0")), Licence::NoDerivatives);
        assert_eq!(licence(Some("AGPLv3")), Licence::Copyleft);
        assert_eq!(licence(Some("gpl-3.0")), Licence::Copyleft);
        assert_eq!(
            licence(Some(
                "https://www.cstr.ed.ac.uk/projects/blizzard/2013/lessac_blizzard2013/license.html"
            )),
            Licence::Restricted
        );
        assert_eq!(licence(Some("Valve")), Licence::Restricted);
        assert_eq!(licence(Some("See URL")), Licence::Unknown);
        assert_eq!(licence(None), Licence::Unknown);
    }

    #[test]
    fn a_voice_of_the_list_that_breaks_the_rule_is_not_offered() {
        let siwis = find("fr_FR-siwis-medium").unwrap();
        assert!(allowed(siwis));
        let model = |l: &str| VoiceInfo {
            license: l.into(),
            ..siwis.clone()
        };
        let dataset = |l: &str| VoiceInfo {
            dataset_license: Some(l.into()),
            ..siwis.clone()
        };
        assert!(allowed(&model("cc-by-4.0")) && allowed(&dataset("CC0")));
        // None, GPL (to confirm), NC-ND, or a company's name.
        for l in ["", "gpl-3.0", "cc-by-nc-nd-4.0", "SandBlock Studios"] {
            assert!(!allowed(&model(l)), "{l:?}");
        }
        for l in ["AGPLv3", "CC BY-NC 4.0", "blizzard2013/license.html"] {
            assert!(!allowed(&dataset(l)), "{l:?}");
        }
        // A character's or a person's, by its name, its id or its repository.
        for v in [
            VoiceInfo {
                name: "GLaDOS".into(),
                ..siwis.clone()
            },
            VoiceInfo {
                id: "fuze-french-fr-multi-high".into(),
                ..siwis.clone()
            },
            VoiceInfo {
                repo: "someone/piper-valorant".into(),
                ..siwis.clone()
            },
        ] {
            assert!(!allowed(&v), "{} {} {}", v.id, v.name, v.repo);
        }
    }

    #[test]
    fn the_list_kept_by_hand_is_whole_and_offered_as_it_is_written() {
        let raw: serde_json::Value = serde_json::from_str(include_str!("voices.json")).unwrap();
        let all: Vec<VoiceInfo> = serde_json::from_value(raw.clone()).unwrap();
        // No field forgotten or misspelt.
        assert_eq!(serde_json::to_value(&all).unwrap(), raw);
        // Every voice of it, and no other.
        assert_eq!(all, shipped());
        let mut ids = std::collections::HashSet::new();
        for v in &all {
            assert!(ids.insert(&v.id), "{} is there twice", v.id);
            assert!(v.speakers >= 1 && v.sample_rate > 0, "{}", v.id);
            // A card that only points elsewhere (« See URL ») is not a licence read.
            assert!(
                v.dataset_license.is_none()
                    || licence(v.dataset_license.as_deref()) != Licence::Unknown,
                "{}",
                v.id
            );
            // Credited when its licence, or its dataset's, asks for it.
            let asks = |l| matches!(licence(l), Licence::Permissive { attribution: true });
            assert_eq!(
                asks(Some(&v.license)) || asks(v.dataset_license.as_deref()),
                v.attribution.is_some(),
                "{}",
                v.id
            );
        }
    }

    #[test]
    fn the_shipped_list_holds_only_admitted_voices_with_their_checksums() {
        let list = shipped();
        assert!(list.iter().any(|v| v.lang == "fr") && list.iter().any(|v| v.lang == "en"));
        for lang in ["fr", "en"] {
            assert!(find(default_voice(lang)).is_some(), "{lang}");
        }
        for v in list {
            assert_eq!(v.onnx_sha256.len(), 64, "{}", v.id);
            assert_eq!(v.json_sha256.len(), 64, "{}", v.id);
            assert!(
                matches!(licence(Some(&v.license)), Licence::Permissive { .. }),
                "{}",
                v.id
            );
            let lower = v.id.to_lowercase();
            assert!(!NOT_OURS.iter().any(|n| lower.contains(n)), "{}", v.id);
        }
    }
}
