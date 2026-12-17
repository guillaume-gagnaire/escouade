//! Web Push of the phone's PWA (ESC-6): the encryption against RFC 8291's vectors, VAPID (RFC 8292), the known
//! services alone, the subscription bound to its device and erased at its revocation, a request decrypted as the
//! browser would.

use crate::integrations::secrets::{MemoryStore, SecretStore};
use crate::paths::DataDir;
use crate::remoteapi::devices::{push_entry, BrowserKey, Devices, Scope};
use crate::webpush::*;
use base64::Engine as _;
use p256::elliptic_curve::sec1::ToEncodedPoint;
use std::sync::Arc;

fn b64(text: &str) -> Vec<u8> {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(text)
        .unwrap()
}

fn enc(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

// RFC 8291, Section 5 and Appendix A.
const PLAIN: &str = "V2hlbiBJIGdyb3cgdXAsIEkgd2FudCB0byBiZSBhIHdhdGVybWVsb24";
const AS_PRIVATE: &str = "yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw";
const AS_PUBLIC: &str =
    "BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8";
const UA_PRIVATE: &str = "q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94";
const UA_PUBLIC: &str =
    "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4";
const SALT: &str = "DGv6ra1nlYgDCS1FRnbzlw";
const AUTH: &str = "BTBZMqHH6r4Tts7J_aSIgg";
const HEADER: &str = "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8";
const CIPHER: &str =
    "8pfeW0KbunFT06SuDKoJH9Ql87S1QUrdirN6GcG7sFz1y1sqLgVi1VhjVkHsUoEsbI_0LpXMuGvnzQ";

#[test]
fn the_encryption_gives_rfc_8291s_message() {
    let as_secret = p256::SecretKey::from_slice(&b64(AS_PRIVATE)).unwrap();
    assert_eq!(
        as_secret.public_key().to_encoded_point(false).as_bytes(),
        &b64(AS_PUBLIC)[..]
    );
    let ua: [u8; 65] = b64(UA_PUBLIC).try_into().unwrap();
    let auth: [u8; 16] = b64(AUTH).try_into().unwrap();
    let salt: [u8; 16] = b64(SALT).try_into().unwrap();
    let body = encrypt_with(&ua, &auth, &b64(PLAIN), &as_secret, &salt, 4096).unwrap();
    let mut want = b64(HEADER);
    assert_eq!(want.len(), 86);
    want.extend(b64(CIPHER));
    assert_eq!(enc(&body), enc(&want));
}

#[test]
fn a_notice_too_long_for_one_record_is_refused() {
    let ua: [u8; 65] = b64(UA_PUBLIC).try_into().unwrap();
    let auth: [u8; 16] = b64(AUTH).try_into().unwrap();
    let key = p256::SecretKey::from_slice(&b64(AS_PRIVATE)).unwrap();
    assert!(encrypt_with(&ua, &auth, &[b'a'; 4080], &key, &[0; 16], 4096).is_err());
    assert!(encrypt_with(&ua, &auth, &[b'a'; 4079], &key, &[0; 16], 4096).is_ok());
}

/// What the browser does with a body: its header read, the secret derived from its own private key, the record
/// opened (RFC 8291 § 3.4, RFC 8188).
fn decrypt(ua_private: &[u8], auth: &[u8], body: &[u8]) -> Vec<u8> {
    let salt = &body[..16];
    let rs = u32::from_be_bytes(body[16..20].try_into().unwrap());
    assert_eq!(rs, RECORD_SIZE);
    let idlen = body[20] as usize;
    assert_eq!(idlen, 65);
    let as_public = &body[21..21 + idlen];
    let record = &body[21 + idlen..];
    let ua_secret = p256::SecretKey::from_slice(ua_private).unwrap();
    let ua_public = ua_secret.public_key().to_encoded_point(false);
    let shared = p256::ecdh::diffie_hellman(
        ua_secret.to_nonzero_scalar(),
        p256::PublicKey::from_sec1_bytes(as_public)
            .unwrap()
            .as_affine(),
    );
    let hk = |salt: &[u8], ikm: &[u8], info: &[u8], len: usize| {
        let h = hkdf::Hkdf::<sha2::Sha256>::new(Some(salt), ikm);
        let mut out = vec![0u8; len];
        h.expand(info, &mut out).unwrap();
        out
    };
    let mut info = b"WebPush: info\0".to_vec();
    info.extend_from_slice(ua_public.as_bytes());
    info.extend_from_slice(as_public);
    let ikm = hk(auth, shared.raw_secret_bytes(), &info, 32);
    let cek = hk(salt, &ikm, b"Content-Encoding: aes128gcm\0", 16);
    let nonce = hk(salt, &ikm, b"Content-Encoding: nonce\0", 12);
    let key = ring::aead::LessSafeKey::new(
        ring::aead::UnboundKey::new(&ring::aead::AES_128_GCM, &cek).unwrap(),
    );
    let mut buf = record.to_vec();
    let plain = key
        .open_in_place(
            ring::aead::Nonce::try_assume_unique_for_key(&nonce).unwrap(),
            ring::aead::Aad::empty(),
            &mut buf,
        )
        .unwrap();
    assert_eq!(plain.last(), Some(&2), "the last record's delimiter");
    plain[..plain.len() - 1].to_vec()
}

#[test]
fn the_browser_opens_what_the_server_encrypts_with_rfc_8291s_keys() {
    let body = encrypt_with(
        &b64(UA_PUBLIC).try_into().unwrap(),
        &b64(AUTH).try_into().unwrap(),
        &b64(PLAIN),
        &p256::SecretKey::from_slice(&b64(AS_PRIVATE)).unwrap(),
        &b64(SALT).try_into().unwrap(),
        4096,
    )
    .unwrap();
    assert_eq!(decrypt(&b64(UA_PRIVATE), &b64(AUTH), &body), b64(PLAIN));
    assert_eq!(
        String::from_utf8(b64(PLAIN)).unwrap(),
        "When I grow up, I want to be a watermelon"
    );
}

#[test]
fn only_the_known_push_services_are_taken() {
    let ok = |s: &str| known_service(&reqwest::Url::parse(s).unwrap());
    assert!(ok("https://fcm.googleapis.com/fcm/send/abc:def"));
    assert!(ok(
        "https://updates.push.services.mozilla.com/wpush/v2/gAAAA"
    ));
    assert!(ok("https://web.push.apple.com/QGuQyavXutnMH9"));
    assert!(ok("https://FCM.googleapis.com:443/fcm/send/x"));
    // Never an address the page would choose: no other host, no lookalike, no IP, no port, no http, no user.
    for refused in [
        "http://fcm.googleapis.com/fcm/send/x",
        "https://fcm.googleapis.com:8443/fcm/send/x",
        "https://fcm.googleapis.com.evil.example/x",
        "https://evilfcm.googleapis.com/x",
        "https://evil.example/fcm.googleapis.com",
        "https://push.apple.com/x",
        "https://evilpush.apple.com/x",
        "https://127.0.0.1/x",
        "https://[::1]/x",
        "https://169.254.169.254/latest/meta-data",
        "https://localhost/x",
        "https://user:pw@fcm.googleapis.com/x",
        "https://user@web.push.apple.com/x",
        "file:///etc/passwd",
    ] {
        assert!(!ok(refused), "{refused} taken");
    }
    let long = format!("https://fcm.googleapis.com/{}", "a".repeat(MAX_ENDPOINT));
    assert!(!ok(&long));
}

fn subscription(endpoint: &str) -> Subscription {
    Subscription {
        endpoint: endpoint.into(),
        p256dh: UA_PUBLIC.into(),
        auth: AUTH.into(),
    }
}

#[test]
fn a_subscription_with_bad_keys_or_an_unknown_service_is_refused() {
    assert!(subscription("https://fcm.googleapis.com/fcm/send/x")
        .check()
        .is_ok());
    assert!(subscription("https://example.org/push").check().is_err());
    let mut bad = subscription("https://fcm.googleapis.com/fcm/send/x");
    bad.auth = enc(&[0; 15]);
    assert!(bad.check().is_err());
    let mut bad = subscription("https://fcm.googleapis.com/fcm/send/x");
    bad.p256dh = enc(&[4; 65]);
    assert!(bad.check().is_err(), "not a point of the curve");
}

#[test]
fn the_vapid_jwt_is_signed_by_the_key_it_names() {
    let vapid = Vapid::generate().unwrap();
    let endpoint = reqwest::Url::parse("https://fcm.googleapis.com/fcm/send/abc").unwrap();
    let auth = vapid.authorization(&endpoint, 1_000_000).unwrap();
    let rest = auth.strip_prefix("vapid t=").unwrap();
    let (jwt, k) = rest.split_once(", k=").unwrap();
    assert_eq!(k, vapid.public_key());
    assert_eq!(b64(k).len(), 65);
    let parts: Vec<&str> = jwt.split('.').collect();
    assert_eq!(parts.len(), 3);
    let header: serde_json::Value = serde_json::from_slice(&b64(parts[0])).unwrap();
    assert_eq!(header["alg"], "ES256");
    let claims: serde_json::Value = serde_json::from_slice(&b64(parts[1])).unwrap();
    assert_eq!(claims["aud"], "https://fcm.googleapis.com");
    assert_eq!(claims["exp"], 1_000_000 + 12 * 3600);
    assert_eq!(claims["sub"], SUBJECT);
    let key =
        ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_FIXED, b64(k));
    let signed = format!("{}.{}", parts[0], parts[1]);
    key.verify(signed.as_bytes(), &b64(parts[2])).unwrap();
    // Another key does not verify it.
    let other = Vapid::generate().unwrap();
    let wrong = ring::signature::UnparsedPublicKey::new(
        &ring::signature::ECDSA_P256_SHA256_FIXED,
        b64(&other.public_key()),
    );
    assert!(wrong.verify(signed.as_bytes(), &b64(parts[2])).is_err());
}

