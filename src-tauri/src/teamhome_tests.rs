//! « Ramener en local » (MT-0): each kind of content brought back (the tickets with their ids, the spec, the decisions and
//! the documents of the team's copy, the memory with its provenance), the Kanban made local, nothing written to the
//! server (it is out of reach during the gesture, and a teammate reads nothing new after it), and the gesture played
//! again without a double. Against the real `escouade-team-server` (protocol 1).

use super::*;
use crate::memory::Kind;
use crate::model::TeamTicket;
use crate::teamboard::tests::{draft, find, read};
use crate::teammemory::{AgentOf, Provenance, Writer};
use crate::teamshare::tests::{remote, two, with_files, ORIGIN};
use crate::teamshare::ShareChoice;
use escouade_team::crypto::ProjectId;

fn entry(name: &str, agent: bool) -> Entry {
    // Its order in the journal is private: a default entry, filled.
    let mut e = Entry::default();
    e.id = "00".repeat(16);
    e.name = name.into();
    e.description = format!("À propos de {name}");
    e.kind = Kind::Feedback;
    e.body = "Nourrir les licornes avant les tests.".into();
    e.provenance = Provenance {
        member: "aa".repeat(16),
        device: "bb".repeat(16),
        name: "Alice Martin".into(),
        at: 1_796_664_733_662,
        by: if agent { "agent" } else { "hand" }.into(),
        agent: agent.then(|| AgentOf {
            name: "agent-dem-41".into(),
            ticket: Some("DEM-41".into()),
            harness: "claude".into(),
            model: "claude-opus-5-5".into(),
        }),
        third_party: agent,
        imported: false,
    };
    e.standing = if agent {
        Standing::Proposed
    } else {
        Standing::Accepted
    };
    e
}

