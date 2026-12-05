//! OE-4: what the screen « Overseer d'équipe » shows of the thread, with no team: who may press « Annuler » and
//! « Retirer », the instructions with their author, where the Overseer runs.

use escouade_team::thread::{Body, Directive, Item, MachineState, Switch, View};

use super::*;

const ALICE: &str = "aa";
const BOB: &str = "bb";
const BUILD: &str = "mm";
const MIN: u64 = 60_000;

fn item(seq: u64, member: &str, role: &str, by: &str, body: Body) -> Item {
    Item {
        seq,
        at: seq * MIN,
        body,
        by: by.into(),
        member: member.into(),
        device: format!("{member}-d"),
        role: role.into(),
        revoked: false,
    }
}

fn say(seq: u64, member: &str, role: &str, by: &str, text: &str) -> Item {
    item(
        seq,
        member,
        role,
        by,
        Body::Say {
            text: text.into(),
            said: false,
            project: None,
        },
    )
}

fn machines() -> Vec<MachineLine> {
    vec![MachineLine {
        member: BUILD.into(),
        name: "build-1".into(),
    }]
}

fn thread() -> View {
    View {
        items: vec![
            item(
                1,
                ALICE,
                "admin",
                "Alice",
                Body::Switch {
                    on: true,
                    machine: Some(BUILD.into()),
                },
            ),
            item(
                2,
                BUILD,
                "service",
                "build-1",
                Body::State {
                    state: "held".into(),
                    text: "tourne sur build-1".into(),
                    seen: None,
                },
            ),
            say(3, BOB, "member", "Bob", "relance DEM-4"),
            item(
                4,
                BUILD,
                "service",
                "build-1",
                Body::Action {
                    action: "a-1".into(),
                    tool: "start_ticket".into(),
                    text: "DEM-4 relancé".into(),
                    outcome: "done".into(),
                    why: None,
                    request: Some(3),
                    undo_until: Some(60 * MIN),
                    project: None,
                },
            ),
            say(
                5,
                ALICE,
                "admin",
                "Alice",
                "tu peux fusionner les tickets de la machine",
            ),
            item(
                6,
                BUILD,
                "service",
                "build-1",
                Body::Directive {
                    directive: "c-1".into(),
                    message: 5,
                    quote: "tu peux fusionner".into(),
                    summary: "fusionner les tickets de la machine".into(),
                    actions: vec!["merge".into()],
                    project: None,
                    until: None,
                },
            ),
            // The state said again: shown once.
            item(
                7,
                BUILD,
                "service",
                "build-1",
                Body::State {
                    state: "held".into(),
                    text: "tourne sur build-1".into(),
                    seen: None,
                },
            ),
        ],
        directives: vec![Directive {
            directive: "c-1".into(),
            message: 5,
            author: ALICE.into(),
            quote: "tu peux fusionner".into(),
            summary: "fusionner les tickets de la machine".into(),
            actions: vec!["merge".into()],
            project: None,
            until: None,
            at: 6 * MIN,
            seq: 6,
            machine: BUILD.into(),
            withdrawn: None,
        }],
        switch: Some(Switch {
            on: true,
            machine: Some(BUILD.into()),
            by: ALICE.into(),
            at: MIN,
            seq: 1,
        }),
        machines: vec![MachineState {
            member: BUILD.into(),
            device: "mm-d".into(),
            state: "held".into(),
            text: "tourne sur build-1".into(),
            at: 7 * MIN,
            seq: 7,
        }],
        ..Default::default()
    }
}

fn screen(view: &View, me: &str, admin: bool, now: u64) -> OverseerScreen {
    screen_of(
        "t",
        "ACME",
        view,
        me,
        admin,
        true,
        &[ALICE.into()],
        machines(),
        now,
    )
}

