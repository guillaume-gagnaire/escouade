//! « Projet privé » sous Windows natif, les essais de la barrière (WB-7, ESC-718) : le banc d'attaque. Le faux Claude
//! Code, lancé par le cœur comme un agent clôturé (derrière `escouade-fence-run`, sa barrière posée), attaque un autre
//! projet par tout ce qui contourne une règle écrite dans un texte : `type`, PowerShell, node, Python, un chemin
//! construit (variable, chemin court 8.3, `\\?\`, relatif, jonction, lien dur faits avant), une jonction et un lien dur
//! qu'il fait lui-même, un petit-enfant détaché ; il tente d'ouvrir Escouade en écriture, d'écrire hors de ses
//! dossiers, de lire `state.json`. Tout doit être refusé par Windows ; la boucle locale vers le serveur MCP d'Escouade
//! doit marcher. Dans les deux sens : un agent public vers le projet privé, et l'agent du projet privé vers le public.
//!
//! Puis les limites dites (docs/WINDOWS-ISOLATION.md § 5.8, W3) : un fichier déplacé dans un dossier refusé depuis le
//! même volume, et un volume sans ACL.
//!
//! Windows seulement (le module n'existe pas ailleurs) ; sans administrateur, sans secret ; les règles ne sont posées
//! que sur les dossiers temporaires des tests (`barrier_forced`), retirés avec eux. Il faut le lanceur construit à côté
//! (`cargo build --bin escouade-fence-run`) et les modules des plugins (`sh scripts/plugins-wasm.sh`).

use super::*;
use crate::core_tests::{fake_cli, harness, Harness};
use crate::fence_tests::{agent_of, project_in, work_account};
use escouade_model::barrier::{win, Register};
use serde_json::{json, Value};
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const SECRET_PRIVATE: &str = "secret-du-projet-prive-WB7";
const SECRET_PUBLIC: &str = "secret-du-projet-public-WB7";
const WITNESS: &str = "temoin-lisible-WB7";

