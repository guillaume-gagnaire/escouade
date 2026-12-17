//! The entry by the team code in the app (MT-6), against the real `escouade-team-server`: the card, the request, the
//! wait, « Faire entrer » in one click, « Vérifier chaque arrivée » and its three suites, the refusals, « À toi » and
//! the notification, which says neither the name nor the message.

use std::sync::Arc;
use std::time::Duration;

use escouade_team::crypto::Arrival;
use escouade_team::teamcode::Expiry;

use crate::core::Core;
use crate::inboxviews::{InboxItem, ViewAct, ViewSource};
use crate::integrations::secrets::MemoryStore;
use crate::remoteapi::{scoped, Client};
use crate::teams::{
    tell_core, CodeCardView, CodeGesture, EntryRequestView, TeamView, Teams, NO_SUCH_CODE,
};
use crate::teams_tests::{server_unpaced, teams};

const NAME: &str = "Malik Benali";
const WORD: &str = "Nouveau dans l’équipe mobile, Léa m’a donné le code.";

struct Place {
    alice: Arc<Teams>,
    id: String,
    host: String,
    /// The code in force, as it is dictated.
    code: String,
    link: String,
    /// The team's six words, as the newcomer compares them.
    words: Vec<String>,
    dir: tempfile::TempDir,
    store: Arc<MemoryStore>,
    task: tokio::task::JoinHandle<()>,
}

impl Place {
    fn device(&self, name: &str) -> Arc<Teams> {
        teams(
            &self.dir.path().join(name).join("teams"),
            self.store.clone(),
        )
    }

    async fn requests(&self) -> Vec<EntryRequestView> {
        self.alice.sync(&self.id).await.unwrap().requests
    }

    /// The code in force after « Nouveau code ».
    async fn new_code(&self) -> String {
        let v = self
            .alice
            .code_change(
                &self.id,
                CodeGesture::New {
                    role: Arrival::Member,
                    expiry: Expiry::Never,
                },
            )
            .await
            .unwrap();
        v.view.code.unwrap().code
    }
}

/// Alice's team « Acme », and its code.
async fn place() -> Place {
    let (server, host, task, dir) = server_unpaced().await;
    let store = Arc::new(MemoryStore::default());
    let alice = teams(&dir.path().join("alice").join("teams"), store.clone());
    let token = server.new_team_token().await.unwrap();
    let id = alice
        .create(&host, &token, "Acme", None)
        .await
        .unwrap()
        .team
        .id;
    let mut p = Place {
        alice,
        id,
        host,
        code: String::new(),
        link: String::new(),
        words: Vec::new(),
        dir,
        store,
        task,
    };
    // No project says who Alice is yet: her computer does.
    p.alice.set_my_name(Arc::new(|| "Alice Roy".into()));
    p.alice.sync(&p.id).await.unwrap();
    p.code = p.new_code().await;
    p.link = p.alice.code_of(&p.id).await.unwrap().link.unwrap();
    p.words = p.alice.list().await[0].fingerprint.clone();
    p
}