#[test]
fn the_id_of_a_ticket_of_the_team_is_kept_or_drawn_the_same_each_time() {
    let object = "0123456789abcdef0123456789abcdef";
    let a = id_of_object(object);
    assert_eq!(a, id_of_object(object), "the same at every pass");
    assert_eq!(a.len(), 8);
    assert!(sharing::plain_id(&a));
    assert_ne!(a, id_of_object("fedcba9876543210fedcba9876543210"));
    // A ticket poured from a file of ESC-190 gets its file's id back.
    let mut files = BTreeMap::new();
    files.insert("k7m2pq9x".to_string(), String::new());
    let from = poured_from(&files);
    let t = Ticket {
        id: "t1".into(),
        team: Some(TeamTicket {
            object: crate::teampour::object_of_file("k7m2pq9x"),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(file_id(&t, &from), "k7m2pq9x");
    // One made on the team's Kanban: drawn from its object.
    let t = Ticket {
        id: "t2".into(),
        team: Some(TeamTicket {
            object: object.into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(file_id(&t, &from), a);
}

#[test]
fn a_memory_comes_back_with_its_provenance_and_once() {
    let dir = tempfile::tempdir().unwrap();
    let mem = dir.path().join(".escouade/memory");
    let entries = vec![entry("a-la-main", false), entry("par-un-agent", true)];
    let (written, same) = write_memories(&mem, &entries, "ACME").unwrap();
    assert_eq!((written, same), (2, 0));
    let hand = memory::read(&mem, "a-la-main").unwrap();
    assert!(
        hand.body.starts_with("Nourrir les licornes"),
        "{}",
        hand.body
    );
    let note = hand.body.lines().last().unwrap();
    assert!(
        note.contains("ACME") && note.contains("Alice Martin"),
        "{note}"
    );
    // Its day (local time).
    assert!(note.contains(" le 2026-12-0"), "{note}");
    let agent = memory::read(&mem, "par-un-agent").unwrap();
    let note = agent.body.lines().last().unwrap();
    for word in ["agent-dem-41", "DEM-41", "claude-opus-5-5", "Alice Martin"] {
        assert!(note.contains(word), "{word} in {note}");
    }
    assert_eq!(agent.description, "À propos de par-un-agent");
    assert!(std::fs::read_to_string(mem.join(memory::INDEX))
        .unwrap()
        .contains("par-un-agent"));
    // Again: nothing written twice.
    assert_eq!(write_memories(&mem, &entries, "ACME").unwrap(), (0, 2));
    assert_eq!(memory::list(&mem).unwrap().len(), 2);
    // A name that would leave the folder is left out.
    let mut bad = entry("x", false);
    bad.name = "../dehors".into();
    assert_eq!(write_memories(&mem, &[bad], "ACME").unwrap(), (0, 0));
    assert!(!dir.path().join(".escouade/dehors.md").exists());
}

#[test]
fn what_is_lost_is_said() {
    let l = lost().join("\n");
    for word in ["historique", "prises", "invitations", "coûts", "Overseer"] {
        assert!(l.contains(word), "{word} in {l}");
    }
}

/// What the server holds of a project, as a teammate reads it: the entries new since Bob's last reading.
async fn new_on_server(w: &crate::teamshare::tests::Two, pid: ProjectId) -> usize {
    let shared = w.bob.team(&w.team).unwrap();
    let mut t = shared.lock().await;
    t.follow(pid).unwrap();
    t.read_project(pid).await.unwrap().entries
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_shared_project_comes_home_whole_and_the_server_is_not_touched() {
    let w = two("home").await;
    let ha = &w.ha;
    remote(&w.pa_path, "origin", ORIGIN);
    with_files(ha, &w.pa.id, &w.pa_path);
    ha.core
        .team_share(&w.pa.id, &w.team, Some(ShareChoice::default()))
        .await
        .unwrap();
    read(ha, &w.pa.id).await;
    // On the team's Kanban: a new ticket, one of the files moved, one this machine keeps for itself.
    let made = ha
        .core
        .ticket_create(&w.pa.id, draft("Le passage", false))
        .await
        .unwrap();
    ha.core
        .ticket_create(&w.pa.id, draft("Rien que moi", true))
        .await
        .unwrap();
    let bail = find(ha, &w.pa.id, "Le bail").unwrap();
    ha.core
        .edit_ticket(&bail.id, |t| {
            t.column = Column::Review;
            Ok(())
        })
        .unwrap();
    read(ha, &w.pa.id).await;
    read(ha, &w.pa.id).await;
    let made = ha.core.ticket(&made.id).unwrap();
    let made_object = made.team.as_ref().unwrap().object.clone();
    assert!(made.team.as_ref().unwrap().keyed, "{made:?}");
    // The memory on the team server, one written by hand.
    ha.core
        .team_docs_choose(&w.pa.id, true, None)
        .await
        .unwrap();
    ha.core
        .team_memory_write(
            &w.pa.id,
            memory::Draft {
                name: "licornes-avant-tests".into(),
                description: "Nourrir les licornes avant les tests".into(),
                kind: Kind::Feedback,
                body: "Toujours.".into(),
            },
            Writer::hand(),
        )
        .await
        .unwrap();
    // The spec, a decision and a document of before Docs B5, in this machine's copy of the team's.
    let copy = ha.core.team_docs_root(&w.pa.id).join(".escouade");
    for (rel, text) in [
        ("spec/produit/regles.md", "# Les règles\n"),
        ("decisions/0001-licornes.md", "# Des licornes\n"),
        ("documents/guide.md", "# Le guide\n"),
    ] {
        let f = copy.join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }
    let p = ha.core.project(&w.pa.id).unwrap();
    let pid = ProjectId(
        crate::teamboard::object_of(p.team_project.as_deref().unwrap())
            .unwrap()
            .0,
    );
    // Everything written before the gesture arrived: the members' outbox, and the project's. The memory's write goes
    // out off the caller (`team_memory_after` spawns the team's sync), so Bob's first reading could pass before it
    // and read it after the gesture (ESC-970): it is sent here, under the team's lock, its arrival then checked.
    {
        let shared = w.alice.team(&w.team).unwrap();
        let mut t = shared.lock().await;
        escouade_team::client::patiently(t.flush_project(pid))
            .await
            .unwrap();
        assert_eq!(t.pending(&pid).unwrap(), 0, "the project's all sent before");
        assert_eq!(t.outbox_len(), 0, "all sent before");
    }
    assert!(
        new_on_server(&w, pid).await > 0,
        "Bob reads the journal once"
    );
    let listed_before = crate::teamshare::tests::listed(&w).await;

    // The confirmation: what is written, what is lost.
    let pv = ha.core.team_home_preview(&w.pa.id).await.unwrap();
    assert_eq!(pv.team_name, "ACME");
    assert_eq!(pv.folder, ".escouade/tickets");
    let mut ids: Vec<&str> = pv.tickets.iter().map(|t| t.id.as_str()).collect();
    ids.sort();
    let mut want = vec!["k7m2pq9x", "r4tz8wn3"];
    let drawn = id_of_object(&made_object);
    want.push(&drawn);
    want.sort();
    assert_eq!(ids, want, "the ids kept");
    assert_eq!(pv.locals, 1);
    assert_eq!(pv.docs.len(), 3, "{:?}", pv.docs);
    assert_eq!(pv.memories.len(), 1);
    assert!(pv.team_key && !pv.nothing && pv.lost.len() >= 5);

    // The server out of reach: the gesture needs nothing of it.
    w.relay_cut();
    let done = ha.core.team_home(&w.pa.id).await.unwrap();
    assert_eq!((done.tickets, done.tickets_same), (3, 0));
    assert_eq!(done.docs.len(), 3);
    assert_eq!((done.memories, done.memories_same), (1, 0));
    assert!(done.team_key);
    // The Kanban is local: the project of no team, its tickets its files'.
    let p = ha.core.project(&w.pa.id).unwrap();
    assert!(p.team.is_none() && p.team_project.is_none());
    assert!(!std::fs::read_to_string(w.pa_path.join(".escouade.yml"))
        .unwrap_or_default()
        .contains(&w.team));
    let dir = w.pa_path.join(sharing::DIR);
    let f = read_file(&dir, "k7m2pq9x").unwrap();
    assert_eq!((f.title.as_str(), f.status), ("Le bail", Column::Review));
    assert!(!sharing::is_frozen(
        &std::fs::read_to_string(dir.join("k7m2pq9x.yml")).unwrap()
    ));
    let f = read_file(&dir, &drawn).unwrap();
    assert_eq!(f.title, "Le passage");
    assert_eq!(f.key, made.key, "its key kept");
    for t in ha
        .core
        .tickets
        .read()
        .iter()
        .filter(|t| t.project_id == w.pa.id)
    {
        assert!(t.team.is_none() && !t.team_local, "{t:?}");
        if t.title == "Rien que moi" {
            assert!(t.shared.is_none(), "it stays on this machine");
        } else {
            // Its file's, written by this machine's user.
            let s = t.shared.as_ref().expect("a ticket of its file");
            assert_eq!(s.author.name, "Alice Martin", "{t:?}");
        }
    }
    assert_eq!(
        std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "yml"))
            .count(),
        3
    );
    // The docs and the memory, in the project's folder.
    let esc = w.pa_path.join(".escouade");
    assert_eq!(
        std::fs::read_to_string(esc.join("spec/produit/regles.md")).unwrap(),
        "# Les règles\n"
    );
    assert!(esc.join("decisions/0001-licornes.md").is_file());
    assert!(esc.join("documents/guide.md").is_file());
    let m = memory::read(&esc.join("memory"), "licornes-avant-tests").unwrap();
    assert!(m.body.starts_with("Toujours."), "{}", m.body);
    assert!(
        m.body.contains("Alice Martin") && m.body.contains("ACME"),
        "{}",
        m.body
    );
    assert_eq!(ha.core.memory_dir(&p), memory::dir_of(&p));
    // Its files read again change nothing.
    ha.core.sync_shared(&w.pa.id);
    assert_eq!(ha.core.ticket(&bail.id).unwrap().column, Column::Review);

    // The server: nothing new in the journal for a teammate, the team's list the same, nothing waiting to go.
    w.relay_restore();
    assert_eq!(
        new_on_server(&w, pid).await,
        0,
        "nothing written to the server"
    );
    assert_eq!(crate::teamshare::tests::listed(&w).await, listed_before);
    assert_eq!(w.alice.team(&w.team).unwrap().lock().await.outbox_len(), 0);

    // Again, once done: refused, nothing written.
    assert!(ha.core.team_home(&w.pa.id).await.is_err());
    // Again, a gesture that stopped before the Kanban went local (the project still the team's): nothing doubled.
    {
        let mut projects = ha.core.projects.write();
        let q = projects.iter_mut().find(|q| q.id == w.pa.id).unwrap();
        q.team = Some(w.team.clone());
        q.team_project = Some(hex::encode(pid.0));
    }
    {
        let mut tickets = ha.core.tickets.write();
        for t in tickets
            .iter_mut()
            .filter(|t| t.project_id == w.pa.id && t.shared.is_some())
        {
            let object = if t.id == made.id {
                made_object.clone()
            } else {
                crate::teampour::object_of_file(&t.shared.as_ref().unwrap().id)
            };
            t.team = Some(TeamTicket {
                object,
                ..Default::default()
            });
        }
    }
    w.relay_cut();
    let pv = ha.core.team_home_preview(&w.pa.id).await.unwrap();
    assert!(pv.nothing, "{pv:?}");
    let again = ha.core.team_home(&w.pa.id).await.unwrap();
    assert_eq!((again.tickets, again.tickets_same), (0, 3));
    assert_eq!((again.docs.len(), again.docs_same), (0, 3));
    assert_eq!((again.memories, again.memories_same), (0, 1));
    assert_eq!(
        std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "yml"))
            .count(),
        3
    );
    assert_eq!(
        ha.core
            .tickets
            .read()
            .iter()
            .filter(|t| t.project_id == w.pa.id)
            .count(),
        4
    );
    w.relay_restore();
    assert_eq!(new_on_server(&w, pid).await, 0);
    w.task.abort();
}
