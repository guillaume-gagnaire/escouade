//! Escouade en voiture, the core's part (CAR-1, ESC-723, `docs/CAR.md` § 5 to 8): the origin of a message kept and
//! shown; the car's list of the agents that run; no green light from the car, neither for the Overseer nor for an
//! agent (a turn born of a `car` message, a device whose user drives), what was asked left in « À toi »; no `car`
//! message to an agent in Bypass; `servers.carMode`.

use super::private_tests::make_private;
use super::tools_tests::{
    as_agent, call, link, other_project, project, put, put_agent, refused, ticket,
};
use crate::car::{CarState, Origin};
use crate::core_tests::{harness, Harness};
use crate::locks::{Locks, Managed, AGGREGATE_VIEW, CAR_MODE, CONTENTLESS, DICTATION, KEYS};
use crate::model::*;
use crate::remoteapi::{self, Client};
use serde_json::{json, Value};

fn policy(pairs: &[(&str, Value)]) -> Locks {
    Locks::compute(
        KEYS,
        None,
        &Managed {
            values: pairs
                .iter()
                .map(|(k, v)| {
                    (
                        (*k).to_owned(),
                        (v.clone(), "the machine's policy".to_owned()),
                    )
                })
                .collect(),
            warnings: Vec::new(),
        },
    )
}

/// The Overseer turned on (with Escouade's MCP server) and made: its agent's id.
fn overseer(h: &Harness) -> String {
    {
        let mut s = h.core.settings.write();
        s.overseer.enabled = true;
        s.mcp_enabled = true;
    }
    h.core.overseer_ensure().unwrap().lock().meta.id.clone()
}

/// The agent `id` in `status`, its last activity at `at`.
fn set(h: &Harness, id: &str, status: AgentStatus, at: i64) {
    let a = h.core.agent(id).unwrap();
    let mut rt = a.lock();
    rt.meta.status = status;
    rt.meta.last_activity = at;
}

/// The user's items of the agent `id`'s conversation.
fn users(h: &Harness, id: &str) -> Vec<Value> {
    h.items(id)
        .into_iter()
        .filter(|i| i["kind"] == "user")
        .collect()
}

/// The requests of the box whose author is `id`.
fn asks_of(h: &Harness, id: &str) -> Vec<crate::asks::Ask> {
    h.core
        .asks_all()
        .into_iter()
        .filter(|a| a.author.agent.as_deref() == Some(id))
        .collect()
}

const PHONE: &str = "tel-de-test";

/// `f`, called as a connection of the phone `PHONE`.
async fn from_phone<F: std::future::Future>(f: F) -> F::Output {
    remoteapi::scoped_caller(Client::Remote(7), PHONE.to_string(), f).await
}

