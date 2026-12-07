//! Grok Build's accounts as the core keeps them (GB-4): its key's form and its texts in French and in English, what its
//! processes get, and whether it is signed in.

use super::*;
use crate::i18n::Lang;
use crate::model::{Account, EngineId};

fn account(id: &str, dir: &str, api_key: bool) -> Account {
    Account {
        id: id.into(),
        name: "Pro".into(),
        engine: EngineId::new(ID),
        config_dir: dir.into(),
        api_key,
        active: true,
        ..Default::default()
    }
}

#[test]
fn an_xai_key_starts_with_xai_and_its_texts_say_so_in_french_and_in_english() {
    assert!(key_fits("xai-0123456789abcdef"));
    assert!(!key_fits("xai-"));
    assert!(!key_fits("sk-ant-0123456789abcdef"));
    assert!(!key_fits("XAI-0123456789abcdef"));
    let fr = key_malformed_in(Lang::Fr);
    assert_eq!(
        fr,
        "Ce n’est pas une clé d’API xAI : elle commence par « xai- ». Copie-la entière depuis console.x.ai, API Keys."
    );
    let en = key_malformed_in(Lang::En);
    assert_eq!(
        en,
        "That isn’t an xAI API key: it starts with “xai-”. Copy it whole from console.x.ai, API Keys."
    );
    let fr = key_missing_in(Lang::Fr, "Pro");
    assert!(
        fr.starts_with("Le compte Grok Build « Pro » n’a pas de clé d’API xAI"),
        "{fr}"
    );
    assert!(
        fr.contains("« Changer la clé… »") && fr.contains("console.x.ai"),
        "{fr}"
    );
    let en = key_missing_in(Lang::En, "Pro");
    assert!(
        en.starts_with("The Grok Build account “Pro” has no xAI API key"),
        "{en}"
    );
    assert!(
        en.contains("“Change the key…”") && en.contains("xai-…"),
        "{en}"
    );
}

#[test]
fn a_folder_account_is_signed_in_by_its_folder_and_the_apps_key_never_takes_its_place() {
    let dir = crate::paths::test_dir("grok-accounts").join("pro");
    std::fs::create_dir_all(&dir).unwrap();
    let a = account("grok-pro", &dir.to_string_lossy(), false);
    let settings = Settings::default();
    // Not signed in yet: its agent does not start, and says why.
    let refused = sign_in_ready(&a).unwrap().unwrap_err().to_string();
    assert!(
        refused.contains("n’est pas connecté") && refused.contains("« Se connecter… »"),
        "{refused}"
    );
    assert!(!account_status(&a, &settings).connected);
    // `grok login` in its folder: signed in, the file looked for and never read.
    std::fs::write(sign_in_file(&dir), "not read").unwrap();
    assert!(sign_in_ready(&a).unwrap().is_ok());
    let status = account_status(&a, &settings);
    assert!(status.connected && status.email.is_none() && status.stamp.is_some());
    assert_eq!(status.dir, dir.to_string_lossy());
    // The key of the app's is emptied for it; nothing else is given.
    assert_eq!(
        account_env(&a, &|v| v == KEY_VAR),
        [(KEY_VAR.to_string(), String::new())]
    );
    assert!(account_env(&a, &|_| false).is_empty());
}

#[test]
fn a_key_account_goes_by_its_key_from_the_keychain_never_by_a_sign_in() {
    let dir = crate::paths::test_dir("grok-key-account").join("cle");
    std::fs::create_dir_all(&dir).unwrap();
    let a = account("grok-cle", &dir.to_string_lossy(), true);
    let settings = Settings::default();
    crate::accounts::remember_key(&a, None);
    // No key yet: none given, the app's emptied.
    assert_eq!(
        account_env(&a, &|_| true),
        [(KEY_VAR.to_string(), String::new())]
    );
    assert!(!account_status(&a, &settings).connected);
    assert!(sign_in_ready(&a).is_none(), "its key, not a sign-in");
    crate::accounts::remember_key(&a, Some("xai-0123456789abcdefWXYZ"));
    assert_eq!(
        account_env(&a, &|_| true),
        [(KEY_VAR.to_string(), "xai-0123456789abcdefWXYZ".to_string())]
    );
    let status = account_status(&a, &settings);
    assert!(status.connected);
    assert!(status.email.as_deref().unwrap().ends_with("…WXYZ"));
    crate::accounts::remember_key(&a, None);
}

#[test]
fn the_machines_account_keeps_what_the_machine_has() {
    let a = account("principal-grok", "", false);
    assert!(account_env(&a, &|_| true).is_empty());
    assert!(sign_in_ready(&a).is_none());
}

#[test]
fn its_quota_is_asked_of_an_account_signed_in_in_its_folder_or_given_its_key_alone() {
    let dir = std::env::temp_dir().join(format!("esc93-grok-quota-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let key = |v: &str| vec![(KEY_VAR.to_string(), v.to_string())];
    // Signed in nowhere: not asked.
    assert!(!signed_in_for_quota(&dir, &[]));
    assert!(!signed_in_for_quota(&dir, &key("")));
    // Its key.
    assert!(signed_in_for_quota(&dir, &key("xai-0123456789abcdef")));
    // Its sign-in in its folder (`grok login`).
    std::fs::write(sign_in_file(&dir), "{}").unwrap();
    assert!(signed_in_for_quota(&dir, &[]));
    assert!(signed_in_for_quota(&dir, &key("")));
    let _ = std::fs::remove_dir_all(&dir);
}