#[test]
fn the_vapid_key_is_made_once_kept_and_never_debugged() {
    let store = MemoryStore::default();
    let first = Vapid::ensure(&store).unwrap();
    let kept = store.entry(VAPID_ENTRY).unwrap();
    let again = Vapid::ensure(&store).unwrap();
    assert_eq!(first.public_key(), again.public_key());
    let shown = format!("{first:?}");
    assert!(shown.contains(&first.public_key()));
    assert!(!shown.contains(&kept), "the private key in a Debug");
}

fn devices(dir: &std::path::Path, store: Arc<dyn SecretStore>) -> Devices {
    Devices::load(&DataDir::new(dir.join("data")), store)
}

fn browser(devices: &Devices, name: &str) -> String {
    devices
        .add_browser(
            name,
            None,
            BrowserKey {
                public_key: "MFkw".into(),
                name: "Chrome".into(),
                origin: "https://escouade.example.org".into(),
            },
            Scope::Phone,
        )
        .unwrap()
        .id
}

#[test]
fn the_subscription_is_the_devices_and_goes_with_its_revocation() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("data")).unwrap();
    let store = Arc::new(MemoryStore::default());
    let devices = devices(dir.path(), store.clone());
    let phone = browser(&devices, "Téléphone");
    let other = browser(&devices, "Tablette");
    // A device of a token has no browser's subscription.
    let (token_device, _) = devices.add("Poste").unwrap();
    // What the alert's path reads (the devices' file alone): the browsers' devices, not the device of a token.
    let mut browsers =
        crate::remoteapi::devices::browser_ids(&DataDir::new(dir.path().join("data")));
    browsers.sort();
    let mut want = vec![phone.clone(), other.clone()];
    want.sort();
    assert_eq!(browsers, want);
    assert!(subscribe(
        &devices,
        &*store,
        &token_device.id,
        subscription("https://fcm.googleapis.com/fcm/send/t")
    )
    .is_err());
    // An unknown service refused, nothing kept.
    assert!(subscribe(
        &devices,
        &*store,
        &phone,
        subscription("https://attacker.example/push")
    )
    .is_err());
    assert!(subscription_of(&*store, &phone).is_none());

    subscribe(
        &devices,
        &*store,
        &phone,
        subscription("https://fcm.googleapis.com/fcm/send/a"),
    )
    .unwrap();
    subscribe(
        &devices,
        &*store,
        &other,
        subscription("https://web.push.apple.com/b"),
    )
    .unwrap();
    // One per device: the new one in place of the old.
    subscribe(
        &devices,
        &*store,
        &phone,
        subscription("https://fcm.googleapis.com/fcm/send/c"),
    )
    .unwrap();
    assert_eq!(
        subscription_of(&*store, &phone).unwrap().endpoint,
        "https://fcm.googleapis.com/fcm/send/c"
    );
    // One device per subscription: the same browser's endpoint taken by another device leaves the first.
    subscribe(
        &devices,
        &*store,
        &other,
        subscription("https://fcm.googleapis.com/fcm/send/c"),
    )
    .unwrap();
    assert!(subscription_of(&*store, &phone).is_none());
    subscribe(
        &devices,
        &*store,
        &phone,
        subscription("https://fcm.googleapis.com/fcm/send/a"),
    )
    .unwrap();

    // Revoked: its subscription erased, the other's kept.
    assert!(devices.revoke(&phone).unwrap());
    assert!(store.entry(&push_entry(&phone)).is_none());
    assert!(subscription_of(&*store, &phone).is_none());
    assert!(subscription_of(&*store, &other).is_some());
    // Unsubscribed by its device.
    assert!(unsubscribe(&*store, &other).unwrap());
    assert!(!unsubscribe(&*store, &other).unwrap());
}

