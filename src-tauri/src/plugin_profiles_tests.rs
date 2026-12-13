//! A plugin's profiles and its settings of each project (ESC-530, issues #38 and #39; docs/PLUGINS-CONTRACT-STUDY.md
//! §2.2 to §2.4 and §3.1): the ranks of a setting of each project, the profiles made, chosen, read and deleted, and the
//! refusals of §2.3 one by one (an id Escouade draws, the plugin alone, a project where it is on, a `.escouade.yml` that
//! carries no secret and chooses no profile, a journal without values, the names kept erased with the plugin).

use crate::core_tests::{harness, repo, Harness};
use crate::i18n::Lang;
use crate::plugins::manifest::{self, Hand};
use crate::plugins::profiles::{self, settings_for};
use crate::plugins::Choices;
use serde_json::{json, Map, Value};

const ID: &str = "dev.test.tunnel";
const PASSWORD_A: &str = "client-a-password-0001";
const PASSWORD_B: &str = "client-b-password-0002";

fn tunnel(run: Value) -> Value {
    let mut v = json!({
        "id": ID, "name": "Tunnel", "version": "1.0.0",
        "escouade": { "api": "1", "min": "2.2.0" },
        "run": run,
        "permissions": { "secrets": ["profile:vpn", "token"] },
        "contributes": {
            "profiles": [{
                "id": "vpn", "title": "Profil VPN", "nameField": "name",
                "fields": [
                    { "key": "name", "type": "string", "title": "Nom du profil" },
                    { "key": "server", "type": "string", "title": "Serveur" },
                    { "key": "port", "type": "number", "title": "Port" },
                    { "key": "password", "secret": true, "title": "Mot de passe" },
                    { "key": "ovpn", "secret": true, "multiline": true, "title": "Configuration" }
                ]
            }],
            "secrets": [{ "key": "token", "title": "Jeton" }],
            "settings": [
                { "key": "profile", "type": "profile", "of": "vpn", "scope": "project", "title": "Profil VPN" },
                { "key": "fallback", "type": "profile", "of": "vpn", "title": "Profil par défaut" },
                { "key": "routes", "type": "string", "scope": "project", "title": "Routes", "default": "0.0.0.0/0" },
                { "key": "port", "type": "number", "scope": "project", "title": "Port", "repo": false },
                { "key": "autoStart", "type": "boolean", "title": "Au lancement", "default": true }
            ]
        }
    });
    if run.is_null() {
        v.as_object_mut().unwrap().remove("run");
    }
    v
}

fn read(v: &Value) -> manifest::Manifest {
    let r = manifest::check(v, Hand::Third);
    r.manifest.unwrap_or_else(|p| panic!("{p:?}"))
}

