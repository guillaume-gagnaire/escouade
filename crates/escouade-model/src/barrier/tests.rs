//! La barrière (WB-3) : ses SID, sa liste et son registre, sur les trois systèmes ; sa pose, sous Windows, dans des
//! dossiers temporaires que chaque test retire.

use super::*;
use crate::fence::{Home, HomeKind, Side};
use crate::i18n::Lang;
use std::path::{Path, PathBuf};

/// Un dossier temporaire à un test, retiré à la fin (même quand il échoue).
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = escouade_base::testing::test_dir(&format!("esc709-{name}"));
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_private_project_s_sid_is_stable_and_its_own() {
    let a = set_sid("e3b0c44298fc", true);
    // La même à chaque appel, à chaque version et sur chaque poste : SHA-256 de l'id, épinglé ici.
    assert_eq!(a, set_sid("e3b0c44298fc", true));
    assert_eq!(
        a,
        "S-1-9-1163084612-1-730175232-828692680-886268757-4009548144"
    );
    let shape = a.strip_prefix("S-1-9-1163084612-1-").unwrap();
    assert_eq!(shape.split('-').count(), 4);
    assert!(shape.split('-').all(|w| w.parse::<u32>().is_ok()));
    // Un autre projet, un autre ensemble.
    assert_ne!(a, set_sid("e3b0c44298fd", true));
    // Les projets qui ne sont pas privés : un seul ensemble.
    assert_eq!(set_sid("e3b0c44298fc", false), PUBLIC_SID);
    assert_eq!(set_sid("autre", false), PUBLIC_SID);
    assert!(is_set_sid(&a) && is_set_sid(PUBLIC_SID));
    // Ni un compte, ni un groupe du poste.
    assert!(!is_set_sid("S-1-5-21-1-2-3-1001"));
    assert!(!is_set_sid("S-1-9-1163084612"));
}

/// Deux projets, `a` et `b`, chacun son dossier, ses worktrees et un agent ; le dossier d'Escouade et les comptes des
/// harness comme sur un poste.
struct World {
    s: Scratch,
}

impl World {
    fn new(name: &str) -> World {
        let s = Scratch::new(name);
        let r = &s.0;
        let data = r.join("data");
        for d in [
            "attachments/ag-a",
            "attachments/ag-b",
            "tickets/tk-a",
            "tickets/tk-b",
            "agent-temp/ag-a",
            "agent-temp/ag-b",
            "conversations",
            "logs",
            "mcp",
            "fence",
            "tui",
            "plugins/x",
            "claude/pro/projects",
        ] {
            std::fs::create_dir_all(data.join(d)).unwrap();
        }
        for f in [
            "state.json",
            "settings.json",
            "mcp-token.json",
            "app.log",
            "mcp/ag-a.json",
            "mcp/ag-b.json",
            "fence/ag-a.json",
            "fence/ag-b.json",
        ] {
            std::fs::write(data.join(f), "{}").unwrap();
        }
        let claude = r.join("home/.claude");
        for d in ["projects", "todos", "file-history"] {
            std::fs::create_dir_all(claude.join(d)).unwrap();
        }
        std::fs::write(claude.join("history.jsonl"), "").unwrap();
        std::fs::write(r.join("home/.claude.json"), "{}").unwrap();
        let codex = r.join("home/.codex");
        std::fs::create_dir_all(codex.join("sessions")).unwrap();
        std::fs::write(codex.join("state_5.sqlite"), "").unwrap();
        for p in ["a", "b"] {
            std::fs::create_dir_all(r.join(p).join(".claude/worktrees").join(format!("ag-{p}")))
                .unwrap();
            std::fs::write(r.join(p).join("secret.txt"), p).unwrap();
        }
        World { s }
    }

    fn root(&self) -> &Path {
        &self.s.0
    }

    fn data(&self) -> PathBuf {
        self.root().join("data")
    }

    fn worktree(&self, p: &str) -> PathBuf {
        self.root()
            .join(p)
            .join(".claude/worktrees")
            .join(format!("ag-{p}"))
    }

    /// La clôture de l'agent `ag-<own>`, `private` les projets privés (comme `Core::agent_fence`).
    fn ground(&self, own: &str, private: &[&str]) -> Ground {
        let data = self.data();
        let projects = ["a", "b"]
            .iter()
            .map(|p| Side {
                id: p.to_string(),
                private: private.contains(p),
                folders: vec![
                    self.root().join(p),
                    self.root().join(p).join(".claude/worktrees"),
                    self.worktree(p),
                ],
                data: vec![
                    data.join("attachments").join(format!("ag-{p}")),
                    data.join("agent-temp").join(format!("ag-{p}")),
                    data.join("tickets").join(format!("tk-{p}")),
                ],
            })
            .collect();
        Ground {
            own: own.to_string(),
            projects,
            data_root: data.clone(),
            keep: vec![
                self.worktree(own),
                data.join("attachments").join(format!("ag-{own}")),
                data.join("agent-temp").join(format!("ag-{own}")),
            ],
            homes: vec![
                Home {
                    kind: HomeKind::Claude,
                    dir: self.root().join("home/.claude"),
                },
                Home {
                    kind: HomeKind::Claude,
                    dir: data.join("claude/pro"),
                },
                Home {
                    kind: HomeKind::Codex,
                    dir: self.root().join("home/.codex"),
                },
            ],
            files: vec![self.root().join("home/.claude.json")],
        }
    }

    fn places(&self, own: &str, private: bool) -> Places {
        let data = self.data();
        Places {
            sid: set_sid(own, private),
            folders: vec![self.worktree(own)],
            temp: Some(data.join("agent-temp").join(format!("ag-{own}"))),
            harness_homes: vec![data.join("claude/pro")],
            readable: vec![
                data.join("mcp").join(format!("ag-{own}.json")),
                data.join("fence").join(format!("ag-{own}.json")),
            ],
            elsewhere: Vec::new(),
            kept: Vec::new(),
        }
    }

    fn guard(&self) -> Guard {
        Guard {
            home: self.root().join("home"),
            system: Vec::new(),
            user_harness: vec![self.root().join("home/.claude")],
        }
    }
}

fn denied(b: &Barrier, p: &Path) -> bool {
    b.refuses(p)
}