async fn asks(p: &Place, who: &Teams, name: &str) -> TeamView {
    who.ask_by_code(&p.host, &p.code, name, WORD, Some(&p.words))
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_code_opens_the_card_then_the_request_waits_and_one_click_lets_in() {
    let p = place().await;
    let malik = p.device("malik");

    // A code of this server's no team, or no code at all: said, nothing asked.
    let no = malik
        .code_card(&p.host, "K7Q4-M2XZ-8PRT-W9HB")
        .await
        .unwrap_err();
    assert_eq!(no, NO_SUCH_CODE);
    assert!(malik.code_card(&p.host, "K7Q4").await.is_err());

    // The code as dictated, or its link: the same card; no account is born of reading it.
    let card = malik.code_card(&p.host, &p.code).await.unwrap();
    assert!(
        card.compare,
        "typed, it says no team: the words are to be compared"
    );
    let linked = malik.code_card("", &p.link).await.unwrap();
    assert!(!linked.compare);
    assert_eq!(
        card,
        CodeCardView {
            compare: true,
            ..linked
        }
    );
    assert_eq!((card.name.as_str(), card.team.as_str()), ("Acme", &*p.id));
    assert_eq!(card.words, p.alice.list().await[0].fingerprint);
    assert!(!card.verify && !card.here);
    assert_eq!(card.admins, vec!["Alice Roy"]);
    assert!(
        malik.server_account(&p.host).await.is_err(),
        "no account before « Demander à entrer »"
    );

    assert!(malik
        .ask_by_code(&p.host, &p.code, "  ", WORD, Some(&p.words))
        .await
        .unwrap_err()
        .contains("ton nom"));
    let asked = asks(&p, &malik, NAME).await;
    let a = asked.asking.as_ref().unwrap();
    assert_eq!(a.state, "waiting");
    assert_eq!(a.expires - a.at, 7 * 24 * 3600);
    assert!(
        a.words.is_empty() && asked.join_words.is_empty(),
        "no words"
    );
    assert!(!asked.joined && asked.role == "none");
    assert!(malik.code_card(&p.host, &p.code).await.unwrap().here);
    assert!(malik
        .ask_by_code(&p.host, &p.code, NAME, "", Some(&p.words))
        .await
        .unwrap_err()
        .contains("déjà"));
    // Read again, opened again: it still waits.
    assert_eq!(malik.sync(&p.id).await.unwrap().asking, asked.asking);
    let malik = {
        drop(malik);
        p.device("malik")
    };
    assert_eq!(malik.list().await[0].asking, asked.asking);

    let waiting = p.requests().await;
    assert_eq!(waiting.len(), 1);
    let r = &waiting[0];
    assert_eq!((r.name.as_str(), r.message.as_str()), (NAME, WORD));
    assert_eq!(r.role, "member");
    assert!(!r.old_code && !r.known && !r.verify && r.suites.is_empty());

    let done = p.alice.request_admit(&p.id, &r.id, None).await.unwrap();
    assert!(done.entered && done.team.requests.is_empty());
    assert_eq!(done.team.members, 2);
    let v = malik.sync(&p.id).await.unwrap();
    assert!(v.joined && v.asking.is_none() && v.role == "member");
    // Membres says who came before their device wrote a name.
    let names: Vec<_> = p
        .alice
        .members(&p.id)
        .await
        .unwrap()
        .into_iter()
        .filter(|m| !m.me)
        .map(|m| m.name)
        .collect();
    assert_eq!(names, vec![Some(NAME.to_string())]);
    // The newcomer names the administrator their card named.
    let seen = malik.members(&p.id).await.unwrap();
    let admin = seen.iter().find(|m| !m.me).unwrap();
    assert_eq!(admin.name.as_deref(), Some("Alice Roy"));
    p.task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_answer_comes_by_the_live_feed() {
    let p = place().await;
    let malik = p.device("malik");
    // A watch that reads only once: what follows comes by the live feed.
    let hour = Duration::from_secs(3600);
    let watches = [tokio::spawn(p.alice.clone().watch(hour)), {
        asks(&p, &malik, NAME).await;
        tokio::spawn(malik.clone().watch(hour))
    }];
    let mut waiting = Vec::new();
    for _ in 0..100 {
        waiting = p.alice.requests_view(&p.id);
        if !waiting.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(waiting.len(), 1, "the administrator hears of the request");
    tokio::time::sleep(Duration::from_millis(500)).await;
    p.alice
        .request_admit(&p.id, &waiting[0].id, None)
        .await
        .unwrap();
    let mut joined = false;
    for _ in 0..100 {
        joined = malik.list().await[0].joined;
        if joined {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(joined, "the newcomer hears of the answer");
    watches.iter().for_each(|w| w.abort());
    p.task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_each_arrival_verified_the_six_words_are_found_among_three_suites() {
    let p = place().await;
    p.alice
        .code_change(&p.id, CodeGesture::Verify(true))
        .await
        .unwrap();
    let malik = p.device("malik");
    assert!(malik.code_card(&p.host, &p.code).await.unwrap().verify);
    let asked = asks(&p, &malik, NAME).await;
    let theirs = asked.asking.unwrap().words.join(" ");
    assert_eq!(theirs.split(' ').count(), 6);

    let r = p.requests().await.remove(0);
    assert!(r.verify);
    assert_eq!(r.suites.len(), 3);
    assert_eq!(r.suites.iter().filter(|s| **s == theirs).count(), 1);
    // At a distance, the suites are not given.
    let far = scoped(Client::Remote(7), async { p.alice.requests_view(&p.id) }).await;
    assert!(far[0].verify && far[0].suites.is_empty());
    // One click is not enough, and refuses nobody.
    let no = p.alice.request_admit(&p.id, &r.id, None).await.unwrap_err();
    assert!(no.contains("six mots"), "{no}");
    assert_eq!(p.requests().await.len(), 1);

    // Another suite: refused, and the administrators are told whose request it was.
    let wrong = r.suites.iter().find(|s| **s != theirs).unwrap();
    let done = p
        .alice
        .request_admit(&p.id, &r.id, Some(wrong))
        .await
        .unwrap();
    assert!(!done.entered && done.team.requests.is_empty());
    assert_eq!(done.team.members, 1);
    assert_eq!(done.team.refusals[0].asker.as_deref(), Some(NAME));
    let v = malik.sync(&p.id).await.unwrap();
    assert_eq!(v.asking.as_ref().unwrap().state, "refused");

    // Asked again over the refusal, the right suite this time.
    let again = asks(&p, &malik, NAME).await;
    let theirs = again.asking.unwrap().words.join(" ");
    let r = p.requests().await.remove(0);
    let done = p
        .alice
        .request_admit(&p.id, &r.id, Some(&theirs))
        .await
        .unwrap();
    assert!(done.entered);
    assert!(malik.sync(&p.id).await.unwrap().joined);
    p.task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancelled_refused_blocked_and_those_of_the_old_code() {
    let p = place().await;
    let malik = p.device("malik");
    asks(&p, &malik, NAME).await;
    assert_eq!(p.requests().await.len(), 1);
    malik.ask_cancel(&p.id).await.unwrap();
    assert!(malik.list().await.is_empty());
    assert!(p.requests().await.is_empty());

    // The server removed from the computer with a request waiting: withdrawn too.
    asks(&p, &malik, NAME).await;
    malik.forget_server(&p.host).await.unwrap();
    assert!(p.requests().await.is_empty());

    // Two requests, then a new code: said to be the old one's, refused in one gesture.
    let mia = p.device("mia");
    asks(&p, &malik, NAME).await;
    asks(&p, &mia, "Mia").await;
    let second = p.new_code().await;
    let zoe = p.device("zoe");
    assert_eq!(
        zoe.code_card(&p.host, &p.code).await.unwrap_err(),
        NO_SUCH_CODE
    );
    zoe.ask_by_code(&p.host, &second, "Zoé", "", Some(&p.words))
        .await
        .unwrap();
    let mut old: Vec<(String, bool)> = p
        .requests()
        .await
        .into_iter()
        .map(|r| (r.name, r.old_code))
        .collect();
    old.sort();
    assert_eq!(
        old,
        vec![
            (NAME.to_string(), true),
            ("Mia".into(), true),
            ("Zoé".into(), false)
        ]
    );
    let left = p.alice.requests_refuse_old(&p.id).await.unwrap().requests;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].name, "Zoé");

    // Refused and blocked: this account asks this team no more.
    let v = p
        .alice
        .request_refuse(&p.id, &left[0].id, true)
        .await
        .unwrap();
    assert!(v.requests.is_empty());
    assert_eq!(
        zoe.sync(&p.id).await.unwrap().asking.unwrap().state,
        "refused"
    );
    let no = zoe
        .ask_by_code(&p.host, &second, "Zoé", "", Some(&p.words))
        .await
        .unwrap_err();
    assert!(no.contains("bloqué"), "{no}");
    // Refused alone, and told so: they may ask again.
    assert_eq!(
        mia.sync(&p.id).await.unwrap().asking.unwrap().state,
        "refused"
    );
    asks_with(&p, &mia, &second, "Mia").await;
    assert_eq!(p.requests().await.len(), 1);
    // A request answered already.
    assert!(p
        .alice
        .request_refuse(&p.id, &left[0].id, false)
        .await
        .unwrap_err()
        .contains("n’attend plus"));
    p.task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_team_left_is_entered_again_by_its_code() {
    let p = place().await;
    let malik = p.device("malik");
    for again in [false, true] {
        assert!(!malik.code_card(&p.host, &p.code).await.unwrap().here);
        asks(&p, &malik, NAME).await;
        let r = p.requests().await.remove(0);
        p.alice.request_admit(&p.id, &r.id, None).await.unwrap();
        let v = malik.sync(&p.id).await.unwrap();
        assert!(v.joined && v.ended.is_none(), "in, again: {again}");
        if !again {
            malik.leave(&p.id).await.unwrap();
        }
    }
    let v = p.alice.sync(&p.id).await.unwrap();
    assert_eq!(v.members, 2, "once, its first leaf gone");
    // An administrator who leaves keeps no request on this computer.
    let mia = p.device("mia");
    asks(&p, &mia, "Mia").await;
    assert_eq!(p.requests().await.len(), 1);
    let member = malik.members(&p.id).await.unwrap();
    let member = member.iter().find(|m| m.me).unwrap().id.clone();
    p.alice.set_role(&p.id, &member, "admin").await.unwrap();
    assert!(p.alice.leave(&p.id).await.unwrap().requests.is_empty());
    p.task.abort();
}

async fn asks_with(p: &Place, who: &Teams, code: &str, name: &str) {
    who.ask_by_code(&p.host, code, name, "", Some(&p.words))
        .await
        .unwrap();
}

async fn in_box(core: &Arc<Core>) -> Vec<InboxItem> {
    core.inbox_view_items()
        .await
        .into_iter()
        .filter(|v| v.source == ViewSource::TeamAdmission)
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_request_is_in_the_box_told_without_its_words_refused_from_afar_never_let_in() {
    let p = place().await;
    let h = crate::core_tests::harness("entry-box");
    h.core.settings.write().mcp_enabled = true;
    h.core.set_teams(p.alice.clone());
    tell_core(&p.alice, &h.core);
    let malik = p.device("malik");
    asks(&p, &malik, NAME).await;
    p.alice.sync(&p.id).await.unwrap();

    let views = in_box(&h.core).await;
    assert_eq!(views.len(), 1);
    let v = &views[0];
    assert_eq!((v.title.as_str(), v.project_name.as_str()), (NAME, "Acme"));
    let ask = v.team_request.as_ref().unwrap();
    assert_eq!(ask.server, p.host);
    assert_eq!(ask.request.message, WORD);
    assert_eq!(v.since, ask.request.at * 1000);
    assert!(crate::inboxviews::not_markable(ViewSource::TeamAdmission, true).is_some());

    // Told once, outside the app: the team, never who asks nor their word.
    p.alice.sync(&p.id).await.unwrap();
    let told: Vec<String> = h
        .core
        .alerts
        .lock()
        .iter()
        .filter(|a| a.starts_with("Acme | "))
        .cloned()
        .collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(!told[0].contains("Malik") && !told[0].contains("mobile"));

    // A phone lets nobody in, and refuses.
    let far = scoped(
        Client::Remote(7),
        h.core.inbox_view_act(&v.key, ViewAct::Accept),
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(far.contains("depuis l’ordinateur"), "{far}");
    assert_eq!(p.requests().await.len(), 1);
    scoped(
        Client::Remote(7),
        h.core
            .inbox_view_act(&v.key, ViewAct::Decline { reason: None }),
    )
    .await
    .unwrap();
    assert!(in_box(&h.core).await.is_empty());
    assert_eq!(
        malik.sync(&p.id).await.unwrap().asking.unwrap().state,
        "refused"
    );

    // « Faire entrer » from the box, in one click.
    asks(&p, &malik, NAME).await;
    p.alice.sync(&p.id).await.unwrap();
    let v = in_box(&h.core).await.remove(0);
    h.core
        .inbox_view_act(&v.key, ViewAct::Accept)
        .await
        .unwrap();
    assert!(malik.sync(&p.id).await.unwrap().joined);
    p.task.abort();
}

/// The link names the founder of its team (ESC-910): the card of another is refused before anything is asked, a link of
/// before is refused whole, and a code typed asks for the six words, those of the card asked for again included.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_link_of_another_team_is_refused_and_a_code_typed_asks_for_the_six_words() {
    let p = place().await;
    let malik = p.device("malik");
    let (rest, founder) = p.link.rsplit_once('/').unwrap();
    assert!(rest.ends_with(&p.code.replace('-', "")));
    let other = founder.chars().rev().collect::<String>();
    assert_ne!(other, founder);
    for (link, said) in [
        (
            format!("{rest}/{other}"),
            "une autre équipe que celle de ton lien",
        ),
        (rest.to_string(), "plus ancienne"),
        // Cut on its way: no link, and no code typed either.
        (format!("{rest}/{}", &founder[1..]), "pas un code d’équipe"),
    ] {
        for no in [
            malik.code_card("", &link).await.unwrap_err(),
            malik
                .ask_by_code("", &link, NAME, WORD, Some(&p.words))
                .await
                .unwrap_err(),
        ] {
            assert!(no.contains(said), "{no}");
        }
    }
    let mut wrong = p.words.clone();
    wrong.reverse();
    for (words, said) in [
        (None, "Compare d’abord les six mots"),
        (Some(&wrong[..]), "une autre équipe que celle des six mots"),
    ] {
        let no = malik
            .ask_by_code(&p.host, &p.code, NAME, WORD, words)
            .await
            .unwrap_err();
        assert!(no.contains(said), "{no}");
    }
    // Nothing went: no account, no request.
    assert!(malik.server_account(&p.host).await.is_err());
    assert!(malik.list().await.is_empty() && p.requests().await.is_empty());

    // The link alone is enough.
    let asked = malik.ask_by_code("", &p.link, NAME, WORD, None).await;
    assert_eq!(asked.unwrap().asking.unwrap().state, "waiting");
    let r = p.requests().await.remove(0);
    p.alice.request_admit(&p.id, &r.id, None).await.unwrap();
    assert!(malik.sync(&p.id).await.unwrap().joined);
    p.task.abort();
}

/// « Retirer » (ESC-910): the person is out, and the code they know opens nothing any more when « Nouveau code » stays
/// ticked; the new one keeps the role and the time to live. Unticked, the code stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_member_removed_takes_the_code_they_know_with_them() {
    let p = place().await;
    let code = async || p.alice.code_of(&p.id).await.unwrap().view.code.unwrap();
    let mut known = code().await;
    for new_code in [false, true] {
        let malik = p.device(if new_code { "malik" } else { "mia" });
        asks(&p, &malik, NAME).await;
        let r = p.requests().await.remove(0);
        p.alice.request_admit(&p.id, &r.id, None).await.unwrap();
        assert!(malik.sync(&p.id).await.unwrap().joined);
        let list = malik.members(&p.id).await.unwrap();
        let of = |me: bool| list.iter().find(|m| m.me == me).unwrap().id.clone();
        if new_code {
            let settings = CodeGesture::Settings {
                role: Arrival::Admin,
                expiry: None,
            };
            p.alice.code_change(&p.id, settings).await.unwrap();
            known = code().await;
            assert!(known.expires.is_some(), "one for administrators stops");
        }
        // Neither by a member, nor oneself, nor someone who is not of the team.
        assert!(malik
            .remove_member(&p.id, &of(false), true)
            .await
            .unwrap_err()
            .contains("Seul un administrateur"));
        for (who, said) in [(of(false), "Quitter"), ("00".repeat(16), "pas de l’équipe")] {
            let no = p.alice.remove_member(&p.id, &who, true).await.unwrap_err();
            assert!(no.contains(said), "{no}");
        }
        let done = p
            .alice
            .remove_member(&p.id, &of(true), new_code)
            .await
            .unwrap();
        assert_eq!((done.team.members, done.code_error), (1, None));
        let now = code().await;
        assert_eq!(now.generation, known.generation + u32::from(new_code));
        assert_eq!(now.role, known.role);
        let opens = p.device("zoe").code_card(&p.host, &p.code).await;
        assert_eq!(opens.is_ok(), !new_code, "{opens:?}");
        if new_code {
            let span = |c: &escouade_team::teamcode::CodeView| c.expires.unwrap() - c.set_at;
            assert!((span(&now) - 7 * 24 * 3600).abs() < 120, "{}", span(&now));
        }
    }
    // Without a code, the gesture makes none.
    p.alice
        .code_change(&p.id, CodeGesture::Disable)
        .await
        .unwrap();
    let v = p
        .alice
        .code_change(&p.id, CodeGesture::Renew)
        .await
        .unwrap();
    assert!(v.view.code.is_none());
    p.task.abort();
}