#[test]
fn the_notice_says_what_waits_never_its_text() {
    use crate::agent::NotifyKind;
    use crate::model::UiEvent;
    let focus = UiEvent::Focus {
        project_id: "p1".into(),
        agent_id: Some("a1".into()),
    };
    let n = notice_of(
        NotifyKind::Question,
        "Escouade · tests-e2e",
        &focus,
        false,
        crate::i18n::Lang::Fr,
    )
    .unwrap();
    assert_eq!(n.title, "Un agent attend ta réponse");
    assert_eq!(n.body, "Escouade · tests-e2e");
    assert_eq!(
        n.target,
        Some(Target::Agent {
            project_id: "p1".into(),
            agent_id: "a1".into()
        })
    );
    let json = serde_json::to_value(&n).unwrap();
    assert_eq!(json["target"]["open"], "agent");
    assert_eq!(json["target"]["agentId"], "a1");
    // Contentless: nothing but « Un agent attend ».
    let n = notice_of(
        NotifyKind::Question,
        "Escouade · tests-e2e",
        &focus,
        true,
        crate::i18n::Lang::Fr,
    )
    .unwrap();
    assert_eq!((n.title.as_str(), n.body.as_str()), ("Un agent attend", ""));
    // A ticket opens its board; a code host's news stays the computer's.
    let board = UiEvent::FocusBoard {
        project_id: "p1".into(),
    };
    let n = notice_of(
        NotifyKind::Ticket,
        "Escouade",
        &board,
        false,
        crate::i18n::Lang::En,
    )
    .unwrap();
    assert_eq!(
        n.target,
        Some(Target::Board {
            project_id: "p1".into()
        })
    );
    assert!(notice_of(
        NotifyKind::PrMerged,
        "x",
        &board,
        false,
        crate::i18n::Lang::Fr
    )
    .is_none());
}