#[test]
fn the_barrier_of_a_public_agent_refuses_the_private_project_and_escouade_s_state() {
    let w = World::new("public");
    let b = derive(&w.ground("a", &["b"]), &w.places("a", false), &w.guard()).unwrap();
    let data = w.data();
    assert_eq!(b.sid, PUBLIC_SID);
    // Le projet privé : son dossier, ses worktrees, ses fichiers joints, son dossier temporaire, ses tickets.
    assert!(denied(&b, &w.root().join("b/secret.txt")));
    assert!(denied(&b, &w.worktree("b")));
    assert!(denied(&b, &data.join("attachments/ag-b/x.png")));
    assert!(denied(&b, &data.join("agent-temp/ag-b/t.txt")));
    assert!(denied(&b, &data.join("tickets/tk-b")));
    // Le dossier d'Escouade : state.json, les conversations, les journaux, ce registre, les autres dossiers.
    assert!(denied(&b, &data.join("state.json")));
    assert!(denied(&b, &data.join("mcp-token.json")));
    assert!(denied(&b, &data.join("app.log")));
    assert!(denied(&b, &data.join("conversations/c.jsonl")));
    assert!(denied(&b, &data.join("logs/a-setup.log")));
    assert!(denied(&b, &data.join("plugins/x")));
    assert!(denied(&b, &data.join("barrier/posed.json")));
    let register = b
        .deny
        .iter()
        .find(|d| d.path == data.join("barrier"))
        .unwrap();
    assert!(register.make && register.scope == Scope::Tree);
    // Un fichier qui naîtra dans le dossier d'Escouade (un état réécrit par un renommage) : par sa règle à lui.
    assert!(b
        .deny
        .iter()
        .any(|d| d.path == data && d.scope == Scope::Files));
    // Ce que le harness tient lui-même pour tous les projets : un garde-fou seulement.
    for held in [
        w.root().join("home/.claude.json"),
        w.root().join("home/.claude/history.jsonl"),
        w.root().join("home/.claude/todos"),
        w.root().join("home/.claude/file-history"),
        w.root().join("home/.codex/sessions"),
        w.root().join("home/.codex/state_5.sqlite"),
    ] {
        assert!(!denied(&b, &held), "{}", held.display());
    }
    // Les comptes des harness ne sont pas refusés en entier.
    assert!(!denied(&b, &data.join("claude/pro/settings.json")));
    // Le sien, et ce qui n'est d'aucun projet privé.
    assert!(!denied(&b, &w.root().join("a/secret.txt")));
    assert!(!denied(&b, &w.worktree("a")));
    assert!(!denied(&b, &data.join("attachments/ag-a/x.png")));
    assert!(!denied(&b, &data.join("agent-temp/ag-a")));
    // Ses réglages et sa config MCP : dans un dossier refusé, lisibles par leur règle.
    assert!(denied(&b, &data.join("mcp/ag-b.json")));
    assert_eq!(
        b.readable,
        vec![data.join("mcp/ag-a.json"), data.join("fence/ag-a.json")]
    );
    // Où il écrit (W4).
    assert_eq!(
        b.low,
        vec![
            w.worktree("a"),
            data.join("agent-temp/ag-a"),
            data.join("claude/pro")
        ]
    );
    // Chaque chemin une fois, aucun sous un autre refusé en entier.
    for d in &b.deny {
        let others = b
            .deny
            .iter()
            .filter(|o| o.scope == Scope::Tree && o.path != d.path)
            .any(|o| d.scope == Scope::Tree && d.path.starts_with(&o.path));
        assert!(!others, "{} est sous un autre", d.path.display());
    }
}

/// The account reserved to a private project and the harness folder of its agent, kept with the others', are refused to
/// the public set; the agent's own account and folder stay its own.
#[test]
fn an_account_reserved_to_another_set_and_its_agents_homes_are_refused() {
    let w = World::new("reserved");
    let data = w.data();
    for d in ["claude/client", "agent-homes/ag-a", "agent-homes/ag-b"] {
        std::fs::create_dir_all(data.join(d)).unwrap();
    }
    let mut g = w.ground("a", &["b"]);
    g.homes.push(Home {
        kind: HomeKind::Claude,
        dir: data.join("claude/client"),
    });
    let mut p = w.places("a", false);
    p.harness_homes.push(data.join("agent-homes/ag-a"));
    p.elsewhere = vec![data.join("claude/client"), data.join("agent-homes/ag-b")];
    let b = derive(&g, &p, &w.guard()).unwrap();
    assert!(denied(&b, &data.join("claude/client/history.jsonl")));
    assert!(denied(&b, &data.join("claude/client/settings.json")));
    assert!(denied(&b, &data.join("agent-homes/ag-b/sessions/s.jsonl")));
    assert!(!denied(&b, &data.join("claude/pro/settings.json")));
    assert!(!denied(&b, &data.join("agent-homes/ag-a/settings.json")));
    // Never what the agent holds, even given by mistake.
    p.elsewhere.push(data.join("claude/pro"));
    let b = derive(&g, &p, &w.guard()).unwrap();
    assert!(!denied(&b, &data.join("claude/pro/settings.json")));
}

#[test]
fn the_barrier_of_a_private_agent_refuses_every_other_project() {
    let w = World::new("private");
    let b = derive(&w.ground("b", &["b"]), &w.places("b", true), &w.guard()).unwrap();
    let data = w.data();
    assert_eq!(b.sid, set_sid("b", true));
    assert!(denied(&b, &w.root().join("a/secret.txt")));
    assert!(denied(&b, &w.worktree("a")));
    assert!(denied(&b, &data.join("attachments/ag-a")));
    assert!(denied(&b, &data.join("agent-temp/ag-a")));
    assert!(denied(&b, &data.join("state.json")));
    assert!(denied(&b, &data.join("conversations")));
    assert!(denied(&b, &data.join("logs")));
    // Le sien.
    assert!(!denied(&b, &w.root().join("b/secret.txt")));
    assert!(!denied(&b, &data.join("attachments/ag-b")));
    assert!(!denied(&b, &data.join("tickets/tk-b")));
    assert!(b.low.contains(&w.worktree("b")));
    assert!(b.readable.contains(&data.join("mcp/ag-b.json")));
}

#[test]
fn without_a_private_project_there_is_no_barrier() {
    let w = World::new("none");
    let b = derive(&w.ground("a", &[]), &w.places("a", false), &w.guard()).unwrap();
    assert!(b.is_empty());
}