#[tokio::test(flavor = "multi_thread")]
async fn the_origin_is_kept_with_the_message_and_a_car_one_tells_the_agent_the_user_drives() {
    let h = harness("car-origin");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    // « Auto », the default, receives what is said in the car.
    assert_eq!(h.agent(&id).mode, "auto");
    h.core
        .send_message_origin(&id, "Où en es-tu ?".into(), vec![], vec![], Origin::Car)
        .await
        .unwrap();
    h.wait("the car's message", |h| !users(h, &id).is_empty())
        .await;
    let u = &users(&h, &id)[0];
    assert_eq!(u["origin"], json!("car"));
    let text = u["text"].as_str().unwrap();
    assert!(
        text.starts_with("Où en es-tu ?\n\n<escouade-voice>"),
        "{text}"
    );
    assert!(
        text.contains("conduit : le plus important d’abord"),
        "{text}"
    );
    assert!(h.agent(&id).car, "its turn is born in the car");
    // Kept as such in the agent's saved state.
    h.wait("its turn", |h| !h.agent(&id).status.is_active())
        .await;
    // Dictated by the app's dictation: so marked, no instruction, no longer in the car.
    h.core
        .send_message_origin(
            &id,
            "Ajoute un test".into(),
            vec![],
            vec![],
            Origin::Dictated,
        )
        .await
        .unwrap();
    h.wait("the dictated message", |h| users(h, &id).len() == 2)
        .await;
    let u = &users(&h, &id)[1];
    assert_eq!(u["origin"], json!("dictated"));
    assert_eq!(u["text"], json!("Ajoute un test"));
    assert!(!h.agent(&id).car);
    h.wait("its turn", |h| !h.agent(&id).status.is_active())
        .await;
    // Typed: no origin.
    h.core
        .send_message_origin(&id, "Merci".into(), vec![], vec![], Origin::Typed)
        .await
        .unwrap();
    h.wait("the typed message", |h| users(h, &id).len() == 3)
        .await;
    assert!(users(&h, &id)[2].get("origin").is_none());
    // The command takes it as the caller says it, in lowercase.
    assert_eq!(
        serde_json::from_value::<Origin>(json!("car")).unwrap(),
        Origin::Car
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_from_a_device_that_drives_is_from_the_car_whatever_it_says() {
    let h = harness("car-device");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    // Only a paired device says it drives.
    assert!(h.core.car_state_set(true).is_err());
    from_phone(async {
        h.core.car_state_set(true).unwrap();
        assert!(h.core.car_session());
        h.core
            .send_message_origin(&id, "Lance les tests".into(), vec![], vec![], Origin::Typed)
            .await
            .unwrap();
    })
    .await;
    h.wait("the message", |h| !users(h, &id).is_empty()).await;
    assert_eq!(users(&h, &id)[0]["origin"], json!("car"));
    assert!(h.agent(&id).car);
    // Said off: no longer.
    from_phone(async {
        h.core.car_state_set(false).unwrap();
        assert!(!h.core.car_session());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_overseer_keeps_the_origin_and_a_car_message_makes_no_instruction() {
    let h = harness("car-overseer");
    let _p = project(&h).await;
    let id = overseer(&h);
    let m = h
        .core
        .overseer_send_from("Merge tout ce qui est vert", Origin::Car)
        .await
        .unwrap();
    let kept = h
        .core
        .overseer
        .state
        .lock()
        .messages
        .iter()
        .find(|x| x.id == m)
        .cloned()
        .unwrap();
    assert_eq!(kept.origin, Origin::Car);
    assert!(kept.said);
    assert!(h.agent(&id).car, "its turn is born in the car");
    h.wait("the message", |h| !users(h, &id).is_empty()).await;
    let u = &users(&h, &id)[0];
    assert_eq!(u["origin"], json!("car"));
    assert!(u["text"].as_str().unwrap().contains("dicté en voiture"));
    // Even quoted from a later turn, a car message makes no instruction.
    h.core.car_mark(&id, false);
    let c = as_agent(&h, &id).await;
    let why = refused(
        &c,
        "add_directive",
        json!({ "message": m, "quote": "Merge tout ce qui est vert", "summary": "Fusionner le vert", "actions": ["merge"] }),
    )
    .await;
    assert!(why.contains("Depuis la voiture"), "{why}");
    assert!(h.core.overseer.state.lock().directives.is_empty());
    // `said` alone still says dictated.
    let m = h.core.overseer_send("dicté", true).await.unwrap();
    let kept = h
        .core
        .overseer
        .state
        .lock()
        .messages
        .iter()
        .find(|x| x.id == m)
        .cloned()
        .unwrap();
    assert_eq!(kept.origin, Origin::Dictated);
}

/// The Overseer's turn born in the car: every green light refused before it runs, left in « À toi »; what is no green
/// light passes.
#[tokio::test(flavor = "multi_thread")]
async fn the_overseer_in_the_car_gets_no_green_light_and_its_request_waits_in_the_box() {
    let h = harness("car-overseer-gates");
    let p = project(&h).await;
    let id = overseer(&h);
    let t = put(
        &h,
        ticket(&p, "ESC-12", "Corriger le lien", Column::Review, 1_000),
    );
    let m = h.core.overseer.state.lock().next_id("m");
    h.core.car_mark(&id, true);
    let c = as_agent(&h, &id).await;
    for (tool, args) in [
        ("approve_ticket", json!({ "ticket": t.key })),
        ("start_ticket", json!({ "ticket": t.key })),
        (
            "add_directive",
            json!({ "message": m, "quote": "x", "summary": "x", "actions": ["merge"] }),
        ),
        (
            "create_agent",
            json!({ "project": p.name, "text": "fais ceci" }),
        ),
        (
            "answer_permission",
            json!({ "agent": "x", "request": "r", "decision": "allow" }),
        ),
        ("delete_ticket", json!({ "ticket": t.key })),
    ] {
        let why = refused(&c, tool, args).await;
        assert!(
            why.starts_with("Depuis la voiture : déposé dans À toi"),
            "{tool}: {why}"
        );
    }
    // Nothing done.
    assert_eq!(h.core.ticket(&t.id).unwrap().column, Column::Review);
    // Each left in « À toi », a go-ahead for the phone, in the project it named (else its own).
    let left = asks_of(&h, &id);
    assert_eq!(left.len(), 6, "{left:?}");
    let approve = left
        .iter()
        .find(|a| a.title.contains("approve_ticket"))
        .unwrap();
    assert_eq!(approve.kind, crate::asks::AskKind::Confirm);
    assert_eq!(approve.project_id, p.id);
    assert!(approve.wake);
    assert!(approve
        .title
        .starts_with("Depuis la voiture, Overseer voulait approve_ticket"));
    // Its journal says it was refused.
    assert!(h
        .core
        .overseer
        .state
        .lock()
        .actions
        .iter()
        .any(|a| a.tool == "approve_ticket"));
    // What is no green light passes: refusing, reading, rejecting.
    let (text, error) = call(&c, "list_tickets", json!({ "project": p.name })).await;
    assert!(!error, "{text}");
    let (text, _) = call(
        &c,
        "answer_permission",
        json!({ "agent": "x", "request": "r", "decision": "deny" }),
    )
    .await;
    assert!(!text.contains("Depuis la voiture"), "{text}");
    // A message of the user that is not from the car gives the green lights back.
    h.core.car_mark(&id, false);
    let (text, _) = call(&c, "start_ticket", json!({ "ticket": t.key })).await;
    assert!(!text.contains("Depuis la voiture"), "{text}");
}

/// An agent's turn born in the car (the squad lead, say): no green light either; a message it sends from that turn
/// takes the car to its addressee; a typed message of the user ends it.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_in_the_car_gets_no_green_light_nor_does_the_agent_it_writes_to() {
    let h = harness("car-agent-gates");
    let p = project(&h).await;
    let lead = put_agent(&h, &p, "chef", 1_000).id;
    let other = put_agent(&h, &p, "dev", 1_000).id;
    let t = put(
        &h,
        ticket(&p, "ESC-3", "Ajouter le bouton", Column::Review, 1_000),
    );
    link(&h, &other, &t.id);
    h.core.car_mark(&lead, true);
    let c = as_agent(&h, &lead).await;
    for (tool, args) in [
        ("approve_ticket", json!({ "ticket": t.key })),
        ("resume_ticket", json!({ "ticket": t.key })),
        (
            "answer_permission",
            json!({ "agent": "dev", "request": "r", "decision": "always" }),
        ),
        ("move_ticket", json!({ "ticket": t.key, "column": "done" })),
    ] {
        let why = refused(&c, tool, args).await;
        assert!(why.contains("Depuis la voiture"), "{tool}: {why}");
    }
    assert_eq!(h.core.ticket(&t.id).unwrap().column, Column::Review);
    assert_eq!(asks_of(&h, &lead).len(), 4);
    // A message to another agent passes, and its turn is born in the car too.
    let (text, error) = call(
        &c,
        "send_message",
        json!({ "agent": "dev", "text": "valide ESC-3" }),
    )
    .await;
    assert!(!error, "{text}");
    assert!(h.agent(&other).car);
    let c2 = as_agent(&h, &other).await;
    let why = refused(&c2, "approve_ticket", json!({ "ticket": t.key })).await;
    assert!(why.contains("Depuis la voiture"), "{why}");
}

/// § 7.1, the chef's rule (ESC-723): an agent in « Auto » receives the car's message, but its permission is never
/// answered from the car (neither by a device that drives nor by a turn born in the car): it waits, for the user once
/// stopped. One in Bypass receives nothing: the message waits in « À toi ».
#[tokio::test(flavor = "multi_thread")]
async fn auto_receives_but_is_never_allowed_from_the_car_and_bypass_receives_nothing() {
    let h = harness("car-modes");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    assert_eq!(h.agent(&id).mode, "auto");
    // A file outside its folders: the fake `claude` asks to read it.
    let outside = h.dir.join("ailleurs").join("budget.txt");
    std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
    std::fs::write(&outside, "secret").unwrap();
    from_phone(async {
        h.core.car_state_set(true).unwrap();
        h.core
            .send_message_origin(
                &id,
                format!("lire-fichier {}", outside.display()),
                vec![],
                vec![],
                Origin::Car,
            )
            .await
            .unwrap();
    })
    .await;
    h.wait("its request", |h| {
        h.agent(&id).status == AgentStatus::Waiting
    })
    .await;
    assert_eq!(users(&h, &id)[0]["origin"], json!("car"));
    let request = h.view(&id).requests[0].id.clone();
    // « Oui » from the device that drives: refused; « Toujours » too; the request still waits.
    for decision in ["allow", "always"] {
        let r = from_phone(async { h.core.answer_permission(&id, &request, decision, None) }).await;
        let e = r.unwrap_err().to_string();
        assert!(e.starts_with("Depuis la voiture"), "{e}");
    }
    assert_eq!(h.agent(&id).status, AgentStatus::Waiting);
    // A green light of the box, a ticket started or approved, an agent launched: refused too.
    let r = from_phone(async { h.core.ticket_approve("t-x").await }).await;
    assert!(r.unwrap_err().to_string().starts_with("Depuis la voiture"));
    let r = from_phone(async {
        h.core
            .launch_from_phone(&p.id, "fais ceci", vec![], None, None)
            .await
    })
    .await;
    assert!(r.unwrap_err().to_string().starts_with("Depuis la voiture"));
    let r = from_phone(async { h.core.ticket_start("t-x") }).await;
    assert!(r.unwrap_err().to_string().starts_with("Depuis la voiture"));
    // The same phone, stopped: the answer goes.
    from_phone(async {
        h.core.car_state_set(false).unwrap();
        h.core
            .answer_permission(&id, &request, "allow", None)
            .unwrap();
    })
    .await;
    h.wait("its turn", |h| !h.agent(&id).status.is_active())
        .await;

    // In Bypass: nothing sent, the message waits in « À toi », for the phone.
    let b = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    h.core.agent(&b).unwrap().lock().meta.mode = crate::bypass::BYPASS.into();
    let e = h
        .core
        .send_message_origin(&b, "Pousse la branche".into(), vec![], vec![], Origin::Car)
        .await
        .unwrap_err()
        .to_string();
    assert_eq!(
        e,
        "Il agit sans te demander : je te le garde pour le téléphone."
    );
    assert!(users(&h, &b).is_empty(), "nothing delivered");
    let kept = asks_of(&h, &b);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].kind, crate::asks::AskKind::Answer);
    assert!(kept[0].body.contains("> Pousse la branche"));
    assert_eq!(
        kept[0].recommend.as_ref().and_then(|r| r.text.as_deref()),
        Some("Pousse la branche")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_car_list_puts_the_overseer_first_then_who_waits_then_who_works_then_who_rests() {
    let h = harness("car-list");
    let p = project(&h).await;
    let vault = make_private(&h, &other_project(&h, "coffre").await);
    let put_as = |name: &str, status: AgentStatus, at: i64| {
        let id = put_agent(&h, &p, name, at).id;
        set(&h, &id, status, at);
        id
    };
    put_as("attend-vieux", AgentStatus::Waiting, 100);
    put_as("attend-neuf", AgentStatus::Waiting, 300);
    put_as("travaille-vieux", AgentStatus::Running, 200);
    put_as("travaille-neuf", AgentStatus::Running, 400);
    put_as("fini", AgentStatus::Done, 500);
    put_as("arrete", AgentStatus::Idle, 600);
    put_as("en-erreur", AgentStatus::Error, 650);
    let tested = put_as("a-tester", AgentStatus::Running, 700);
    let t = put(&h, ticket(&p, "ESC-9", "Fini", Column::Review, 700));
    link(&h, &tested, &t.id);
    let archived = put_as("archive", AgentStatus::Running, 750);
    h.core.agent(&archived).unwrap().lock().meta.archived = true;
    let secret = put_agent(&h, &vault, "secret", 800).id;
    set(&h, &secret, AgentStatus::Running, 800);
    // Without the Overseer: every agent not archived nor private, whatever its state or its ticket (the user's
    // rule, 2026-12-08): who waits, who works, then who rests, the latest first in each.
    let l = h.core.car_agents().unwrap();
    let names: Vec<&str> = l.agents.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "attend-neuf",
            "attend-vieux",
            "a-tester",
            "travaille-neuf",
            "travaille-vieux",
            "en-erreur",
            "arrete",
            "fini"
        ]
    );
    // The numbers as before: who waits and who works, but the agent of a ticket to test.
    assert_eq!((l.waiting, l.working), (2, 2));
    assert_eq!(l.agents[0].state, CarState::Waiting);
    assert_eq!(l.agents[3].state, CarState::Working);
    assert_eq!(l.agents[5].state, CarState::Ready);
    assert_eq!(l.agents[7].state, CarState::Ready);
    assert_eq!(l.agents[0].project.as_deref(), Some(p.name.as_str()));
    // A line has an id, a name, a project, a state: never a message's text.
    let v = serde_json::to_value(&l).unwrap();
    let keys: Vec<&String> = v["agents"][0].as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        ["chef", "color", "id", "letters", "name", "overseer", "project", "state"]
    );
    assert_eq!(v["agents"][0]["state"], json!("waiting"));
    // Its face (ESC-836): its project's colour and its tile's letters; the key and the title of its ticket.
    assert_eq!(l.agents[0].color.as_deref(), Some(p.color.as_str()));
    assert!(l.agents[0].ticket.is_none() && l.agents[0].title.is_none());
    let a_tester = l.agents.iter().find(|a| a.name == "a-tester").unwrap();
    assert_eq!(
        (a_tester.ticket.as_deref(), a_tester.title.as_deref()),
        (Some("ESC-9"), Some("Fini"))
    );
    let v = serde_json::to_value(a_tester).unwrap();
    assert_eq!(
        (v["ticket"].clone(), v["title"].clone()),
        (json!("ESC-9"), json!("Fini"))
    );
    // The Overseer on: first.
    let o = overseer(&h);
    let l = h.core.car_agents().unwrap();
    assert_eq!(l.agents[0].id, o);
    assert!(l.agents[0].overseer && l.agents[0].project.is_none());
    assert!(
        l.agents[0].color.is_none()
            && l.agents[0].letters.is_none()
            && l.agents[0].ticket.is_none()
    );
    assert_eq!(l.agents[0].state, CarState::Ready);
    assert_eq!(l.agents.len(), 9);
    // 12 lines at most.
    for i in 0..15 {
        put_as(&format!("lot-{i}"), AgentStatus::Running, 1_000 + i);
    }
    let l = h.core.car_agents().unwrap();
    assert_eq!(l.agents.len(), crate::car::MAX_LINES);
    assert_eq!(l.agents[0].id, o);
    assert_eq!(l.agents[1].name, "attend-neuf");
    assert_eq!(l.agents[3].name, "lot-14");
    assert_eq!(l.working, 17);
    // The aggregate view denied: numbers alone.
    *h.core.locks.write() = policy(&[(AGGREGATE_VIEW, json!(false))]);
    let l = h.core.car_agents().unwrap();
    assert!(l.counts_only && l.agents.is_empty());
    assert_eq!((l.waiting, l.working), (2, 17));
}

/// The squad lead of `p` is `id`.
fn make_chef(h: &Harness, p: &Project, id: &str) {
    h.core
        .projects
        .write()
        .iter_mut()
        .find(|x| x.id == p.id)
        .unwrap()
        .chef = Some(id.to_string());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_car_list_puts_the_squad_leads_right_after_the_overseer() {
    let h = harness("car-chefs");
    let p = project(&h).await;
    let q = other_project(&h, "atlas").await;
    let vault = make_private(&h, &other_project(&h, "coffre").await);
    let put_as = |pr: &Project, name: &str, status: AgentStatus, at: i64| {
        let id = put_agent(&h, pr, name, at).id;
        set(&h, &id, status, at);
        id
    };
    // A squad lead at rest, the oldest of all; another one at work; the one of a private project.
    let chef = put_as(&p, "chef", AgentStatus::Done, 100);
    make_chef(&h, &p, &chef);
    let other = put_as(&q, "chef-atlas", AgentStatus::Running, 150);
    make_chef(&h, &q, &other);
    let hidden = put_as(&vault, "chef-secret", AgentStatus::Waiting, 900);
    make_chef(&h, &vault, &hidden);
    put_as(&p, "fini-il-y-a-longtemps", AgentStatus::Done, 200);
    put_as(&p, "attend", AgentStatus::Waiting, 300);
    put_as(&p, "travaille", AgentStatus::Running, 400);
    let gone = put_as(&p, "archive", AgentStatus::Done, 950);
    h.core.agent(&gone).unwrap().lock().meta.archived = true;
    let names = |l: &crate::car::CarAgents| -> Vec<String> {
        l.agents.iter().map(|a| a.name.clone()).collect()
    };
    let l = h.core.car_agents().unwrap();
    assert_eq!(
        names(&l),
        [
            "chef-atlas",
            "chef",
            "attend",
            "travaille",
            "fini-il-y-a-longtemps"
        ]
    );
    assert!(l.agents[0].chef && l.agents[1].chef && !l.agents[2].chef);
    // A squad lead's face: its project's tile (« Lettres de la tuile », else the initials of its name).
    assert_eq!(
        l.agents[1].letters.as_deref(),
        Some(crate::browserdrive::initials(&p.name).as_str())
    );
    assert_eq!(l.agents[1].state, CarState::Ready);
    assert_eq!(l.agents[0].state, CarState::Working);
    assert_eq!(l.agents[4].state, CarState::Ready);
    // The numbers: who waits and who works, squad leads among them.
    assert_eq!((l.waiting, l.working), (1, 2));
    // A squad lead with a ticket to test is not lost for it.
    let t = put(&h, ticket(&p, "ESC-10", "Chef", Column::Review, 500));
    link(&h, &chef, &t.id);
    assert_eq!(names(&h.core.car_agents().unwrap())[1], "chef");
    // The Overseer on: first, then the squad leads.
    let o = overseer(&h);
    let l = h.core.car_agents().unwrap();
    assert_eq!(l.agents[0].id, o);
    assert_eq!(l.agents[1].name, "chef-atlas");
    assert_eq!(l.agents[2].name, "chef");
    // 12 lines at most: the squad leads and who waits pass first, who rests last.
    for i in 0..15 {
        put_as(&p, &format!("repos-{i}"), AgentStatus::Idle, 1_000 + i);
    }
    let l = h.core.car_agents().unwrap();
    assert_eq!(l.agents.len(), crate::car::MAX_LINES);
    assert_eq!(
        names(&l)[..6],
        [
            crate::overseer::NAME,
            "chef-atlas",
            "chef",
            "attend",
            "travaille",
            "repos-14"
        ]
    );
    assert!(!names(&l).contains(&"fini-il-y-a-longtemps".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn car_mode_off_refuses_the_list_and_the_car_s_voice() {
    let h = harness("car-mode");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    // True by default.
    assert!(h.core.car_refusal(true).is_none());
    assert!(h.core.car_agents().is_ok());
    for locks in [
        policy(&[(CAR_MODE, json!(false))]),
        // False under the notifications without content.
        policy(&[(CONTENTLESS, json!(true))]),
    ] {
        *h.core.locks.write() = locks;
        let e = h.core.car_agents().unwrap_err().to_string();
        assert!(e.contains("servers.carMode"), "{e}");
        let e = h
            .core
            .send_message_origin(&id, "Salut".into(), vec![], vec![], Origin::Car)
            .await
            .unwrap_err()
            .to_string();
        assert!(e.contains("servers.carMode"), "{e}");
        assert!(h
            .core
            .overseer_send_from("Salut", Origin::Car)
            .await
            .is_err());
    }
    // The dictation off: the list stays, the call does not.
    *h.core.locks.write() = policy(&[(DICTATION, json!(false))]);
    assert!(h.core.car_agents().is_ok());
    let e = h
        .core
        .send_message_origin(&id, "Salut".into(), vec![], vec![], Origin::Car)
        .await
        .unwrap_err()
        .to_string();
    assert!(e.contains("voice.dictation"), "{e}");
    assert!(users(&h, &id).is_empty());
    // A typed message is no concern of the car's.
    h.core
        .send_message_origin(&id, "Salut".into(), vec![], vec![], Origin::Typed)
        .await
        .unwrap();
}