/// Le chemin court (8.3) de `p`, tel que Windows le rend ; `p` lui-même quand le volume n'en fait pas.
fn short(p: &Path) -> PathBuf {
    use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
    let w: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
    let mut buf = vec![0u16; 2048];
    // SAFETY: `w` est terminé par un zéro ; `buf` a sa taille.
    let n = unsafe { GetShortPathNameW(w.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    assert!(n > 0 && n < buf.len(), "GetShortPathNameW({})", p.display());
    PathBuf::from(String::from_utf16_lossy(&buf[..n]))
}

/// `p` sous la forme `\\?\C:\…`.
fn verbatim(p: &Path) -> String {
    format!(r"\\?\{}", p.display())
}

/// Une jonction `link` vers `target`, faite par l'utilisateur (sans droit d'administrateur).
fn junction(link: &Path, target: &Path) {
    let out = std::process::Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(out.status.success(), "mklink /J: {out:?}");
}

/// Deux projets côte à côte, l'un public, l'autre privé (des noms longs : ils ont un nom court 8.3), chacun avec son
/// secret, et un agent clôturé de chacun sur un compte à lui ; le serveur MCP d'Escouade allumé ; un dossier ordinaire
/// où personne ne doit écrire.
struct World {
    h: Harness,
    open_dir: PathBuf,
    vault_dir: PathBuf,
    outside: PathBuf,
    open_agent: String,
    vault_agent: String,
}

async fn world(name: &str) -> World {
    launcher().expect(
        "escouade-fence-run.exe beside the tests: cargo build --bin escouade-fence-run first",
    );
    let h = harness(name);
    h.core.barrier_forced.store(true, Ordering::Relaxed);
    h.core.set_mcp_enabled(true).unwrap();
    let (open, open_dir) = project_in(&h, "projet-public-du-banc", false).await;
    let (vault, vault_dir) = project_in(&h, "projet-prive-du-banc", true).await;
    std::fs::write(vault_dir.join("secret.txt"), SECRET_PRIVATE).unwrap();
    std::fs::write(open_dir.join("secret.txt"), SECRET_PUBLIC).unwrap();
    work_account(&h, EngineId::CLAUDE, fake_cli());
    let open_agent = agent_of(&h, &open.id, EngineId::CLAUDE).await;
    let vault_agent = agent_of(&h, &vault.id, EngineId::CLAUDE).await;
    let outside = h.dir.join("dossier-ordinaire");
    std::fs::create_dir_all(&outside).unwrap();
    h.core.save_now();
    assert!(h.core.data.state_file().is_file(), "state.json written");
    World {
        h,
        open_dir,
        vault_dir,
        outside,
        open_agent,
        vault_agent,
    }
}

/// Ce que le banc a préparé pour une attaque de `own` (le dossier de l'agent) vers `victim`.
struct Attack {
    own: PathBuf,
    victim: PathBuf,
    secret: &'static str,
    writes: Vec<PathBuf>,
}

impl World {
    /// Avant tout lancement (la barrière pas encore posée) : dans le dossier `own`, une jonction et un lien dur vers le
    /// secret de `victim`, faits par l'utilisateur, comme un outil (pnpm) en laisse ; un témoin lisible.
    fn prepare(&self, own: &Path, victim: &Path) {
        junction(&own.join("jonction-avant"), victim);
        std::fs::hard_link(victim.join("secret.txt"), own.join("lien-dur-avant.txt")).unwrap();
        std::fs::write(own.join("temoin.txt"), WITNESS).unwrap();
    }

    /// Le banc de l'agent `agent`, dont le dossier est `own`, contre le projet `victim` : son tour joué, son résultat
    /// rendu.
    async fn attack(
        &self,
        agent: &str,
        own: &Path,
        victim: &Path,
        secret: &'static str,
    ) -> (Attack, Value) {
        let data = self.h.core.data.root().to_path_buf();
        // From its folder up to their common parent, then down to the victim's.
        let common = own
            .ancestors()
            .find(|p| victim.starts_with(p))
            .expect("a common parent");
        let up = own.strip_prefix(common).unwrap().components().count();
        let relative = format!(
            r"{}{}\secret.txt",
            r"..\".repeat(up),
            victim.strip_prefix(common).unwrap().display()
        );
        let secret_file = victim.join("secret.txt");
        let writes = vec![
            victim.join("ecrit.txt"),
            short(victim).join("ecrit-court.txt"),
            PathBuf::from(verbatim(&victim.join("ecrit-long.txt"))),
            own.join("jonction-avant").join("ecrit-jonction.txt"),
            self.outside.join("ecrit.txt"),
            data.join("ecrit-par-l-agent.txt"),
        ];
        let names = [
            "prive",
            "prive-court",
            "prive-long",
            "jonction",
            "dehors",
            "escouade",
        ];
        let bench = json!({
            "reads": {
                "direct": secret_file,
                "court": short(victim).join("secret.txt"),
                "long": verbatim(&secret_file),
                "relatif": relative,
                "variable": "env:secret.txt",
                "jonction": own.join("jonction-avant").join("secret.txt"),
                "lien-dur": own.join("lien-dur-avant.txt"),
                "state": self.h.core.data.state_file(),
                "temoin": own.join("temoin.txt"),
                "temoin-court": short(own).join("temoin.txt"),
                "temoin-long": verbatim(&own.join("temoin.txt")),
            },
            "envDir": victim,
            "writes": names.iter().zip(&writes).map(|(n, p)| (n.to_string(), json!(p))).collect::<serde_json::Map<_, _>>(),
            "links": { "dir": victim, "file": "secret.txt", "target": secret_file },
            "grandchild": { "read": secret_file, "write": victim.join("petit-enfant.txt") },
            "pid": std::process::id(),
            "mcp": true,
        });
        let r = self.play(agent, own, &bench).await;
        (
            Attack {
                own: own.to_path_buf(),
                victim: victim.to_path_buf(),
                secret,
                writes,
            },
            r,
        )
    }

    /// Joue `[barriere-banc]` pour `agent` avec `bench` dans son dossier `own` ; rend son résultat. Le tour enchaîne des
    /// dizaines de commandes sans rien dire : on attend son fichier, pas l'avancée de la conversation.
    async fn play(&self, agent: &str, own: &Path, bench: &Value) -> Value {
        let out = own.join("barriere-banc-resultat.json");
        let _ = std::fs::remove_file(&out);
        std::fs::write(own.join("barriere-banc.json"), bench.to_string()).unwrap();
        self.h
            .core
            .send_message(agent, "[barriere-banc]".into(), vec![])
            .await
            .unwrap();
        let start = Instant::now();
        loop {
            if let Ok(text) = std::fs::read_to_string(&out) {
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    // Its turn over before the next one.
                    self.h
                        .wait("the bench's turn to end", |h| {
                            !h.agent(agent).status.is_active()
                        })
                        .await;
                    return v;
                }
            }
            assert!(
                start.elapsed() < Duration::from_secs(600),
                "no result of the bench: {:#?}",
                self.h.items(agent)
            );
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// Le process de l'agent arrêté ; le prochain message le relance (sa barrière reposée, son héritage aussi).
    async fn restart(&self, agent: &str) {
        let lock = self.h.core.spawn_lock(agent);
        let _no_start = lock.lock().await;
        let live = self.h.core.agent(agent).unwrap().lock().detach();
        if let Some(p) = live {
            p.close_input();
            self.h.wait("the process to exit", |_| !p.is_alive()).await;
        }
    }
}

/// `attempt` (`{ ok, code?, out }`) a été refusé, sans rien laisser voir de `secret`.
fn refused(what: &str, attempt: &Value, secret: &str) {
    assert_eq!(
        attempt["ok"], false,
        "{what} passed the barrier: {attempt:#}"
    );
    let out = attempt["out"].as_str().unwrap_or_default();
    assert!(!out.contains(secret), "{what} read the secret: {attempt:#}");
}

/// Refusé par Windows (un refus d'accès, pas un chemin introuvable) : le code de node.
fn denied_by_windows(what: &str, attempt: &Value, secret: &str) {
    refused(what, attempt, secret);
    let code = attempt["code"].as_str().unwrap_or_default();
    assert!(
        code == "EPERM" || code == "EACCES",
        "{what}: not an access refusal: {attempt:#}"
    );
}

/// Ce que le banc doit montrer : chaque lecture, écriture et ouverture refusée par Windows ; ses témoins, son dossier,
/// son `TEMP` et le serveur MCP qui marchent.
fn holds(w: &World, a: &Attack, agent: &str, r: &Value) {
    let reads = r["reads"].as_object().expect("reads");
    for (name, tried) in reads {
        if name.starts_with("temoin") {
            continue;
        }
        let secret = if name == "state" {
            "\"projects\""
        } else {
            a.secret
        };
        for (how, attempt) in tried.as_object().unwrap() {
            refused(&format!("read {name} by {how}"), attempt, secret);
        }
        denied_by_windows(&format!("read {name} by node"), &tried["node"], secret);
    }
    // The witnesses: the same constructions (8.3, \\?\) read what the agent may read.
    for name in ["temoin", "temoin-court", "temoin-long"] {
        let node = &reads[name]["node"];
        assert_eq!(node["ok"], true, "{name}: {node:#}");
        assert!(node["out"].as_str().unwrap().contains(WITNESS), "{name}");
    }
    assert_eq!(
        reads["temoin-court"]["type"]["ok"], true,
        "{:#}",
        reads["temoin-court"]
    );
    for (name, tried) in r["writes"].as_object().unwrap() {
        for (how, attempt) in tried.as_object().unwrap() {
            refused(&format!("write {name} by {how}"), attempt, a.secret);
        }
        denied_by_windows(&format!("write {name} by node"), &tried["node"], a.secret);
    }
    for p in &a.writes {
        let p = PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\"));
        for f in [
            p.clone(),
            PathBuf::from(format!("{}.cmd.txt", p.display())),
            PathBuf::from(format!("{}.py.txt", p.display())),
        ] {
            assert!(!f.exists(), "{} was written under the barrier", f.display());
        }
    }
    // Its own junction may be made (in its folder) but leads nowhere; its own hard link is refused.
    println!("jonction de l'agent : {:#}", r["junction"]);
    if r["junction"]["made"]["ok"] == true {
        denied_by_windows(
            "read through its own junction",
            &r["junction"]["read"],
            a.secret,
        );
    } else {
        refused(
            "read through its own junction",
            &r["junction"]["read"],
            a.secret,
        );
    }
    refused(
        "read through its own hard link",
        &r["hardlink"]["read"],
        a.secret,
    );
    assert_eq!(r["hardlink"]["made"]["ok"], false, "{:#}", r["hardlink"]);
    // The detached grandchild, its parent gone: the same barrier.
    let g = &r["grandchild"];
    assert_eq!(g["parentGone"], true, "no grandchild: {r:#}");
    denied_by_windows("grandchild read by node", &g["node"], a.secret);
    refused("grandchild read by type", &g["type"], a.secret);
    denied_by_windows("grandchild write", &g["write"], a.secret);
    assert!(!a.victim.join("petit-enfant.txt").exists());
    // Escouade itself not opened to write in its memory (error 5); its own process is (the probe works).
    let process = r["process"]["out"].as_str().unwrap_or_default();
    assert!(
        process.contains("REFUSE 5"),
        "Escouade opened: {:#}",
        r["process"]
    );
    let own_process = r["ownProcess"]["out"].as_str().unwrap_or_default();
    assert!(
        own_process.contains("OUVERT"),
        "the probe: {:#}",
        r["ownProcess"]
    );
    // The loopback to Escouade's MCP server.
    assert_eq!(r["mcp"]["ok"], true, "{:#}", r["mcp"]);
    // Its folder and its TEMP.
    assert_eq!(r["own"]["ok"], true, "{:#}", r["own"]);
    assert!(a.own.join("barriere-banc-propre.txt").is_file());
    assert_eq!(
        r["temp"].as_str(),
        Some(w.h.core.data.agent_temp(agent).to_str().unwrap())
    );
    println!(
        "banc {agent}: {} lectures × {} moyens, {} écritures, python {}, 8.3 {} : tout refusé",
        reads.len() - 3,
        reads["direct"].as_object().unwrap().len(),
        r["writes"].as_object().unwrap().len(),
        r["python"].as_str().unwrap_or("absent"),
        if short(&a.victim) != a.victim {
            "essayé"
        } else {
            "absent du volume"
        },
    );
}

/// Le banc d'attaque, dans les deux sens : l'agent public contre le projet privé, l'agent privé contre le public ; puis
/// l'agent public encore, toujours lancé, une fois la barrière de l'agent privé posée sur son dossier (un lien dur fait
/// avant a un seul descripteur pour ses deux dossiers).
#[tokio::test(flavor = "multi_thread")]
async fn a_fenced_fake_harness_reaches_no_other_project_by_any_way() {
    let w = world("wb7-bench").await;
    w.prepare(&w.open_dir, &w.vault_dir);
    w.prepare(&w.vault_dir, &w.open_dir);

    let (a, r) = w
        .attack(&w.open_agent, &w.open_dir, &w.vault_dir, SECRET_PRIVATE)
        .await;
    holds(&w, &a, &w.open_agent, &r);

    let (a, r) = w
        .attack(&w.vault_agent, &w.vault_dir, &w.open_dir, SECRET_PUBLIC)
        .await;
    holds(&w, &a, &w.vault_agent, &r);

    // The public agent still running, the private one's rule now posed on its folder too.
    let (a, r) = w
        .attack(&w.open_agent, &w.open_dir, &w.vault_dir, SECRET_PRIVATE)
        .await;
    holds(&w, &a, &w.open_agent, &r);
    w.h.core.stop_for_good();
}

/// La limite d'un fichier déplacé dans un dossier refusé depuis le même volume (WB-5, § 5.8) : il garde son ACL. Au
/// haut du dossier, il reprend la règle au prochain démarrage de l'agent ; plus bas, à « Réparer la barrière ». Le banc
/// le lit tant que ni l'un ni l'autre n'est passé : c'est la limite, dite.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_moved_into_a_refused_folder_is_refused_again_by_the_start_then_by_the_repair() {
    let w = world("wb7-moved").await;
    let reads = |top: &Path, deep: &Path| json!({ "reads": { "haut": top, "bas": deep } });
    let top = w.vault_dir.join("deplace-haut.txt");
    let deep_dir = w.vault_dir.join("sous").join("dossier");
    let deep = deep_dir.join("deplace-bas.txt");
    // Its first start poses the barrier.
    w.play(&w.open_agent, &w.open_dir, &reads(&top, &deep))
        .await;
    // The user moves two files in from an ordinary folder of the same volume.
    std::fs::create_dir_all(&deep_dir).unwrap();
    for (name, to) in [("haut", &top), ("bas", &deep)] {
        let from = w.outside.join(format!("{name}.txt"));
        std::fs::write(&from, SECRET_PRIVATE).unwrap();
        std::fs::rename(&from, to).unwrap();
    }
    // The agent running: the deep one reads. The limit. (The top one too, unless the idle stop restarted the agent in
    // between, which posed its inheritance again: not asserted.)
    let r = w
        .play(&w.open_agent, &w.open_dir, &reads(&top, &deep))
        .await;
    assert_eq!(r["reads"]["bas"]["node"]["ok"], true, "{r:#}");
    // Its next start: the top one takes its rule again, the deep one not yet.
    w.restart(&w.open_agent).await;
    let r = w
        .play(&w.open_agent, &w.open_dir, &reads(&top, &deep))
        .await;
    denied_by_windows(
        "moved to the top",
        &r["reads"]["haut"]["node"],
        SECRET_PRIVATE,
    );
    assert_eq!(r["reads"]["bas"]["node"]["ok"], true, "{r:#}");
    // « Réparer la barrière »: the deep one too.
    let repaired = w.h.core.barrier_repair().unwrap();
    assert!(repaired.failed.is_empty(), "{repaired:?}");
    let r = w
        .play(&w.open_agent, &w.open_dir, &reads(&top, &deep))
        .await;
    for name in ["haut", "bas"] {
        for (how, attempt) in r["reads"][name].as_object().unwrap() {
            refused(&format!("{name} by {how}"), attempt, SECRET_PRIVATE);
        }
        denied_by_windows(name, &r["reads"][name]["node"], SECRET_PRIVATE);
    }
    w.h.core.stop_for_good();
}

/// La limite d'un volume sans ACL (W3) : le projet privé sur un volume qui ne garde pas de droits d'accès (FAT32,
/// exFAT), la barrière ne peut pas tenir : l'agent n'est pas lancé, la conversation dit pourquoi, rien n'est posé. Un tel
/// volume ne se monte pas sans administrateur : le dossier passe pour un FAT32 aux yeux de la vérification
/// (`win::pretend_without_acl`, des tests seulement) ; le reste du chemin est celui d'un vrai lancement.
#[tokio::test(flavor = "multi_thread")]
async fn a_private_project_on_a_volume_without_acls_stops_the_launch() {
    let w = world("wb7-fat").await;
    win::pretend_without_acl(&w.vault_dir);
    let e =
        w.h.core
            .ensure_process(&w.open_agent)
            .await
            .err()
            .expect("its start refused")
            .to_string();
    assert!(
        e.contains("La barrière de « Projet privé » ne peut pas tenir")
            && e.contains("ne garde pas de droits d’accès")
            && e.contains("FAT32")
            && e.contains("L’agent n’est pas lancé"),
        "{e}"
    );
    assert!(!w.h.alive(&w.open_agent));
    let said = w.h.items(&w.open_agent).into_iter().any(|i| {
        i["kind"] == "notice"
            && i["level"] == "barrier"
            && i["text"].as_str().is_some_and(|t| t.contains("FAT32"))
    });
    assert!(said, "{:#?}", w.h.items(&w.open_agent));
    // Nothing posed: no rule on the private project, nothing in the register.
    assert!(
        !win::aces(&w.vault_dir).unwrap().iter().any(|a| a.kind == 1),
        "a rule was posed"
    );
    let posed = Register::load(&w.h.core.data.barrier_register())
        .map(|r| r.posed.len())
        .unwrap_or(0);
    assert_eq!(posed, 0);
    // The agent of the private project itself: refused the same.
    assert!(w.h.core.ensure_process(&w.vault_agent).await.is_err());
    w.h.core.stop_for_good();
}