#[test]
fn the_user_s_own_folders_and_caches_are_never_labeled_low() {
    let w = World::new("guard");
    let g = w.guard();
    let data = w.data();
    let home = &g.home;
    for (p, why) in [
        (home.clone(), Reason::TooWide),
        (home.join("AppData/Roaming/npm"), Reason::TooWide),
        (home.join(".cargo/bin"), Reason::TooWide),
        (home.join(".local/bin"), Reason::TooWide),
        (home.join(".claude"), Reason::UserHarness),
        (home.join(".claude/projects"), Reason::UserHarness),
        (data.clone(), Reason::TooWide),
        (w.root().to_path_buf(), Reason::TooWide),
    ] {
        assert_eq!(low_refusal(&p, &data, &g), Some(why), "{}", p.display());
    }
    // Un dossier du PATH de l'utilisateur.
    let mut g2 = g.clone();
    g2.system.push(w.root().join("tools/bin"));
    assert_eq!(
        low_refusal(&w.root().join("tools/bin"), &data, &g2),
        Some(Reason::TooWide)
    );
    // Le dossier d'un agent, un compte d'Escouade, son dossier temporaire : permis, même si le dossier d'Escouade
    // est sous AppData.
    assert_eq!(low_refusal(&w.worktree("a"), &data, &g), None);
    assert_eq!(low_refusal(&data.join("claude/pro"), &data, &g), None);
    let g3 = Guard {
        home: w.root().to_path_buf(),
        ..g.clone()
    };
    let in_appdata = w.root().join("AppData/Roaming/escouade");
    assert_eq!(
        low_refusal(&in_appdata.join("agent-temp/x"), &in_appdata, &g3),
        None
    );
    // Un agent sur le dossier du Claude Code de l'utilisateur : refusé, avec sa raison et son geste.
    let mut p = w.places("a", false);
    p.harness_homes = vec![home.join(".claude")];
    let r = derive(&w.ground("a", &["b"]), &p, &g).unwrap_err();
    assert_eq!(r.reason, Reason::UserHarness);
    assert!(r.message_in(Lang::Fr).contains("compte d’Escouade"));
}

#[test]
fn a_refusal_says_the_folder_the_reason_and_the_gesture() {
    let r = Refusal::new(r"E:\clients\acme", Reason::NoAcl { fs: "exFAT".into() });
    let fr = r.message_in(Lang::Fr);
    assert!(fr.contains(r"E:\clients\acme"), "{fr}");
    assert!(fr.contains("exFAT"), "{fr}");
    assert!(fr.contains("L’agent n’est pas lancé"), "{fr}");
    assert!(
        fr.contains("Déplace le projet sur un volume NTFS, ou retire « Projet privé »"),
        "{fr}"
    );
    let en = r.message_in(Lang::En);
    assert!(en.contains("Move the project to an NTFS volume"), "{en}");
    let share = Refusal::new(r"\\nas\projets", Reason::Remote).message_in(Lang::Fr);
    assert!(
        share.contains("partage réseau") && share.contains("volume NTFS"),
        "{share}"
    );
    let owner = Refusal::new(
        r"D:\x",
        Reason::OtherOwner {
            owner: "S-1-5-21-1-2-3-1001".into(),
        },
    )
    .message_in(Lang::Fr);
    assert!(
        owner.contains("autre compte") && owner.contains("propriété"),
        "{owner}"
    );
    // ESC-82 : le groupe Administrateurs n'est pas « un autre compte », et le geste est le bouton de « Ses fichiers ».
    for active in [false, true] {
        let fr = Refusal::new(r"C:\p", Reason::AdminsOwner { active }).message_in(Lang::Fr);
        assert!(
            fr.contains("son propriétaire est le groupe Administrateurs")
                && fr.contains("fenêtre en administrateur")
                && !fr.contains("autre compte")
                && fr.contains("« Prendre la propriété » (sous « Ses fichiers » du projet)"),
            "{fr}"
        );
        let en = Refusal::new(r"C:\p", Reason::AdminsOwner { active }).message_in(Lang::En);
        assert!(
            en.contains("Administrators group") && en.contains("“Take ownership”"),
            "{en}"
        );
    }
    let off = Refusal::new(r"C:\p", Reason::AdminsOwner { active: false }).message_in(Lang::Fr);
    assert!(off.contains("ne tourne pas en administrateur"), "{off}");
    let on = Refusal::new(r"C:\p", Reason::AdminsOwner { active: true }).message_in(Lang::Fr);
    assert!(on.contains("ne pourrait pas en retirer la règle"), "{on}");
}

#[test]
fn the_administrators_group_owns_a_folder_only_while_active_and_undoable() {
    const ME: &str = "S-1-5-21-1-2-3-1001";
    assert_eq!(owner_reason(ME, ME, false, false), None);
    // Le groupe actif dans le jeton d'Escouade, et le jeton filtré capable de retirer la règle : accepté.
    assert_eq!(owner_reason(ADMINS, ME, true, true), None);
    // Filtré (« refus seulement ») : Escouade ne tourne pas en administrateur.
    assert_eq!(
        owner_reason(ADMINS, ME, false, true),
        Some(Reason::AdminsOwner { active: false })
    );
    assert_eq!(
        owner_reason(ADMINS, ME, false, false),
        Some(Reason::AdminsOwner { active: false })
    );
    // Actif, mais une Escouade relancée sans élévation ne pourrait pas retirer la règle (WB-5).
    assert_eq!(
        owner_reason(ADMINS, ME, true, false),
        Some(Reason::AdminsOwner { active: true })
    );
    // Un autre compte, même avec le groupe actif : refusé comme avant.
    assert_eq!(
        owner_reason("S-1-5-21-9-9-9-500", ME, true, true),
        Some(Reason::OtherOwner {
            owner: "S-1-5-21-9-9-9-500".into()
        })
    );
    assert_eq!(
        owner_reason("", ME, true, true),
        Some(Reason::OtherOwner {
            owner: String::new()
        })
    );
}