#[test]
fn the_discussion_says_who_wrote_each_line_and_where_the_overseer_runs() {
    let s = screen(&thread(), BOB, false, 8 * MIN);
    let kinds: Vec<&str> = s.items.iter().map(|i| i.kind.as_str()).collect();
    assert_eq!(
        kinds,
        vec!["switch", "state", "say", "action", "say", "directive"]
    );
    let bob = &s.items[2];
    assert_eq!(
        (
            bob.id.as_str(),
            bob.by.as_str(),
            bob.role.as_str(),
            bob.mine
        ),
        ("m-3", "Bob", "member", true)
    );
    assert_eq!(s.lease.state, "running");
    assert_eq!(s.lease.machine.as_deref(), Some("build-1"));
    assert_eq!(s.lease.switched_by.as_deref(), Some("Alice"));
    // The instruction, with its author.
    let d = &s.directives[0];
    assert_eq!((d.author.as_str(), d.author_admin), ("Alice", true));
    assert!(
        !d.can_withdraw,
        "Bob is neither its author nor an administrator"
    );
    assert!(screen(&thread(), ALICE, true, 8 * MIN).directives[0].can_withdraw);
}

#[test]
fn annuler_is_for_who_asked_or_an_administrator_while_it_can_be() {
    let action = |s: &OverseerScreen| s.items[3].action.clone().unwrap();
    // Bob asked for it; Alice is an administrator; Claire, a member, did not ask.
    assert!(action(&screen(&thread(), BOB, false, 8 * MIN)).can_undo);
    assert!(action(&screen(&thread(), ALICE, true, 8 * MIN)).can_undo);
    let claire = action(&screen(&thread(), "cc", false, 8 * MIN));
    assert_eq!(claire.undo, "open");
    assert!(!claire.can_undo);
    // A reader (who does not speak) never.
    let reader = screen_of(
        "t",
        "ACME",
        &thread(),
        BOB,
        false,
        false,
        &[ALICE.into()],
        machines(),
        8 * MIN,
    );
    assert!(!action(&reader).can_undo);
    // Its time over.
    let over = action(&screen(&thread(), BOB, false, 61 * MIN));
    assert_eq!((over.undo.as_str(), over.can_undo), ("over", false));
    // Asked, then done by the machine.
    let mut v = thread();
    v.items.push(item(
        8,
        BOB,
        "member",
        "Bob",
        Body::Undo {
            action: "a-1".into(),
        },
    ));
    assert_eq!(action(&screen(&v, BOB, false, 9 * MIN)).undo, "asked");
    v.items.push(item(
        9,
        BUILD,
        "service",
        "build-1",
        Body::Undone {
            action: "a-1".into(),
            done: true,
            why: None,
        },
    ));
    let done = action(&screen(&v, BOB, false, 10 * MIN));
    assert_eq!((done.undo.as_str(), done.can_undo), ("undone", false));
}

#[test]
fn the_lease_is_waiting_until_the_machine_says_it_runs_and_off_once_switched_off() {
    let mut v = thread();
    // Switched on again after the last held: waiting for the machine.
    v.switch = Some(Switch {
        on: true,
        machine: Some(BUILD.into()),
        by: ALICE.into(),
        at: 8 * MIN,
        seq: 8,
    });
    let s = screen(&v, ALICE, true, 9 * MIN);
    assert_eq!(
        (s.lease.state.as_str(), s.lease.machine.as_deref()),
        ("waiting", Some("build-1"))
    );
    // A held said too long ago is not believed.
    let s = screen(&thread(), ALICE, true, 30 * MIN);
    assert_eq!(s.lease.state, "waiting");
    // Switched off.
    v.switch = Some(Switch {
        on: false,
        machine: None,
        by: ALICE.into(),
        at: 8 * MIN,
        seq: 8,
    });
    assert_eq!(screen(&v, ALICE, true, 9 * MIN).lease.state, "off");
    // Never switched on from the thread.
    assert_eq!(screen(&View::default(), ALICE, true, 0).lease.state, "off");
}

#[test]
fn a_revoked_author_and_a_demoted_administrator_are_shown_so() {
    let mut v = thread();
    v.items[2].revoked = true;
    let s = screen_of("t", "ACME", &v, ALICE, true, true, &[], machines(), 8 * MIN);
    assert!(s.items[2].revoked);
    // Alice no longer an administrator: her instruction is shown as no longer holding.
    assert!(!s.directives[0].author_admin);
}
