//! OE-6, pure: what a member's own Overseer may do on a ticket of the team (held or given to another member or to the
//! team's machine: refused, with its reason), the mention of a ticket the team's machine holds, what the machine that
//! takes the lease skips (an interrupted ticket of another machine is proposed to nobody, nothing that runs elsewhere is
//! launched) and what it says in the thread.

use super::*;
use crate::i18n::Lang;
use crate::model::{Column, TeamHolder, TeamTicket, Ticket};
use crate::teamoverseer::{confided, elsewhere, interrupted};
use crate::teamoverseer_core::thread::{resumed_after, takeover_text};
use escouade_team::thread::{Body, Item, MachineState, View};

fn holder(name: &str, machine: bool, mine: bool, interrupted: bool) -> TeamHolder {
    TeamHolder {
        name: name.into(),
        device: "dd".repeat(16),
        member: "ee".repeat(16),
        mine,
        since: 1,
        until: 2,
        interrupted,
        unreachable_min: None,
        machine,
    }
}

fn team(key: &str, column: Column, tt: TeamTicket) -> Ticket {
    Ticket {
        id: format!("t-{key}"),
        project_id: "p".into(),
        key: key.into(),
        title: key.into(),
        column,
        team: Some(TeamTicket {
            object: "00".repeat(16),
            ..tt
        }),
        ..Default::default()
    }
}

fn held(key: &str, column: Column, h: TeamHolder) -> Ticket {
    team(
        key,
        column,
        TeamTicket {
            holder: Some(h),
            ..Default::default()
        },
    )
}

#[test]
fn a_ticket_the_teams_machine_holds_says_so() {
    let h = holder("build-1", true, false, false);
    assert_eq!(
        taken_line(&h, Lang::Fr).as_deref(),
        Some("Pris par l’Overseer d’équipe (machine build-1)")
    );
    assert_eq!(
        taken_line(&h, Lang::En).as_deref(),
        Some("Taken by the team’s Overseer (machine build-1)")
    );
    assert_eq!(
        taken_line(&holder("", true, false, false), Lang::Fr).as_deref(),
        Some("Pris par l’Overseer d’équipe (machine de l’équipe)")
    );
    // A member's, this machine's own, or one whose lease ran out: no mention.
    assert!(taken_line(&holder("Alice Martin", false, false, false), Lang::Fr).is_none());
    assert!(taken_line(&holder("build-1", true, true, false), Lang::Fr).is_none());
    assert!(taken_line(&holder("build-1", true, false, true), Lang::Fr).is_none());
}

#[test]
fn a_members_own_overseer_acts_on_its_members_tickets_alone() {
    let fr = Lang::Fr;
    // Held by the team's machine: refused, named, and told it gives the team's Overseer no order.
    let why = personal_refusal(
        &held(
            "DEM-1",
            Column::Doing,
            holder("build-1", true, false, false),
        ),
        fr,
    )
    .unwrap();
    assert!(
        why.contains("DEM-1 est pris par l’Overseer d’équipe (machine build-1)"),
        "{why}"
    );
    assert!(why.contains("tu ne donnes pas d’ordre"), "{why}");
    // Held by a teammate.
    let why = personal_refusal(
        &held(
            "DEM-2",
            Column::Doing,
            holder("Alice Martin", false, false, false),
        ),
        fr,
    )
    .unwrap();
    assert!(why.contains("tenu par Alice Martin"), "{why}");
    // Interrupted at a teammate's: nobody takes it back on their own.
    let why = personal_refusal(
        &held(
            "DEM-3",
            Column::Doing,
            holder("Alice Martin", false, false, true),
        ),
        fr,
    )
    .unwrap();
    assert!(why.contains("Personne ne le reprend seul"), "{why}");
    // Entrusted to the machine, or assigned to a teammate.
    let machine = team(
        "DEM-4",
        Column::Todo,
        TeamTicket {
            assignee: Some("ff".repeat(16)),
            assigned_machine: true,
            ..Default::default()
        },
    );
    assert!(personal_refusal(&machine, fr)
        .unwrap()
        .contains("confié à la machine de l’équipe"));
    let alices = team(
        "DEM-5",
        Column::Todo,
        TeamTicket {
            assignee: Some("aa".repeat(16)),
            assignee_name: Some("Alice Martin".into()),
            ..Default::default()
        },
    );
    assert!(personal_refusal(&alices, fr)
        .unwrap()
        .contains("assigné à Alice Martin"));
    // Its member's: held here, assigned to them, or nobody's yet; one kept on this device; one of no team.
    assert!(personal_refusal(
        &held("DEM-6", Column::Doing, holder("Bob", false, true, false)),
        fr
    )
    .is_none());
    let mine = team(
        "DEM-7",
        Column::Todo,
        TeamTicket {
            assignee: Some("bb".repeat(16)),
            assigned_me: true,
            ..Default::default()
        },
    );
    assert!(personal_refusal(&mine, fr).is_none());
    assert!(personal_refusal(&team("DEM-8", Column::Todo, TeamTicket::default()), fr).is_none());
    let mut local = held("DEM-9", Column::Doing, holder("Alice", false, false, false));
    local.team_local = true;
    assert!(personal_refusal(&local, fr).is_none());
    assert!(personal_refusal(&Ticket::default(), fr).is_none());
    // In English too.
    let why = personal_refusal(
        &held(
            "DEM-1",
            Column::Doing,
            holder("build-1", true, false, false),
        ),
        Lang::En,
    )
    .unwrap();
    assert!(
        why.contains("DEM-1 is taken by the team’s Overseer (machine build-1)"),
        "{why}"
    );
}