#[test]
fn a_volume_without_acls_or_a_share_does_not_hold_the_barrier() {
    assert_eq!(volume_reason(false, true, "NTFS"), None);
    assert_eq!(volume_reason(false, true, "ReFS"), None);
    assert_eq!(
        volume_reason(false, false, "FAT32"),
        Some(Reason::NoAcl { fs: "FAT32".into() })
    );
    assert_eq!(
        volume_reason(false, false, "exFAT"),
        Some(Reason::NoAcl { fs: "exFAT".into() })
    );
    // Un partage réseau, même NTFS : son serveur juge l'accès sans le SID de l'ensemble.
    assert_eq!(volume_reason(true, true, "NTFS"), Some(Reason::Remote));
}

#[test]
fn the_register_keeps_one_line_per_thing_posed() {
    let s = Scratch::new("register");
    let file = s.0.join("barrier/posed.json");
    let mut r = Register::load(&file).unwrap();
    assert!(r.posed.is_empty());
    let deny = |at, owner_rights| Posed::Deny {
        path: PathBuf::from(r"C:\x"),
        sid: PUBLIC_SID.into(),
        scope: Scope::Tree,
        owner_rights,
        at,
    };
    r.record(deny(1, true));
    // Posé de nouveau : la même ligne, et son ACE `OWNER RIGHTS` reste à Escouade.
    r.record(deny(2, false));
    r.record(Posed::Low {
        path: PathBuf::from(r"C:\w"),
        was: None,
        at: 3,
    });
    r.record(Posed::Low {
        path: PathBuf::from(r"C:\w"),
        was: Some("S:(ML;;NW;;;ME)".into()),
        at: 4,
    });
    // Un autre ensemble sur le même chemin : une autre ligne.
    r.record(Posed::Deny {
        path: PathBuf::from(r"C:\x"),
        sid: set_sid("p", true),
        scope: Scope::Tree,
        owner_rights: false,
        at: 5,
    });
    assert_eq!(r.posed.len(), 3, "{r:#?}");
    assert_eq!(r.posed[0], deny(2, true));
    // L'étiquette d'avant la première pose.
    assert!(matches!(
        &r.posed[1],
        Posed::Low {
            was: None,
            at: 4,
            ..
        }
    ));
    r.save(&file).unwrap();
    assert_eq!(Register::load(&file).unwrap(), r);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("\"kind\": \"deny\"") && text.contains("\"ownerRights\": true"),
        "{text}"
    );
}

/// WB-5 : ce que le registre garde, d'après les barrières des agents d'aujourd'hui.
#[test]
fn what_the_register_keeps_is_what_today_s_barriers_hold() {
    let private = set_sid("p", true);
    let gone = set_sid("plus-prive", true);
    let at = |s: &str| PathBuf::from(format!("/r/{s}"));
    let deny = |p: &str, sid: &str, scope| Posed::Deny {
        path: at(p),
        sid: sid.into(),
        scope,
        owner_rights: false,
        at: 0,
    };
    let mut reg = Register::default();
    for p in [
        deny("projet-p", PUBLIC_SID, Scope::Tree),
        // Le sous-dossier à l'héritage coupé, posé avec lui.
        deny("projet-p/coupe", PUBLIC_SID, Scope::Tree),
        deny("projet-p", PUBLIC_SID, Scope::Files),
        deny("autre", &gone, Scope::Tree),
        Posed::Read {
            path: at("data/mcp/a.json"),
            sid: gone.clone(),
            at: 0,
        },
        Posed::Read {
            path: at("data/mcp/b.json"),
            sid: private.clone(),
            at: 0,
        },
        Posed::Low {
            path: at("wt-a"),
            was: None,
            at: 0,
        },
        Posed::Low {
            path: at("wt-parti"),
            was: None,
            at: 0,
        },
    ] {
        reg.record(p);
    }
    let today = |sid: &str, deny: &[&str], low: &[&str]| Barrier {
        sid: sid.into(),
        deny: deny
            .iter()
            .map(|p| Deny {
                path: at(p),
                scope: Scope::Tree,
                make: false,
            })
            .collect(),
        readable: Vec::new(),
        low: low.iter().map(|l| at(l)).collect(),
        kept: Vec::new(),
    };
    let mut w = Wanted::nothing();
    w.add(&today(PUBLIC_SID, &["projet-p"], &["wt-a"]));
    w.add(&today(&private, &["autre"], &[]));
    let stale: Vec<String> = reg
        .stale(&w)
        .iter()
        .map(|p| p.path().to_string_lossy().into_owned())
        .collect();
    // L'ensemble qui n'existe plus, la règle d'une autre portée, l'étiquette d'un agent parti.
    assert_eq!(
        stale,
        vec![
            "/r/projet-p",
            "/r/autre",
            "/r/data/mcp/a.json",
            "/r/wt-parti"
        ],
        "{stale:?}"
    );
    // Plus aucun projet privé : tout part.
    assert_eq!(reg.stale(&Wanted::nothing()).len(), reg.posed.len());
    // Une barrière qui ne s'est pas dérivée : rien de son ensemble ni des étiquettes ne part.
    let mut unsure = Wanted::nothing();
    unsure.unsure(&gone);
    let stale = reg.stale(&unsure);
    assert!(stale.iter().all(|p| !matches!(p, Posed::Low { .. })));
    assert!(!stale
        .iter()
        .any(|p| matches!(p, Posed::Deny { sid, .. } | Posed::Read { sid, .. } if *sid == gone)));
    // `OWNER RIGHTS` : une autre règle sur le même chemin la garde.
    assert!(reg.other_deny_on(&reg.posed[0].clone()).is_some());
    assert!(reg.other_deny_on(&reg.posed[3].clone()).is_none());
}

#[cfg(windows)]
mod windows {
    //! La pose, sous Windows, dans des dossiers temporaires : ce que voient l'utilisateur et un jeton comme celui d'un
    //! agent (`AccessCheck`), sans rien lancer.

    use super::super::win::*;
    use super::*;