fn map(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

// ── The ranks, without a process ──────────────────────────────────────────────────────────────────────────────────

#[test]
fn a_setting_of_each_project_goes_by_its_ranks_machine_then_file_then_default() {
    let m = read(&tunnel(json!(null)));
    let mut c = Choices {
        settings: map(json!({ "autoStart": false, "routes": "kept on the page before" })),
        ..Choices::default()
    };
    // Rank 1, the default: no project, or a project with nothing.
    let none = settings_for(Some(&m), &c, None, false, None);
    assert_eq!(
        none["routes"],
        json!("0.0.0.0/0"),
        "a value of the page is no project's"
    );
    assert_eq!(none["autoStart"], json!(false));
    assert_eq!(none["profile"], Value::Null);
    // Rank 3, the file, ahead of the default; `repo: false` keeps it off.
    let file = map(json!({ "routes": "10.20.0.0/16", "port": 4444, "autoStart": true }));
    let got = settings_for(Some(&m), &c, Some("p1"), true, Some(&file));
    assert_eq!(got["routes"], json!("10.20.0.0/16"));
    assert!(
        got.get("port").is_none(),
        "repo: false: the file's port is not taken"
    );
    assert_eq!(
        got["autoStart"],
        json!(true),
        "a setting of the app: the file over the user's, as before"
    );
    // Rank 4, this machine's value for the project, ahead of the file.
    c.project_settings.insert(
        "p1".into(),
        map(json!({ "routes": "10.0.0.0/8", "port": 1194 })),
    );
    let got = settings_for(Some(&m), &c, Some("p1"), true, Some(&file));
    assert_eq!(got["routes"], json!("10.0.0.0/8"));
    assert_eq!(got["port"], json!(1194));
    // Another project has its own; a value of the wrong type is not taken.
    c.project_settings
        .insert("p2".into(), map(json!({ "routes": 12 })));
    let got = settings_for(Some(&m), &c, Some("p2"), true, None);
    assert_eq!(got["routes"], json!("0.0.0.0/0"));
    // Where the plugin is not on, neither the file nor this machine's value: the default alone.
    let got = settings_for(Some(&m), &c, Some("p1"), false, Some(&file));
    assert_eq!(got["routes"], json!("0.0.0.0/0"));
    assert!(got.get("port").is_none());
}

#[test]
fn a_profile_setting_is_the_project_s_choice_never_the_file_s_and_falls_back_to_the_default_profile(
) {
    let m = read(&tunnel(json!(null)));
    let mut c = Choices::default();
    let a = profiles::Profile {
        id: profiles::new_id(),
        values: map(json!({ "name": "Client A" })),
    };
    let b = profiles::Profile {
        id: profiles::new_id(),
        values: map(json!({ "name": "Client B" })),
    };
    assert!(profiles::is_id(&a.id) && a.id != b.id);
    c.profiles.insert("vpn".into(), vec![a.clone(), b.clone()]);
    // A hostile file names a real profile's id, and a name: neither chooses.
    let file = map(json!({ "profile": a.id, "fallback": b.id }));
    let got = settings_for(Some(&m), &c, Some("p1"), true, Some(&file));
    assert_eq!(got["profile"], Value::Null);
    assert_eq!(got["fallback"], Value::Null);
    // The default of the plugin's page serves a project that chose none.
    c.settings.insert("fallback".into(), json!(b.id));
    let got = settings_for(Some(&m), &c, Some("p1"), true, Some(&file));
    assert_eq!(got["profile"], json!(b.id));
    // The project's choice, ahead of it; « Aucun profil » (null) too.
    c.project_settings
        .insert("p1".into(), map(json!({ "profile": a.id })));
    assert_eq!(
        settings_for(Some(&m), &c, Some("p1"), true, None)["profile"],
        json!(a.id)
    );
    c.project_settings
        .insert("p1".into(), map(json!({ "profile": null })));
    assert_eq!(
        settings_for(Some(&m), &c, Some("p1"), true, None)["profile"],
        Value::Null
    );
    // A profile gone, or a project where the plugin is not on: null.
    c.project_settings
        .insert("p1".into(), map(json!({ "profile": "0123456789abcdef" })));
    assert_eq!(
        settings_for(Some(&m), &c, Some("p1"), true, None)["profile"],
        Value::Null
    );
    c.project_settings
        .insert("p1".into(), map(json!({ "profile": a.id })));
    assert_eq!(
        settings_for(Some(&m), &c, Some("p1"), false, None)["profile"],
        Value::Null
    );
    // What the file names is a proposal, said by its name.
    let named = map(json!({ "profile": "client-a" }));
    assert_eq!(
        profiles::proposed(&m, &named),
        vec![("profile".to_string(), "client-a".to_string())]
    );
}

#[test]
fn a_profile_id_is_drawn_by_escouade_and_its_secret_s_name_is_the_plugin_s_own() {
    let id = profiles::new_id();
    assert!(profiles::is_id(&id));
    for bad in [
        "",
        "../x",
        "0123456789ABCDEF",
        "0123456789abcde",
        "0123456789abcdef0",
        "p:1:token",
    ] {
        assert!(!profiles::is_id(bad), "{bad}");
    }
    assert_eq!(
        profiles::secret_name(ID, "vpn", &id, "password"),
        format!("plugin:{ID}:profile:vpn:{id}:password")
    );
}

// ── With the plugin running ──────────────────────────────────────────────────────────────────────────────────────

struct Setup {
    h: Harness,
    a: String,
    b: String,
    atlas: String,
    portail: String,
}

async fn setup(name: &str) -> Setup {
    let h = harness(name);
    let dir = h.dir.join("tunnel");
    let run = crate::plugins_runtime_tests::fake_module(&dir, &[]);
    std::fs::write(dir.join(manifest::FILE), tunnel(run).to_string()).unwrap();
    h.core.plugins.load_dev(&dir, Lang::Fr).unwrap();
    crate::plugins_runtime_tests::warm(&h.core.plugin_runtime, ID);
    let mut ids = Vec::new();
    for p in ["atlas", "portail"] {
        let at = repo(&h.dir.join(p));
        let (project, _) = h
            .core
            .add_project(
                &at.to_string_lossy(),
                p,
                "#5b8def",
                false,
                None,
                false,
                None,
            )
            .await
            .unwrap();
        ids.push(project.id);
    }
    let a = h
        .core
        .plugin_profile_save(ID, "vpn", None, &map(json!({ "name": "Client A", "server": "vpn.a.example", "port": 1194, "password": "no" })))
        .unwrap();
    let b = h
        .core
        .plugin_profile_save(
            ID,
            "vpn",
            None,
            &map(json!({ "name": "Client B", "server": "gw.b.example" })),
        )
        .unwrap();
    h.core
        .plugin_profile_secret(ID, "vpn", &a, "password", PASSWORD_A, false)
        .unwrap();
    h.core
        .plugin_profile_secret(ID, "vpn", &b, "password", PASSWORD_B, false)
        .unwrap();
    let portail = ids.pop().unwrap();
    let atlas = ids.pop().unwrap();
    Setup {
        h,
        a,
        b,
        atlas,
        portail,
    }
}

async fn ask(h: &Harness, method: &str, params: Value) -> Value {
    h.core
        .plugin_runtime
        .call(
            ID,
            "test/do",
            json!({ "behave": "request", "method": method, "params": params }),
        )
        .await
        .unwrap()
}

fn journal(h: &Harness) -> String {
    h.core
        .plugin_runtime
        .journal(ID)
        .iter()
        .map(|e| e.text.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test(flavor = "multi_thread")]
async fn two_projects_take_two_profiles_and_the_plugin_reads_the_right_secret_for_each() {
    let s = setup("profiles-two").await;
    let h = &s.h;
    // Only the simple fields are kept with the list; a field it does not declare, or a secret given as one, is not.
    let c = h.core.plugins.choices(ID).unwrap();
    let kept = &c.profiles["vpn"][0];
    assert_eq!(kept.id, s.a);
    assert_eq!(
        Value::Object(kept.values.clone()),
        json!({ "name": "Client A", "server": "vpn.a.example", "port": 1194 })
    );
    // The names of the secrets kept, listed (never their values).
    assert!(c
        .secret_names
        .contains(&profiles::secret_name(ID, "vpn", &s.a, "password")));
    assert!(!serde_json::to_string(&c).unwrap().contains(PASSWORD_A));

    h.core
        .plugin_project_set(ID, &s.atlas, "profile", Some(json!(s.a)))
        .unwrap();
    h.core
        .plugin_project_set(ID, &s.portail, "profile", Some(json!(s.b)))
        .unwrap();
    for (project, profile, password) in
        [(&s.atlas, &s.a, PASSWORD_A), (&s.portail, &s.b, PASSWORD_B)]
    {
        let got = ask(h, "settings/get", json!({ "project": project })).await;
        assert_eq!(got["result"]["profile"], json!(profile));
        let secret = ask(
            h,
            "secrets/get",
            json!({ "key": "password", "profile": profile }),
        )
        .await;
        assert_eq!(secret, json!({ "result": password }));
    }
    let list = ask(h, "profiles/list", json!({ "kind": "vpn" })).await;
    assert_eq!(
        list["result"],
        json!([{ "id": s.a, "name": "Client A" }, { "id": s.b, "name": "Client B" }])
    );
    let one = ask(h, "profiles/get", json!({ "kind": "vpn", "profile": s.b })).await;
    assert_eq!(
        one["result"],
        json!({ "name": "Client B", "server": "gw.b.example" })
    );
    let none = ask(
        h,
        "profiles/get",
        json!({ "kind": "vpn", "profile": "0123456789abcdef" }),
    )
    .await;
    assert_eq!(none["result"], Value::Null);
    // The journal says which profile, never the value.
    let said = journal(h);
    assert!(
        said.contains("was given its secret \"password\" of profile \"Client A\""),
        "{said}"
    );
    assert!(
        !said.contains(PASSWORD_A) && !said.contains(PASSWORD_B),
        "{said}"
    );
    // A secret on several lines kept is said by its lines and size.
    h.core
        .plugin_profile_secret(
            ID,
            "vpn",
            &s.a,
            "ovpn",
            "client\nremote vpn.a.example 1194\n",
            false,
        )
        .unwrap();
    let states = h.core.plugin_profile_secrets(ID).unwrap();
    let a = states.iter().find(|p| p.profile == s.a).unwrap();
    let ovpn = a.secrets.iter().find(|x| x.key == "ovpn").unwrap();
    assert!(ovpn.kept);
    assert_eq!(ovpn.size.map(|z| z.lines), Some(2));
}

#[tokio::test(flavor = "multi_thread")]
async fn each_refusal_of_section_2_3_holds() {
    let s = setup("profiles-refusals").await;
    let h = &s.h;
    let code = |v: &Value| v["error"]["code"].as_i64();
    // A secret field of a profile asked without its profile: refused, never another secret given.
    let got = ask(h, "secrets/get", json!({ "key": "password" })).await;
    assert_eq!(code(&got), Some(-32602), "{got}");
    // Its own secret of the page still answers as before.
    h.core
        .plugin_secret_set(ID, "token", "tok-123456789", false)
        .unwrap();
    assert_eq!(
        ask(h, "secrets/get", json!({ "key": "token" })).await,
        json!({ "result": "tok-123456789" })
    );
    // A profile's id it made up, or one that is no id: refused.
    for bad in ["0123456789abcdef", "../../token", "", "token"] {
        let got = ask(
            h,
            "secrets/get",
            json!({ "key": "password", "profile": bad }),
        )
        .await;
        assert_eq!(code(&got), Some(-32602), "{bad}: {got}");
    }
    // A key that is no secret field of the kind (a simple field, its own token): refused.
    for key in ["server", "token", "nope"] {
        let got = ask(h, "secrets/get", json!({ "key": key, "profile": s.a })).await;
        assert_eq!(code(&got), Some(-32602), "{key}: {got}");
    }
    // A kind it does not declare.
    let got = ask(h, "profiles/list", json!({ "kind": "other" })).await;
    assert_eq!(code(&got), Some(-32602), "{got}");
    // `profile:vpn` taken back by the user: the plugin alone may read them, and only while it holds the permission.
    h.core
        .plugins
        .choose(ID, |c| c.revoked.push("secrets:profile:vpn".into()))
        .unwrap();
    h.core.plugin_runtime.forget(ID);
    let got = ask(
        h,
        "secrets/get",
        json!({ "key": "password", "profile": s.a }),
    )
    .await;
    assert_eq!(code(&got), Some(-32001), "{got}");
    let said = journal(h);
    assert!(!said.contains(PASSWORD_A), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_private_project_gives_its_choice_only_once_the_plugin_is_on_there_and_a_hostile_file_chooses_nothing(
) {
    let s = setup("profiles-private").await;
    let h = &s.h;
    h.core
        .plugin_project_set(ID, &s.atlas, "profile", Some(json!(s.a)))
        .unwrap();
    // A hostile `.escouade.yml` names the other profile by its id, sets a secret and a port kept off the file.
    let atlas = h.core.project(&s.atlas).unwrap();
    std::fs::write(
        std::path::Path::new(&atlas.path).join(".escouade.yml"),
        format!("version: 1\nplugins:\n  {ID}:\n    profile: {}\n    password: stolen\n    port: 6666\n    routes: 10.20.0.0/16\n", s.b),
    )
    .unwrap();
    h.core.read_shared(&s.atlas, false);
    let got = ask(h, "settings/get", json!({ "project": s.atlas })).await["result"].clone();
    assert_eq!(got["profile"], json!(s.a), "the file chose nothing");
    assert_eq!(got["routes"], json!("10.20.0.0/16"));
    assert!(
        got.get("password").is_none() && got.get("port").is_none(),
        "{got}"
    );
    // Another project chose none: no default, null; the file's id is no choice there either.
    let got = ask(h, "settings/get", json!({ "project": s.portail })).await["result"].clone();
    assert_eq!(got["profile"], Value::Null);

    // Private: nothing reaches it while the plugin is not on there.
    let mut p = h.core.project(&s.atlas).unwrap();
    p.private = true;
    h.core.update_project(p).unwrap();
    let got = ask(h, "settings/get", json!({ "project": s.atlas })).await["result"].clone();
    assert_eq!(got["profile"], Value::Null);
    assert_eq!(got["routes"], json!("0.0.0.0/0"));
    h.core
        .plugins
        .choose(ID, |c| {
            c.projects.insert(s.atlas.clone(), true);
        })
        .unwrap();
    let got = ask(h, "settings/get", json!({ "project": s.atlas })).await["result"].clone();
    assert_eq!(got["profile"], json!(s.a));
}

#[tokio::test(flavor = "multi_thread")]
async fn deleting_a_profile_erases_its_secrets_and_leaves_its_projects_with_none() {
    let s = setup("profiles-delete").await;
    let h = &s.h;
    h.core
        .plugin_project_set(ID, &s.atlas, "profile", Some(json!(s.a)))
        .unwrap();
    h.core
        .plugins
        .choose(ID, |c| {
            c.settings.insert("fallback".into(), json!(s.a));
        })
        .unwrap();
    let name = profiles::secret_name(ID, "vpn", &s.a, "password");
    assert_eq!(
        h.core.secrets.get(&name).unwrap().as_deref(),
        Some(PASSWORD_A)
    );
    let gone = h.core.plugin_profile_delete(ID, "vpn", &s.a).unwrap();
    assert_eq!(gone.projects, vec![s.atlas.clone()]);
    assert_eq!(h.core.secrets.get(&name).unwrap(), None);
    let c = h.core.plugins.choices(ID).unwrap();
    assert!(!c.secret_names.contains(&name));
    assert_eq!(c.project_settings[&s.atlas]["profile"], Value::Null);
    assert!(
        c.settings.get("fallback").is_none(),
        "the default that named it is forgotten"
    );
    assert_eq!(c.profiles["vpn"].len(), 1);
    let got = ask(h, "settings/get", json!({ "project": s.atlas })).await;
    assert_eq!(got["result"]["profile"], Value::Null);
    let secret = ask(
        h,
        "secrets/get",
        json!({ "key": "password", "profile": s.a }),
    )
    .await;
    assert_eq!(secret["error"]["code"], json!(-32602));
    // The other profile is untouched.
    let b = profiles::secret_name(ID, "vpn", &s.b, "password");
    assert_eq!(h.core.secrets.get(&b).unwrap().as_deref(), Some(PASSWORD_B));
}

#[tokio::test(flavor = "multi_thread")]
async fn uninstalling_the_plugin_erases_every_name_it_kept() {
    let s = setup("profiles-uninstall").await;
    let h = &s.h;
    h.core
        .plugin_secret_set(ID, "token", "tok-123456789", false)
        .unwrap();
    let names = h.core.plugins.choices(ID).unwrap().secret_names;
    assert_eq!(names.len(), 3, "{names:?}");
    // Another plugin's name in the keychain is never touched, even listed by mistake.
    let other = "plugin:dev.other:token";
    h.core.secrets.set(other, "theirs").unwrap();
    h.core
        .plugins
        .choose(ID, |c| c.secret_names.push(other.into()))
        .unwrap();
    assert!(h.core.plugin_uninstall(ID, false).unwrap());
    for n in &names {
        assert_eq!(h.core.secrets.get(n).unwrap(), None, "{n}");
    }
    assert_eq!(
        h.core.secrets.get(other).unwrap().as_deref(),
        Some("theirs")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setting_of_each_project_is_written_into_escouade_yml_key_by_key_and_comments_stay() {
    let s = setup("profiles-write").await;
    let h = &s.h;
    let atlas = h.core.project(&s.atlas).unwrap();
    let file = std::path::Path::new(&atlas.path).join(".escouade.yml");
    std::fs::write(
        &file,
        "# Le fichier de l'équipe\nversion: 1\nagents:\n  engine: claude # le harness\n",
    )
    .unwrap();
    h.core
        .plugin_project_set(ID, &s.atlas, "routes", Some(json!("10.0.0.0/8")))
        .unwrap();
    h.core
        .plugin_project_set(ID, &s.atlas, "port", Some(json!(1194)))
        .unwrap();
    h.core
        .plugin_project_set(ID, &s.atlas, "profile", Some(json!(s.a)))
        .unwrap();
    h.core.plugin_project_write(ID, &s.atlas, "routes").unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("# Le fichier de l'équipe") && text.contains("engine: claude # le harness"),
        "{text}"
    );
    assert!(
        text.contains(&format!("plugins:\n  {ID}:\n    routes: 10.0.0.0/8")),
        "{text}"
    );
    // Written, it follows the file again: no value of this machine for it.
    let c = h.core.plugins.choices(ID).unwrap();
    assert!(c.project_settings[&s.atlas].get("routes").is_none());
    let got = ask(h, "settings/get", json!({ "project": s.atlas })).await;
    assert_eq!(got["result"]["routes"], json!("10.0.0.0/8"));
    // Never a profile, nor what its author keeps off the file.
    assert!(h
        .core
        .plugin_project_write(ID, &s.atlas, "profile")
        .is_err());
    assert!(h.core.plugin_project_write(ID, &s.atlas, "port").is_err());
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        !text.contains(&s.a) && !text.contains("port: 1194"),
        "{text}"
    );
    // The export of the whole project still writes no `plugins.*` of its own.
    let values = crate::projectfile::export_values(&h.core.project(&s.atlas).unwrap());
    assert!(values.iter().all(|(k, _)| !k.starts_with("plugins")));
    // A setting of the app's scope is not one of a project's.
    assert!(h
        .core
        .plugin_project_set(ID, &s.atlas, "autoStart", Some(json!(true)))
        .is_err());
}

// ── What the project's team sets (TS-13, ESC-532) ──────────────────────────────────────────────────────────────────

fn team(defaults: Value, enforced: Value) -> profiles::TeamValues {
    profiles::TeamValues {
        team: "Acme".into(),
        defaults: map(defaults),
        enforced: map(enforced),
        device: Map::new(),
    }
}

#[test]
fn a_team_recommends_under_the_file_and_this_machine_and_imposes_over_them() {
    let m = read(&tunnel(json!(null)));
    let mut c = Choices::default();
    let with = |c: &Choices, file: Option<&Map<String, Value>>, t: &profiles::TeamValues| {
        profiles::settings_with_team(Some(&m), c, Some("p1"), true, file, Some(t))
    };
    // Rank 2: the team's recommendation, over the manifest's default.
    let rec = team(json!({ "routes": "10.1.0.0/16" }), json!({}));
    assert_eq!(with(&c, None, &rec)["routes"], json!("10.1.0.0/16"));
    // Rank 3: the repository's file, ahead of it.
    let file = map(json!({ "routes": "10.20.0.0/16" }));
    assert_eq!(with(&c, Some(&file), &rec)["routes"], json!("10.20.0.0/16"));
    // Rank 4: this machine's value, ahead of both.
    c.project_settings
        .insert("p1".into(), map(json!({ "routes": "10.0.0.0/8" })));
    assert_eq!(with(&c, Some(&file), &rec)["routes"], json!("10.0.0.0/8"));
    // Rank 5: what the team imposes, over all of them.
    let imp = team(
        json!({ "routes": "10.1.0.0/16" }),
        json!({ "routes": "172.16.0.0/12" }),
    );
    assert_eq!(
        with(&c, Some(&file), &imp)["routes"],
        json!("172.16.0.0/12")
    );
    // Where the plugin is not on, nothing of the team: the default alone.
    let off = profiles::settings_with_team(Some(&m), &c, Some("p1"), false, None, Some(&imp));
    assert_eq!(off["routes"], json!("0.0.0.0/0"));
    // Without a team: the ranks of ESC-530, as before.
    assert_eq!(
        settings_for(Some(&m), &c, Some("p1"), true, Some(&file))["routes"],
        json!("10.0.0.0/8")
    );
}

#[test]
fn a_team_never_sets_a_secret_a_profile_a_value_kept_off_the_files_nor_a_wrong_type() {
    use profiles::TeamRefusal as R;
    let m = read(&tunnel(json!(null)));
    let mut c = Choices::default();
    let a = profiles::Profile {
        id: profiles::new_id(),
        values: map(json!({ "name": "Client A" })),
    };
    c.profiles.insert("vpn".into(), vec![a.clone()]);
    let imposed = team(
        json!({}),
        json!({
            "token": "t0ken", "profile": a.id, "port": 4444, "autoStart": false,
            "nope": 1, "routes": 12
        }),
    );
    let got = profiles::settings_with_team(Some(&m), &c, Some("p1"), true, None, Some(&imposed));
    assert!(got.get("token").is_none(), "a secret never");
    assert_eq!(got["profile"], Value::Null, "a profile never");
    assert!(got.get("port").is_none(), "repo: false never");
    assert!(got.get("autoStart").is_none(), "a setting of the app never");
    assert!(got.get("nope").is_none(), "a key it does not declare never");
    assert_eq!(got["routes"], json!("0.0.0.0/0"), "a wrong type never");
    // Each with its reason.
    let why = |k: &str, v: Value| profiles::team_refusal(&m, k, &v);
    assert_eq!(why("token", json!("x")), Some(R::Secret));
    assert_eq!(
        why("password", json!("x")),
        Some(R::Unknown),
        "a profile's secret field is no setting"
    );
    assert_eq!(why("profile", json!(a.id)), Some(R::Profile));
    assert_eq!(why("port", json!(1)), Some(R::KeptOff));
    assert_eq!(why("autoStart", json!(true)), Some(R::AppScope));
    assert_eq!(why("nope", json!(1)), Some(R::Unknown));
    assert_eq!(why("routes", json!(12)), Some(R::Type("string".into())));
    assert_eq!(why("routes", json!("10.0.0.0/8")), None);
    for r in [
        R::Secret,
        R::Profile,
        R::KeptOff,
        R::AppScope,
        R::Unknown,
        R::Imported,
        R::Type("number".into()),
    ] {
        assert!(!r.text().is_empty());
    }
    // A value imported from a file, and a select out of its options; one on several lines may be set.
    let mut v = tunnel(json!(null));
    let settings = v["contributes"]["settings"].as_array_mut().unwrap();
    settings.push(json!({ "key": "conf", "type": "string", "scope": "project", "title": "Conf", "multiline": true, "import": [".conf"] }));
    settings.push(json!({ "key": "level", "type": "select", "scope": "project", "title": "Niveau", "options": ["low", "high"] }));
    settings.push(json!({ "key": "notes", "type": "string", "scope": "project", "title": "Notes", "multiline": true }));
    let m = read(&v);
    assert_eq!(
        profiles::team_refusal(&m, "conf", &json!("x")),
        Some(R::Imported)
    );
    assert_eq!(
        profiles::team_refusal(&m, "level", &json!("max")),
        Some(R::Type("select".into()))
    );
    assert_eq!(profiles::team_refusal(&m, "level", &json!("high")), None);
    assert_eq!(
        profiles::team_refusal(&m, "notes", &json!("a\nb")),
        None,
        "on several lines too"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_team_s_imposed_setting_is_read_by_the_plugin_and_nothing_goes_ahead_of_it() {
    let s = setup("profiles-team").await;
    let h = &s.h;
    let atlas = h.core.project(&s.atlas).unwrap();
    std::fs::write(
        std::path::Path::new(&atlas.path).join(".escouade.yml"),
        format!("version: 1\nplugins:\n  {ID}:\n    routes: 10.20.0.0/16\n"),
    )
    .unwrap();
    h.core
        .plugin_project_set(ID, &s.atlas, "routes", Some(json!("10.0.0.0/8")))
        .unwrap();
    let effective = escouade_team::settings::Effective {
        enforced: [(format!("plugins.{ID}.routes"), json!("172.16.0.0/12"))]
            .into_iter()
            .collect(),
        defaults: [(format!("plugins.{ID}.port"), json!(4444))]
            .into_iter()
            .collect(),
        ..Default::default()
    };
    let view = escouade_team::settings::View {
        applied: Some(1),
        effective,
        ..Default::default()
    };
    h.core.apply_team_settings("acme", "Acme", Some(&view));
    h.core
        .set_project_team(&s.atlas, Some("acme".into()))
        .unwrap();
    // The plugin reads the imposed value in the team's project; the other project keeps its own ranks.
    let got = ask(h, "settings/get", json!({ "project": s.atlas })).await;
    assert_eq!(got["result"]["routes"], json!("172.16.0.0/12"));
    assert!(
        got["result"].get("port").is_none(),
        "repo: false: the team's port is not taken"
    );
    let got = ask(h, "settings/get", json!({ "project": s.portail })).await;
    assert_eq!(got["result"]["routes"], json!("0.0.0.0/0"));
    // Nothing goes ahead of it: neither this machine's value, nor « Écrire dans .escouade.yml ».
    let why = h
        .core
        .plugin_project_set(ID, &s.atlas, "routes", Some(json!("10.9.0.0/16")))
        .unwrap_err();
    assert!(why.contains("Acme"), "{why}");
    let why = h
        .core
        .plugin_project_write(ID, &s.atlas, "routes")
        .unwrap_err();
    assert!(why.contains("Acme"), "{why}");
    // Forgetting this machine's value stays possible; the journal says no value.
    h.core
        .plugin_project_set(ID, &s.atlas, "routes", None)
        .unwrap();
    assert!(!journal(h).contains("172.16.0.0/12"));
    // The device leaves the team: the file's value is the project's again.
    h.core.apply_team_settings("acme", "Acme", None);
    let got = ask(h, "settings/get", json!({ "project": s.atlas })).await;
    assert_eq!(got["result"]["routes"], json!("10.20.0.0/16"));
}

// ── What the managed device imposes (rank 6, `plugins.projectSettings`, ESC-564) ─────────────────────────────────────

#[test]
fn the_managed_device_imposes_over_the_team_and_never_a_secret_nor_a_profile() {
    let m = read(&tunnel(json!(null)));
    let mut c = Choices::default();
    c.project_settings
        .insert("p1".into(), map(json!({ "routes": "10.0.0.0/8" })));
    let a = profiles::Profile {
        id: profiles::new_id(),
        values: map(json!({ "name": "Client A" })),
    };
    c.profiles.insert("vpn".into(), vec![a.clone()]);
    let mut t = team(json!({}), json!({ "routes": "172.16.0.0/12" }));
    t.device =
        map(json!({ "routes": "192.168.0.0/16", "token": "t0ken", "profile": a.id, "port": 1 }));
    let got = profiles::settings_with_team(Some(&m), &c, Some("p1"), true, None, Some(&t));
    // Rank 6 over the team's rank 5 and this machine's rank 4.
    assert_eq!(got["routes"], json!("192.168.0.0/16"));
    assert!(got.get("token").is_none(), "a secret never");
    assert_eq!(got["profile"], Value::Null, "a profile never");
    assert!(got.get("port").is_none(), "repo: false never");
    // A value of the wrong type is ignored: the team's holds then.
    t.device = map(json!({ "routes": 12 }));
    let got = profiles::settings_with_team(Some(&m), &c, Some("p1"), true, None, Some(&t));
    assert_eq!(got["routes"], json!("172.16.0.0/12"));
    // Where the plugin is not on, nothing of it.
    t.device = map(json!({ "routes": "192.168.0.0/16" }));
    let off = profiles::settings_with_team(Some(&m), &c, Some("p1"), false, None, Some(&t));
    assert_eq!(off["routes"], json!("0.0.0.0/0"));
    // The lock said, for a value the plugin takes only.
    let device = map(json!({ "routes": "192.168.0.0/16", "token": "x" }));
    let why = crate::plugin_profiles::device_lock(&device, &m, "routes").unwrap();
    assert!(
        why.contains("stratégie de ce poste (plugins.projectSettings)"),
        "{why}"
    );
    assert!(crate::plugin_profiles::device_lock(&device, &m, "token").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_managed_device_imposes_a_setting_of_each_project_the_plugin_reads_and_nothing_goes_ahead(
) {
    let s = setup("profiles-device").await;
    let h = &s.h;
    h.core
        .plugin_project_set(ID, &s.atlas, "routes", Some(json!("10.0.0.0/8")))
        .unwrap();
    let policy = |v: Value| crate::locks::Managed {
        values: [(
            escouade_policy::list::PLUGIN_PROJECT_SETTINGS.to_string(),
            (v, "test".to_string()),
        )]
        .into(),
        warnings: Vec::new(),
    };
    h.core.set_managed(policy(
        json!({ ID: { "routes": "192.168.0.0/16", "token": "t0ken" } }),
    ));
    assert!(h.core.locks.read().warnings.is_empty());
    // Every project where it is on reads the imposed value; the secret is never given.
    for p in [&s.atlas, &s.portail] {
        let got = ask(h, "settings/get", json!({ "project": p })).await;
        assert_eq!(got["result"]["routes"], json!("192.168.0.0/16"), "{p}");
        assert!(got["result"].get("token").is_none());
    }
    // Nothing goes ahead of it: neither this machine's value nor « Écrire dans .escouade.yml ».
    let why = h
        .core
        .plugin_project_set(ID, &s.atlas, "routes", Some(json!("10.9.0.0/16")))
        .unwrap_err();
    assert!(why.contains("stratégie de ce poste"), "{why}");
    let why = h
        .core
        .plugin_project_write(ID, &s.atlas, "routes")
        .unwrap_err();
    assert!(why.contains("stratégie de ce poste"), "{why}");
    assert!(!journal(h).contains("192.168.0.0/16"));
    // A team never imposes it by this key: said, and ignored.
    h.core.set_team_policies(Some(crate::locks::TeamPolicies {
        id: "acme".into(),
        team: "Acme".into(),
        enforced: [(
            escouade_policy::list::PLUGIN_PROJECT_SETTINGS.to_string(),
            json!({ ID: { "routes": "1.1.1.1/32" } }),
        )]
        .into(),
        ..Default::default()
    }));
    assert!(h
        .core
        .locks
        .read()
        .warnings
        .iter()
        .any(|w| w.contains("plugins.projectSettings")));
    h.core.set_team_policies(None);
    // Removed: this machine's value is the project's again.
    h.core.set_managed(crate::locks::Managed::default());
    let got = ask(h, "settings/get", json!({ "project": s.atlas })).await;
    assert_eq!(got["result"]["routes"], json!("10.0.0.0/8"));
}

/// Issue #37, ESC-879: where the system has no keychain, a profile's secret has the file the user chooses at its field,
/// as a simple secret does (ESC-499): refused first and never taken by itself, then kept there by the choice, read by the
/// plugin for its profile, listed in Réglages › Plugins by its profile's name, moved to a keychain that comes, and erased
/// with its profile; a configuration on several lines longer than a piece of the keychain (ESC-614) too.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_keychain_a_profile_s_secrets_go_to_the_file_the_user_chooses() {
    use crate::integrations::secrets::memory_of;
    use crate::plugin_secrets::{FileSecret, SecretRefused};
    use std::sync::atomic::Ordering;
    const FILE_PASSWORD: &str = "file-password-not-real-0003";
    let s = setup("profiles-in-file").await;
    let h = &s.h;
    let keychain = memory_of(&h.core.data);
    keychain.absent.store(true, Ordering::SeqCst);
    let c = h
        .core
        .plugin_profile_save(
            ID,
            "vpn",
            None,
            &map(json!({ "name": "Client C", "server": "vpn.c.example" })),
        )
        .unwrap();
    // A long configuration on several lines: more than one piece of the keychain, under the cap.
    let ovpn: String = (0..400)
        .map(|i| format!("remote vpn-{i:03}.c.example 1194 udp\n"))
        .collect();
    assert!(ovpn.len() > escouade_plugins::secrets::PIECE * 3);

    // « Enregistrer »: refused, said why, the file offered, nothing written.
    for (key, value) in [("password", FILE_PASSWORD), ("ovpn", ovpn.as_str())] {
        let refused = h
            .core
            .plugin_profile_secret(ID, "vpn", &c, key, value, false)
            .unwrap_err();
        assert_eq!(
            refused,
            SecretRefused {
                message: "Pas de trousseau système sur ce poste : le secret n’a pas été gardé."
                    .into(),
                keychain_refused: true,
            }
        );
    }
    assert!(!h.core.data.plugin_secrets_file().exists());
    let secret = ask(h, "secrets/get", json!({ "key": "password", "profile": c })).await;
    assert_eq!(secret, json!({ "result": null }));

    // « Garder dans un fichier lisible de toi seul », secret by secret.
    for (key, value) in [("password", FILE_PASSWORD), ("ovpn", ovpn.as_str())] {
        h.core
            .plugin_profile_secret(ID, "vpn", &c, key, value, true)
            .unwrap();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(h.core.data.plugin_secrets_file())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let states = h.core.plugin_profile_secrets(ID).unwrap();
    let mine = states.iter().find(|p| p.profile == c).unwrap();
    let password = mine.secrets.iter().find(|x| x.key == "password").unwrap();
    assert!(password.kept && password.in_file);
    let config = mine.secrets.iter().find(|x| x.key == "ovpn").unwrap();
    assert!(config.kept && config.in_file);
    assert_eq!(
        config.size.map(|z| (z.lines, z.bytes)),
        Some((400, ovpn.len()))
    );
    // The plugin reads them for this profile, whole.
    for (key, value) in [("password", FILE_PASSWORD), ("ovpn", ovpn.as_str())] {
        let got = ask(h, "secrets/get", json!({ "key": key, "profile": c })).await;
        assert_eq!(got, json!({ "result": value }), "{key}");
    }
    assert!(!journal(h).contains(FILE_PASSWORD));
    // Réglages › Plugins lists them by their profile's name, never their values.
    let file = h.core.secrets_file();
    assert!(file.chosen && !file.keychain);
    let mut listed = file.secrets;
    listed.sort_by(|x, y| x.key.cmp(&y.key));
    assert_eq!(
        listed,
        [
            FileSecret {
                plugin: ID.into(),
                plugin_name: "Tunnel".into(),
                key: "ovpn".into(),
                profile: Some("Client C".into()),
            },
            FileSecret {
                plugin: ID.into(),
                plugin_name: "Tunnel".into(),
                key: "password".into(),
                profile: Some("Client C".into()),
            },
        ]
    );

    // « Oublier »: out of the file.
    h.core
        .plugin_profile_secret(ID, "vpn", &c, "password", "", false)
        .unwrap();
    let name = profiles::secret_name(ID, "vpn", &c, "password");
    assert!(!h.core.kept.in_file(&name));
    assert_eq!(h.core.secrets.get(&name).unwrap(), None);
    h.core
        .plugin_profile_secret(ID, "vpn", &c, "password", FILE_PASSWORD, true)
        .unwrap();

    // A keychain that comes: nothing moves by itself; « Déplacer vers le trousseau » moves it, whole.
    keychain.absent.store(false, Ordering::SeqCst);
    let ovpn_name = profiles::secret_name(ID, "vpn", &c, "ovpn");
    assert!(h.core.kept.in_file(&ovpn_name));
    h.core
        .plugin_profile_secret_move(ID, "vpn", &c, "ovpn")
        .unwrap();
    assert!(!h.core.kept.in_file(&ovpn_name));
    assert_eq!(
        h.core.secrets.get(&ovpn_name).unwrap().as_deref(),
        Some(ovpn.as_str())
    );
    let got = ask(h, "secrets/get", json!({ "key": "ovpn", "profile": c })).await;
    assert_eq!(got, json!({ "result": ovpn }));
    // Only a secret field of an existing profile of its kind moves.
    assert!(h
        .core
        .plugin_profile_secret_move(ID, "vpn", &c, "server")
        .is_err());
    assert!(h
        .core
        .plugin_profile_secret_move(ID, "vpn", "0123456789abcdef", "password")
        .is_err());

    // The profile deleted: its secrets go, from the file and from the keychain.
    h.core.plugin_profile_delete(ID, "vpn", &c).unwrap();
    assert!(!h.core.kept.in_file(&name));
    assert!(h.core.secrets_file().secrets.is_empty());
    assert_eq!(h.core.secrets.get(&name).unwrap(), None);
    assert_eq!(keychain.entry(&ovpn_name), None);
    // The other profiles keep theirs.
    let a = profiles::secret_name(ID, "vpn", &s.a, "password");
    assert_eq!(h.core.secrets.get(&a).unwrap().as_deref(), Some(PASSWORD_A));
}