/// MT-6, M7-C: the phone's notification of a request to enter a team says the team, opens its line of « À toi », and
/// its only gesture is « Refuser ».
#[test]
fn the_notice_of_a_request_to_enter_offers_to_refuse_alone() {
    use crate::i18n::Lang;
    let key = "teamadmission:aa:bb".to_string();
    let n = entry_notice("Acme", Some(key.clone()), false, Lang::Fr);
    assert_eq!(
        (n.kind.as_str(), n.title.as_str(), n.body.as_str()),
        ("entry", "Une demande d’entrée attend", "Acme")
    );
    let json = serde_json::to_value(&n).unwrap();
    assert_eq!(json["target"]["open"], "inbox");
    assert_eq!(json["target"]["key"], key);
    assert_eq!(json["refuse"], "Refuser");
    let gestures = json
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    assert!(!gestures
        .iter()
        .any(|k| k.contains("admit") || k.contains("accept")));
    // Several at once: the box, no gesture on one of them.
    let n = entry_notice("Acme", None, false, Lang::En);
    assert_eq!(n.target, Some(Target::Inbox { key: None }));
    assert_eq!(n.refuse, None);
    // Contentless: not even the team.
    let n = entry_notice("Acme", Some(key), true, Lang::Fr);
    assert_eq!(
        (n.title.as_str(), n.body.as_str()),
        ("Une demande attend", "")
    );
}