    /// Le contrôle total à l'utilisateur sur `dir`, par une ACE à lui, l'héritage d'au-dessus gardé : un dossier à lui,
    /// comme ceux de son profil, même quand `TMP` est sur un autre disque (`D:\escouade-tmp`, où il ne tient que
    /// « Modifier » des « Utilisateurs authentifiés », sans `WRITE_OWNER`, donc sans étiquette « bas » à poser). Pour
    /// les tests qui posent l'étiquette seulement : les autres gardent l'héritage du disque tel quel, sous lequel
    /// `TreeSetNamedSecurityInfoW` laissait l'agent lire les fichiers d'un dossier refusé (ESC-72, voir `tree_set`).
    fn to_the_user(dir: &Path) {
        let me = current_user().unwrap();
        let d = Descriptor::read(dir, DACL_SECURITY_INFORMATION).unwrap();
        let new = with_entries(
            d.dacl(),
            &[entry(
                &me,
                FULL_CONTROL,
                GRANT_ACCESS,
                OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE,
            )],
        )
        .unwrap();
        tree_set(
            dir,
            DACL_SECURITY_INFORMATION,
            new.0 as *const ACL,
            std::ptr::null(),
            1,
            &mut |_| {},
        )
        .unwrap();
    }

    fn agent(sid: &str) -> Token {
        agent_token(&Sid::parse(sid).unwrap()).unwrap()
    }

    fn user() -> Token {
        user_token().unwrap()
    }