#[test]
fn the_machine_that_takes_the_lease_launches_nothing_that_runs_elsewhere_and_proposes_a_members_interruption_alone(
) {
    let tickets = vec![
        // Interrupted on build-1 (the machine cut): its agent comes by a passage alone, proposed to nobody.
        held("DEM-1", Column::Doing, holder("build-1", true, false, true)),
        // Still running on build-1.
        held(
            "DEM-2",
            Column::Doing,
            holder("build-1", true, false, false),
        ),
        // Interrupted at Alice's: proposed to her.
        held(
            "DEM-3",
            Column::Doing,
            holder("Alice Martin", false, false, true),
        ),
        // Entrusted to the machine, held by build-1 already: never launched again.
        team(
            "DEM-4",
            Column::Todo,
            TeamTicket {
                assignee: Some("ff".repeat(16)),
                assigned_machine: true,
                holder: Some(holder("build-1", true, false, false)),
                ..Default::default()
            },
        ),
        // Entrusted, held by nobody: this machine launches it.
        team(
            "DEM-5",
            Column::Todo,
            TeamTicket {
                assignee: Some("ff".repeat(16)),
                assigned_machine: true,
                ..Default::default()
            },
        ),
        // Done on build-1: nothing to say.
        held("DEM-6", Column::Done, holder("build-1", true, false, false)),
    ];
    let keys = |v: Vec<&Ticket>| v.iter().map(|t| t.key.clone()).collect::<Vec<_>>();
    assert_eq!(keys(interrupted(&tickets, "p")), vec!["DEM-3"]);
    assert_eq!(
        keys(elsewhere(&tickets, "p")),
        vec!["DEM-1", "DEM-2", "DEM-4"]
    );
    assert_eq!(keys(confided(&tickets, "p", true)), vec!["DEM-5"]);
    assert!(elsewhere(&tickets, "q").is_empty());
}

fn state(seq: u64, member: &str, by: &str, state: &str) -> (Item, MachineState) {
    (
        Item {
            seq,
            at: seq,
            body: Body::State {
                state: state.into(),
                text: String::new(),
                seen: None,
            },
            by: by.into(),
            member: member.into(),
            device: "d".into(),
            role: "service".into(),
            revoked: false,
        },
        MachineState {
            member: member.into(),
            device: "d".into(),
            state: state.into(),
            text: String::new(),
            at: seq,
            seq,
        },
    )
}

#[test]
fn the_machine_that_takes_the_lease_says_after_which_from_where_and_what_it_does_not_launch() {
    let (i1, m1) = state(4, "b1", "build-1", "held");
    let view = View {
        items: vec![i1],
        machines: vec![m1],
        handled: 3,
        ..Default::default()
    };
    // After build-1; not after itself.
    assert_eq!(resumed_after(&view, "b2").as_deref(), Some("build-1"));
    assert!(resumed_after(&view, "b1").is_none());
    assert!(resumed_after(&View::default(), "b2").is_none());
    // Its name, else the start of its member's id, when its entry is no longer kept.
    let gone = View {
        machines: vec![state(9, "0123456789ab", "build-1", "off").1],
        ..Default::default()
    };
    assert_eq!(resumed_after(&gone, "b2").as_deref(), Some("01234567"));

    let said = takeover_text(
        Lang::Fr,
        "build-2",
        "build-1",
        3,
        &["DEM-1".into(), "DEM-2".into()],
    );
    assert_eq!(
        said,
        "L’Overseer d’équipe reprend sur la machine build-2, après build-1 : le fil est relu depuis le dernier message traité (m-3). Rien de ce qui tourne ailleurs n’est relancé ici (DEM-1, DEM-2) : un agent d’avant ne vient ici que par un passage."
    );
    let said = takeover_text(Lang::En, "build-2", "build-1", 0, &[]);
    assert_eq!(
        said,
        "The team’s Overseer goes on on the machine build-2, after build-1. Nothing that runs elsewhere is launched again here."
    );
}

#[test]
fn a_resume_proposed_by_the_machine_before_is_not_proposed_again() {
    use crate::teamoverseer::proposed_before;
    use escouade_team::overseer::ProposalKind;
    let known = vec![
        (ProposalKind::Resume, "aa".to_string(), 2_000),
        (ProposalKind::Review, "bb".to_string(), 2_000),
    ];
    // Proposed by build-1 for this claim: build-2 does not propose it again.
    assert!(proposed_before(&known, "aa", 1_000));
    // A claim taken again since (interrupted anew): proposed again.
    assert!(!proposed_before(&known, "aa", 3_000));
    // Another kind, another ticket: not this one.
    assert!(!proposed_before(&known, "bb", 1_000));
    assert!(!proposed_before(&known, "cc", 1_000));
}