#[test]
fn the_request_goes_to_its_service_encrypted_and_signed() {
    let ua_secret = p256::SecretKey::from_slice(&b64(UA_PRIVATE)).unwrap();
    let to = subscription("https://updates.push.services.mozilla.com/wpush/v2/x")
        .check()
        .unwrap();
    let vapid = Vapid::generate().unwrap();
    let notice = Notice {
        v: 1,
        kind: "question".into(),
        title: "Un agent attend ta réponse".into(),
        body: "Escouade · tests-e2e".into(),
        target: None,
        refuse: None,
        at: 1,
    };
    let client = client().unwrap();
    let req = request(&client, &vapid, &to, &notice, 1_000).unwrap();
    assert_eq!(req.method(), reqwest::Method::POST);
    assert_eq!(
        req.url().as_str(),
        "https://updates.push.services.mozilla.com/wpush/v2/x"
    );
    let h = req.headers();
    assert_eq!(h["content-encoding"], "aes128gcm");
    assert_eq!(h["urgency"], "high");
    assert_eq!(h["ttl"], TTL_SECONDS.to_string().as_str());
    assert!(h["authorization"].to_str().unwrap().starts_with("vapid t="));
    let body = req.body().unwrap().as_bytes().unwrap();
    // The push service sees no word of it.
    assert!(!String::from_utf8_lossy(body).contains("agent"));
    let plain = decrypt(&ua_secret.to_bytes(), &b64(AUTH), body);
    let got: Notice = serde_json::from_slice(&plain).unwrap();
    assert_eq!(got, notice);
    // Two sendings never share their ephemeral key nor their salt.
    let again = request(&client, &vapid, &to, &notice, 1_000).unwrap();
    assert_ne!(
        &again.body().unwrap().as_bytes().unwrap()[..86],
        &body[..86]
    );
}

#[tokio::test]
async fn nothing_is_sent_without_a_subscription_and_an_unknown_kept_one_is_erased() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("data")).unwrap();
    let store = Arc::new(MemoryStore::default());
    let devices = devices(dir.path(), store.clone());
    let phone = browser(&devices, "Téléphone");
    let notice = Notice {
        v: 1,
        kind: "done".into(),
        title: "t".into(),
        body: String::new(),
        target: None,
        refuse: None,
        at: 1,
    };
    assert!(send_all(&devices, &*store, &notice).await.is_empty());
    assert!(
        store.entry(VAPID_ENTRY).is_none(),
        "no key made for nothing"
    );
    // A subscription to an address that is no known service (written by hand, or kept before the list changed): never
    // sent to, erased.
    store
        .set(
            &push_entry(&phone),
            r#"{"kind":"web","endpoint":"http://127.0.0.1:9/x","p256dh":"BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4","auth":"BTBZMqHH6r4Tts7J_aSIgg","at":1}"#,
        )
        .unwrap();
    let sent = send_all(&devices, &*store, &notice).await;
    assert_eq!(sent, vec![(phone.clone(), Sent::Gone)]);
    assert!(store.entry(&push_entry(&phone)).is_none());
}