    /// Un dossier temporaire avec `n` fichiers dans des sous-dossiers.
    fn tree(root: &Path, n: usize) {
        for i in 0..n {
            let d = root.join(format!("d{}", i % 7));
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join(format!("f{i}.txt")), "secret").unwrap();
        }
    }

    fn barrier(s: &Scratch, sid: &str) -> Barrier {
        let r = &s.0;
        let refused = r.join("autre-projet");
        tree(&refused, 40);
        let data = r.join("data");
        std::fs::create_dir_all(data.join("mcp")).unwrap();
        std::fs::write(data.join("state.json"), "{}").unwrap();
        std::fs::write(data.join("mcp/ag.json"), "{}").unwrap();
        std::fs::write(data.join("mcp/autre.json"), "{}").unwrap();
        let worktree = r.join("projet/.claude/worktrees/ag");
        tree(&worktree, 5);
        Barrier {
            sid: sid.to_string(),
            deny: vec![
                Deny {
                    path: refused,
                    scope: Scope::Tree,
                    make: false,
                },
                Deny {
                    path: data.clone(),
                    scope: Scope::Files,
                    make: false,
                },
                Deny {
                    path: data.join("mcp"),
                    scope: Scope::Tree,
                    make: false,
                },
                Deny {
                    path: data.join("barrier"),
                    scope: Scope::Tree,
                    make: true,
                },
                Deny {
                    path: r.join("pas-encore"),
                    scope: Scope::Tree,
                    make: false,
                },
            ],
            readable: vec![data.join("mcp/ag.json")],
            low: vec![worktree, data.join("agent-temp/ag")],
            kept: Vec::new(),
        }
    }

    #[test]
    fn a_pose_refuses_the_set_keeps_the_user_and_is_written_down_once() {
        let s = Scratch::new("pose");
        to_the_user(&s.0);
        let sid = set_sid("projet-709", true);
        let b = barrier(&s, &sid);
        let register = s.0.join("data/barrier/posed.json");
        let mut seen = Vec::new();
        let report = pose(&b, &register, &mut |p| {
            seen.push((p.path.to_path_buf(), p.done, p.total))
        })
        .unwrap();
        let refused = &b.deny[0].path;
        let data = s.0.join("data");
        assert!(report.changed.contains(refused), "{report:#?}");
        assert_eq!(report.absent, vec![s.0.join("pas-encore")]);
        // L'avancée sur le gros dossier : fait, avec les objets comptés avant (le dossier, ses 7 sous-dossiers, ses 40
        // fichiers).
        let on_refused: Vec<_> = seen.iter().filter(|(p, ..)| p == refused).collect();
        assert_eq!(
            on_refused.last().map(|s| (s.1, s.2)),
            Some((48, 48)),
            "{seen:?}"
        );

        let a = agent(&sid);
        let u = user();
        // L'ensemble : refusé partout dessous, ce qui y naîtra compris.
        let inside = refused.join("d3").join("f3.txt");
        assert_eq!(granted(refused, &a).unwrap(), 0);
        assert_eq!(granted(&inside, &a).unwrap(), 0);
        std::fs::write(refused.join("d1/new.txt"), "x").unwrap();
        assert_eq!(granted(&refused.join("d1/new.txt"), &a).unwrap(), 0);
        // L'ACE est héritée, avec `OWNER RIGHTS`.
        let child = aces(&inside).unwrap();
        assert!(child
            .iter()
            .any(|x| x.inherited() && x.sid == sid && x.mask == DENY_MASK && x.kind == 1));
        assert!(child.iter().any(|x| x.inherited() && x.sid == OWNER_RIGHTS));
        // L'état d'Escouade, même réécrit par un renommage (`write_atomic`) : refusé ; le dossier se traverse.
        crate::paths::write_atomic(&data.join("state.json"), b"{\"v\":2}").unwrap();
        assert_eq!(granted(&data.join("state.json"), &a).unwrap(), 0);
        assert_ne!(granted(&data, &a).unwrap() & FILE_READ_DATA, 0);
        // Sa config MCP : lisible ; celle d'un autre agent : refusée.
        assert_ne!(
            granted(&data.join("mcp/ag.json"), &a).unwrap() & FILE_READ_DATA,
            0
        );
        assert_eq!(granted(&data.join("mcp/autre.json"), &a).unwrap(), 0);
        // Le registre : refusé à l'agent, et pas « bas ».
        assert_eq!(granted(&register, &a).unwrap(), 0);
        assert!(!is_low(&register).unwrap());
        // Où il écrit : « bas », ce qui y était compris.
        let worktree = &b.low[0];
        assert!(is_low(worktree).unwrap() && is_low(&worktree.join("d0/f0.txt")).unwrap());
        assert_ne!(
            granted(&worktree.join("d0/f0.txt"), &a).unwrap() & FILE_WRITE_DATA,
            0
        );
        assert!(is_low(&b.low[1]).unwrap());
        // Un dossier ordinaire : lu, pas écrit.
        let plain = s.0.join("projet");
        let g = granted(&plain, &a).unwrap();
        assert!(
            g & FILE_READ_DATA != 0 && g & FILE_WRITE_DATA == 0,
            "{g:#x}"
        );

        // L'utilisateur garde tout : il lit, écrit, crée, change les droits.
        for p in [
            refused.as_path(),
            inside.as_path(),
            worktree.as_path(),
            &data.join("state.json"),
        ] {
            let g = granted(p, &u).unwrap();
            assert_eq!(
                g & (FILE_READ_DATA | FILE_WRITE_DATA | WRITE_DAC),
                FILE_READ_DATA | FILE_WRITE_DATA | WRITE_DAC,
                "{}: {g:#x}",
                p.display()
            );
        }
        assert_eq!(std::fs::read_to_string(&inside).unwrap(), "secret");
        std::fs::write(&inside, "changé").unwrap();
        std::fs::create_dir(refused.join("neuf")).unwrap();

        // Le registre dit ce qui est posé, et une seconde pose ne change rien ni n'y ajoute.
        let reg = Register::load(&register).unwrap();
        let lines = reg.posed.len();
        assert!(reg
            .posed
            .iter()
            .any(|p| matches!(p, Posed::Deny { path, owner_rights: true, .. } if path == refused)));
        assert!(reg
            .posed
            .iter()
            .any(|p| matches!(p, Posed::Read { path, .. } if *path == data.join("mcp/ag.json"))));
        assert!(reg
            .posed
            .iter()
            .any(|p| matches!(p, Posed::Low { path, was: None, .. } if path == worktree)));
        let before = sddl(refused).unwrap();
        let again = pose(&b, &register, &mut |_| {}).unwrap();
        assert!(again.changed.is_empty(), "{again:#?}");
        assert_eq!(sddl(refused).unwrap(), before);
        assert_eq!(Register::load(&register).unwrap().posed.len(), lines);
    }

    /// Sans `OWNER RIGHTS`, un agent propriétaire (le SID de l'utilisateur) d'un dossier « bas » d'un autre ensemble en
    /// réécrit le DACL : Windows donne `WRITE_DAC` au propriétaire avant toute ACE de refus. Avec elle, non.
    #[test]
    fn without_owner_rights_a_low_folder_s_owner_would_lift_its_rule() {
        let s = Scratch::new("owner");
        to_the_user(&s.0);
        let sid = set_sid("projet-709-owner", true);
        let set = Sid::parse(&sid).unwrap();
        let a = agent(&sid);
        let u = user();
        let worktree = s.0.join("worktree-d-un-autre");
        tree(&worktree, 3);
        label_low(&worktree, &mut |_| {}).unwrap();
        // Le refus seul, comme une ACE posée sans `OWNER RIGHTS`.
        let plain = s.0.join("sans-owner-rights");
        tree(&plain, 3);
        label_low(&plain, &mut |_| {}).unwrap();
        {
            let d = Descriptor::read(&plain, DACL_SECURITY_INFORMATION).unwrap();
            let new = with_entries(
                d.dacl(),
                &[entry(
                    &set,
                    DENY_MASK,
                    DENY_ACCESS,
                    OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE,
                )],
            )
            .unwrap();
            tree_set(
                &plain,
                DACL_SECURITY_INFORMATION,
                new.0 as *const ACL,
                std::ptr::null(),
                10,
                &mut |_| {},
            )
            .unwrap();
        }
        let g = granted(&plain, &a).unwrap();
        assert_ne!(g & WRITE_DAC, 0, "l'échappée par le propriétaire : {g:#x}");
        assert_eq!(g & FILE_READ_DATA, 0);
        // La règle d'Escouade : rien.
        let applied = deny(&worktree, &set, Scope::Tree, &u, Some(&a), &mut |_| {}).unwrap();
        assert!(applied.changed && applied.owner_rights);
        assert_eq!(granted(&worktree, &a).unwrap(), 0);
        assert_eq!(granted(&worktree.join("d0/f0.txt"), &a).unwrap(), 0);
        // L'utilisateur, propriétaire, garde tout.
        assert_ne!(granted(&worktree, &u).unwrap() & WRITE_DAC, 0);
    }

    #[test]
    fn a_rule_that_would_close_the_folder_to_the_user_is_never_set() {
        let s = Scratch::new("user");
        let dir = s.0.join("dossier");
        tree(&dir, 4);
        let before = sddl(&dir).unwrap();
        let u = user();
        // Le SID de l'utilisateur comme s'il était celui d'un ensemble : la règle le fermerait.
        let me = current_user().unwrap();
        let r = deny(&dir, &me, Scope::Tree, &u, None, &mut |_| {}).unwrap_err();
        assert!(
            matches!(&r, Reason::AceRefused { error } if error.contains("close the folder to the user")),
            "{r:?}"
        );
        assert_eq!(sddl(&dir).unwrap(), before);
        assert_eq!(
            std::fs::read_to_string(dir.join("d0/f0.txt")).unwrap(),
            "secret"
        );
        // Le jugement d'avant la pose, seul : le descripteur qu'elle donnerait fermerait le dossier à l'utilisateur.
        let d = Descriptor::read(
            &dir,
            OWNER_SECURITY_INFORMATION
                | GROUP_SECURITY_INFORMATION
                | DACL_SECURITY_INFORMATION
                | LABEL_SECURITY_INFORMATION,
        )
        .unwrap();
        let oi_ci = OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE;
        let owner = Sid::parse(OWNER_RIGHTS).unwrap();
        let new = with_entries(
            d.dacl(),
            &[
                entry(&me, DENY_MASK, DENY_ACCESS, oi_ci),
                entry(&owner, FULL_CONTROL, GRANT_ACCESS, oi_ci),
            ],
        )
        .unwrap();
        assert_ne!(granted(&dir, &u).unwrap() & FILE_READ_DATA, 0);
        assert_eq!(
            granted_with(&d, new.0 as *mut ACL, &u).unwrap() & (FILE_READ_DATA | WRITE_DAC),
            0
        );
        assert!(token_holds(&u, &me).unwrap());
        assert!(!token_holds(&u, &Sid::parse(PUBLIC_SID).unwrap()).unwrap());
        assert_eq!(sddl(&dir).unwrap(), before);
        // `pose` refuse tout SID qui n'est pas celui d'un ensemble, avant de rien toucher.
        let b = Barrier {
            sid: me.to_string(),
            deny: vec![Deny {
                path: dir.clone(),
                scope: Scope::Tree,
                make: false,
            }],
            ..Barrier::default()
        };
        let register = s.0.join("posed.json");
        assert!(pose(&b, &register, &mut |_| {}).is_err());
        assert_eq!(sddl(&dir).unwrap(), before);
        assert!(!register.exists());
    }

    #[test]
    fn a_rule_windows_refuses_stops_the_launch_with_its_reason() {
        let s = Scratch::new("refused");
        let dir = s.0.join("sans-droit");
        std::fs::create_dir_all(&dir).unwrap();
        // L'utilisateur y lit et écrit, mais n'en change pas les droits : `OWNER RIGHTS` en lecture seule.
        let me = current_user().unwrap();
        let sddl_text = format!("D:P(A;OICI;0x1301bf;;;{me})(A;OICI;FR;;;OW)");
        let w: Vec<u16> = std::ffi::OsStr::new(&sddl_text)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: `w` est terminé par un zéro ; `sd` est libéré par `Local`.
        unsafe {
            assert_ne!(
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    w.as_ptr(),
                    1,
                    &mut sd,
                    std::ptr::null_mut()
                ),
                0
            );
        }
        let d = Descriptor { sd: Local(sd) };
        tree_set(
            &dir,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            d.dacl() as *const ACL,
            std::ptr::null(),
            1,
            &mut |_| {},
        )
        .unwrap();
        let before = sddl(&dir).unwrap();
        let b = Barrier {
            sid: set_sid("projet-709-refus", true),
            deny: vec![Deny {
                path: dir.clone(),
                scope: Scope::Tree,
                make: false,
            }],
            ..Barrier::default()
        };
        let r = pose(&b, &s.0.join("posed.json"), &mut |_| {}).unwrap_err();
        assert_eq!(r.path, dir);
        assert!(matches!(r.reason, Reason::AceRefused { .. }), "{r:?}");
        let msg = r.message_in(Lang::Fr);
        assert!(
            msg.contains("Windows refuse") && msg.contains("retire « Projet privé »"),
            "{msg}"
        );
        assert_eq!(sddl(&dir).unwrap(), before);
        // Le test retire son dossier : l'effacer reste permis.
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn a_folder_whose_volume_can_t_hold_the_barrier_is_refused_before_anything_is_set() {
        let s = Scratch::new("volume");
        assert_eq!(check_volume(&s.0), Ok(()));
        // Un chemin qui n'est sur aucun volume de ce poste : refusé, et rien n'est posé ailleurs.
        let kept = s.0.join("projet");
        tree(&kept, 2);
        let before = sddl(&kept).unwrap();
        let nowhere = (b'D'..=b'Z')
            .map(|l| PathBuf::from(format!("{}:\\esc709\\projet", l as char)))
            .find(|p| p.ancestors().last().is_some_and(|r| !r.exists()))
            .expect("a free drive letter");
        let b = Barrier {
            sid: PUBLIC_SID.into(),
            deny: vec![
                Deny {
                    path: kept.clone(),
                    scope: Scope::Tree,
                    make: false,
                },
                Deny {
                    path: nowhere.clone(),
                    scope: Scope::Tree,
                    make: false,
                },
            ],
            ..Barrier::default()
        };
        let r = pose(&b, &s.0.join("posed.json"), &mut |_| {}).unwrap_err();
        assert_eq!(r.path, nowhere);
        assert!(matches!(r.reason, Reason::Unreadable { .. }), "{r:?}");
        assert_eq!(sddl(&kept).unwrap(), before);
        // Un dossier d'un autre propriétaire (lu seulement) : refusé.
        let windir =
            PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()));
        let me = current_user().unwrap();
        assert!(matches!(
            check_owner(&windir, &me),
            Err(Reason::OtherOwner { .. })
        ));
    }

    /// ESC-82 : un dossier au groupe Administrateurs. Élevé (le groupe actif, comme sur le runner de la CI), il tient la
    /// barrière quand le jeton filtré peut la retirer, et l'agent reste refusé ; non élevé, le refus le dit. « Prendre
    /// la propriété » le rend à l'utilisateur.
    #[test]
    fn a_folder_of_the_administrators_group_holds_the_barrier_only_when_the_group_is_active() {
        let s = Scratch::new("admins-owner");
        to_the_user(&s.0);
        let me = current_user().unwrap();
        let admins = Sid::parse(crate::barrier::ADMINS).unwrap();
        let sid = set_sid("projet-82-admins", true);
        let b = barrier(&s, &sid);
        let refused = b.deny[0].path.clone();
        if !admins_active() {
            // Le poste n'est pas élevé : le groupe ne peut pas être fait propriétaire ici (« refus seulement »).
            assert!(set_owner(&refused, &admins).is_err());
            assert_eq!(check_owner(&refused, &me), Ok(()));
            // Un vrai dossier du groupe, s'il y en a un sur le poste, est refusé avec le texte juste.
            if let Some(theirs) = [r"C:\MSI", r"C:\SQL2022"]
                .iter()
                .map(Path::new)
                .find(|p| owner_of(p).as_deref() == Some(crate::barrier::ADMINS))
            {
                assert_eq!(
                    check_owner(theirs, &me),
                    Err(Reason::AdminsOwner { active: false })
                );
            }
            return;
        }
        set_owner(&refused, &admins).unwrap();
        assert_eq!(owner_of(&refused).as_deref(), Some(crate::barrier::ADMINS));
        // L'utilisateur a le contrôle total par son ACE : le jeton filtré pourra retirer la règle.
        assert_eq!(check_owner(&refused, &me), Ok(()));
        pose(&b, &s.0.join("posed.json"), &mut |_| {}).unwrap();
        let g = granted(&refused, &agent(&sid)).unwrap();
        assert_eq!(g & (FILE_READ_DATA | WRITE_DAC), 0, "{g:#x}");
        assert_eq!(
            granted(&refused.join("d0/f0.txt"), &agent(&sid)).unwrap() & FILE_READ_DATA,
            0
        );
        // « Prendre la propriété » : le haut revient à l'utilisateur, le DACL reste.
        let dacl = sddl(&refused).unwrap();
        take_ownership(&refused).unwrap();
        assert_eq!(owner_of(&refused), Some(me.to_string()));
        assert_eq!(sddl(&refused).unwrap(), dacl);
    }

    /// Le propriétaire de `path`, en texte.
    fn owner_of(path: &Path) -> Option<String> {
        Descriptor::read(path, OWNER_SECURITY_INFORMATION)
            .ok()?
            .owner()
            .map(|o| o.to_string())
    }

    #[test]
    fn take_ownership_refuses_a_folder_of_another_account() {
        let windir =
            PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()));
        assert!(take_ownership(&windir).is_err());
        let s = Scratch::new("own-already");
        take_ownership(&s.0).unwrap();
    }

    /// ESC-87 : écrire le propriétaire d'un dossier sous la barrière laisse son DACL tel quel, l'ACE `OWNER RIGHTS`
    /// en `OICI`. Windows rend « héritage seul » les ACE `OWNER RIGHTS` non héritées d'un objet dont on écrit le
    /// propriétaire, même quand c'est le même : reposer l'utilisateur, sans élévation, passe par le même chemin que
    /// « Prendre la propriété » (du groupe Administrateurs à l'utilisateur, qui demande une session élevée : voir
    /// `a_folder_of_the_administrators_group_holds_the_barrier_only_when_the_group_is_active`).
    #[test]
    fn writing_the_owner_of_a_fenced_folder_keeps_its_dacl() {
        use crate::barrier::retire_tests::raw_dacl;
        let s = Scratch::new("owner-keeps-dacl");
        let me = current_user().unwrap();
        let sid = set_sid("projet-87-proprietaire", true);
        let b = barrier(&s, &sid);
        let refused = b.deny[0].path.clone();
        // Un sous-dossier à l'héritage coupé : la pose lui donne sa propre règle.
        let cut = refused.join("coupe");
        std::fs::create_dir_all(&cut).unwrap();
        std::fs::write(cut.join("x.txt"), "secret").unwrap();
        raw_dacl(&cut, "D:P(A;OICI;FA;;;{me})(A;OICI;FA;;;SY)");
        pose(&b, &s.0.join("posed.json"), &mut |_| {}).unwrap();
        // Les mêmes ACE, écrites telles quelles : un DACL sans auto-héritage (né dans le `TEMP` des runners de
        // GitHub), et un DACL protégé.
        let rule =
            format!("(D;OICI;FA;;;{sid})(A;OICI;FA;;;OW)(A;OICI;FA;;;{{me}})(A;OICI;FA;;;SY)");
        let (old, cut_raw) = (s.0.join("ancien"), s.0.join("protege"));
        for (dir, text) in [
            (&old, format!("D:{rule}")),
            (&cut_raw, format!("D:P{rule}")),
        ] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("x.txt"), "secret").unwrap();
            raw_dacl(dir, &text);
        }
        let paths = [
            refused.clone(),
            refused.join("d0"),
            refused.join("d0/f0.txt"),
            cut.clone(),
            cut.join("x.txt"),
            old.clone(),
            cut_raw.clone(),
        ];
        // Le DACL tel que MARTA le dit (`sddl`, ce que compare le test du groupe Administrateurs) et tel qu'il est
        // stocké (`stored_sddl`, ses drapeaux vrais : MARTA dit « P » un DACL sans auto-héritage).
        let read = || -> Vec<(String, String)> {
            paths
                .iter()
                .map(|p| (sddl(p).unwrap(), stored_sddl(p).unwrap()))
                .collect()
        };
        let before = read();
        let flags: Vec<&str> = [0, 3, 5, 6]
            .iter()
            .map(|&i| before[i].1.split('(').next().unwrap())
            .collect();
        assert_eq!(flags, ["D:AI", "D:PAI", "D:", "D:P"], "{before:#?}");
        for dir in [&refused, &cut, &old, &cut_raw] {
            set_owner(dir, &me).unwrap();
        }
        assert_eq!(read(), before);
        for dir in [&refused, &cut, &old, &cut_raw] {
            assert_eq!(owner_of(dir), Some(me.to_string()));
            assert!(
                aces(dir).unwrap().iter().any(|a| a.sid == OWNER_RIGHTS
                    && a.flags == OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE),
                "{}",
                sddl(dir).unwrap()
            );
        }
        // L'agent reste dehors : il ne lit pas, ni ne change les droits.
        let a = agent(&sid);
        for p in [&refused, &cut] {
            assert_eq!(granted(p, &a).unwrap() & (FILE_READ_DATA | WRITE_DAC), 0);
        }
        // « Prendre la propriété » d'un dossier déjà à l'utilisateur : rien ne change.
        take_ownership(&refused).unwrap();
        assert_eq!(sddl(&refused).unwrap(), before[0].0);
    }

    #[test]
    fn a_subfolder_that_cuts_its_inheritance_gets_its_own_rule() {
        let s = Scratch::new("protected");
        let sid = set_sid("projet-709-protege", true);
        let dir = s.0.join("projet");
        tree(&dir, 3);
        let cut = dir.join("coupe");
        std::fs::create_dir_all(&cut).unwrap();
        std::fs::write(cut.join("x.txt"), "secret").unwrap();
        let me = current_user().unwrap();
        let text = format!("D:P(A;OICI;FA;;;{me})(A;OICI;FA;;;SY)");
        let w: Vec<u16> = std::ffi::OsStr::new(&text)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: `w` est terminé par un zéro ; `sd` est libéré par `Local`.
        unsafe {
            assert_ne!(
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    w.as_ptr(),
                    1,
                    &mut sd,
                    std::ptr::null_mut()
                ),
                0
            );
        }
        let d = Descriptor { sd: Local(sd) };
        tree_set(
            &cut,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            d.dacl() as *const ACL,
            std::ptr::null(),
            2,
            &mut |_| {},
        )
        .unwrap();
        let a = agent(&sid);
        let applied = deny(
            &dir,
            &Sid::parse(&sid).unwrap(),
            Scope::Tree,
            &user(),
            Some(&a),
            &mut |_| {},
        )
        .unwrap();
        assert!(applied.changed);
        assert_eq!(applied.protected, vec![(cut.clone(), true)]);
        assert_eq!(granted(&cut.join("x.txt"), &a).unwrap(), 0);
        // Ce qui est dessous, pas seulement le dossier sondé par la pose.
        assert_eq!(granted(&dir.join("d0/f0.txt"), &a).unwrap(), 0);
        assert_eq!(
            std::fs::read_to_string(cut.join("x.txt")).unwrap(),
            "secret"
        );
    }

    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, DENY_ACCESS, GRANT_ACCESS,
    };
    use windows_sys::Win32::Security::{
        ACL, DACL_SECURITY_INFORMATION, GROUP_SECURITY_INFORMATION, LABEL_SECURITY_INFORMATION,
        OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    };
}
