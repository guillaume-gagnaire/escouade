//! A project's private network (RP-5): the list its `.escouade.yml` proposes, accepted by its fingerprint and asked for
//! again when it changes, each host with the connector whose ceiling holds it; the list a team imposes, written and not
//! changed here; no MCP tool that reads or writes it; the box « À toi » when a connector a project needs is cut for more
//! than 10 minutes, one per connector, gone when it comes back. Against a fake connector made of the protocol's crate.

use crate::core_tests::{harness, Harness};
use crate::privateentry::Asked;
use crate::privatelist::{self, down_connectors, ProposedBy, DOWN_ASK_MS};
use crate::server::secrets::FileStore;
use escouade_gate::entry::proto::{self, pairing, Ceiling, Keypair};
use escouade_gate::{Allowed, Known, Lists, Pattern, ProjectList, Reach};
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;

async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    for _ in 0..1000 {
        if ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never: {what}");
}

async fn ws(
    addr: std::net::SocketAddr,
    path: &str,
) -> tokio_tungstenite::WebSocketStream<tokio::net::TcpStream> {
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    tokio_tungstenite::client_async_with_config(
        format!("ws://{addr}{path}"),
        tcp,
        Some(proto::transport::ws_config()),
    )
    .await
    .unwrap()
    .0
}

/// A fake connector: its keys and the server's, once paired by `code`.
struct Fake {
    keys: Keypair,
    server: proto::PublicKey,
}

impl Fake {
    async fn pair(addr: std::net::SocketAddr, code: &str) -> Self {
        let keys = Keypair::generate();
        let paired = pairing::pair_server(
            ws(addr, "/connector/pair").await,
            &keys,
            code,
            crate::privateentry::server_version(),
            Duration::from_secs(10),
        )
        .await
        .unwrap();
        Self {
            keys,
            server: paired.server,
        }
    }

    async fn connect(&self, addr: std::net::SocketAddr, rules: &[&str]) -> proto::ConnectorChannel {
        proto::connect_server(
            ws(addr, "/connector").await,
            &self.keys,
            &self.server,
            crate::privateentry::server_version(),
            &Ceiling {
                rules: rules.iter().map(|r| r.to_string()).collect(),
            },
            proto::Limits::default(),
        )
        .await
        .unwrap()
    }
}

/// A server's core serving a private network, a connector « Acme » paired and connected with `rules`.
async fn served(
    name: &str,
    rules: &[&str],
) -> (
    Harness,
    Fake,
    proto::ConnectorChannel,
    String,
    std::net::SocketAddr,
) {
    let h = harness(name);
    let store = Arc::new(FileStore::open(&h.core.data).unwrap());
    h.core
        .start_private_network(
            Asked {
                listen: Some("127.0.0.1:0".parse().unwrap()),
                ..Asked::default()
            },
            store,
        )
        .await
        .unwrap();
    let addr = h.core.private_network.addr().unwrap();
    let (code, _) = h.core.pair_connector("Acme").unwrap();
    let fake = Fake::pair(addr, &code.text).await;
    let ch = fake.connect(addr, rules).await;
    let registry = h.core.private_network.registry().unwrap();
    let n = rules.len();
    until("its ceiling", || {
        registry.views().first().is_some_and(|v| {
            v.ceiling.len() == n && v.state == escouade_gate::entry::State::Connected
        })
    })
    .await;
    let id = registry.views()[0].id.clone();
    (h, fake, ch, id, addr)
}

fn write_file(repo: &std::path::Path, text: &str) {
    std::fs::write(repo.join(".escouade.yml"), text).unwrap();
}

#[test]
fn the_file_proposes_hosts_in_shape_and_says_what_is_no_host() {
    let r = crate::projectfile::read(
        "version: 1\nprivate_network:\n  hosts:\n    - GitLab.Acme.Internal.:22\n    - nexus.acme.internal:443\n    - gitlab.acme.internal:22\n    - '*.npm.acme.internal:443'\n    - gitlab\n    - '[fd00::5]:2222'\n",
    )
    .unwrap();
    assert_eq!(
        r.values["private_network.hosts"],
        json!([
            "gitlab.acme.internal:22",
            "nexus.acme.internal:443",
            "[fd00::5]:2222"
        ])
    );
    // A pattern and a host without its port: told, left out.
    assert_eq!(r.warnings.len(), 2, "{:?}", r.warnings);
    assert!(r.warnings[0].text.contains("*.npm.acme.internal"));
    // The file's alone: never applied to the project, nor exported from it.
    assert!(crate::projectfile::file_only("private_network.hosts"));
    let k = crate::projectfile::key_of("private_network.hosts").unwrap();
    assert!(!k.command && k.file_only);
    // A team's file may set it, a value.
    use escouade_team::settings::Classify;
    assert!(crate::team_settings::CORE_KEYS
        .sort("private_network.hosts")
        .is_some());
}

#[test]
fn the_fingerprint_follows_the_hosts_not_their_order_nor_their_spelling() {
    let t = |s: &str| crate::projectfile::network_host(s).unwrap();
    let a = crate::projectfile::network_fingerprint(&[
        t("a.acme.internal:22"),
        t("b.acme.internal:443"),
    ]);
    let b = crate::projectfile::network_fingerprint(&[
        t("B.Acme.Internal.:443"),
        t("a.acme.internal:22"),
    ]);
    let c = crate::projectfile::network_fingerprint(&[t("a.acme.internal:22")]);
    assert_eq!(a, b);
    assert_ne!(a, c);
    assert!(crate::projectfile::network_host("*.acme.internal:22").is_none());
    assert!(crate::projectfile::network_host("acme.internal:0").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_list_the_file_proposes_is_accepted_by_its_fingerprint_and_asked_again_when_it_changes()
{
    let (h, _fake, _ch, id, _) = served(
        "privlist-proposal",
        &["gitlab.acme.internal:22", "*.npm.acme.internal:443"],
    )
    .await;
    let (p, repo) = h.project(false).await;
    // Nothing proposed: an empty list, no proposal.
    let v = h.core.project_network(&p.id).unwrap();
    assert!(v.hosts.is_empty() && v.proposal.is_none() && v.fixed_by.is_none());

    write_file(
        &repo,
        "version: 1\nprivate_network:\n  hosts: [gitlab.acme.internal:22, registry.npm.acme.internal:443, wiki.acme.internal:443]\n",
    );
    h.core.read_shared(&p.id, true);
    let v = h.core.project_network(&p.id).unwrap();
    // Proposed, never applied by itself: the project reaches nothing yet.
    assert!(v.hosts.is_empty(), "{:?}", v.hosts);
    let proposal = v.proposal.unwrap();
    assert_eq!(proposal.by, ProposedBy::Repository);
    assert!(!proposal.accepted);
    // Each host with the connector whose ceiling holds it; one that none holds, none.
    assert_eq!(proposal.hosts[0].connector.as_deref(), Some(id.as_str()));
    assert_eq!(proposal.hosts[1].connector.as_deref(), Some(id.as_str()));
    assert_eq!(proposal.hosts[2].connector, None);

    // A fingerprint that is not the one read: refused, nothing written.
    let err = h
        .core
        .accept_network_proposal(&p.id, "0000")
        .unwrap_err()
        .to_string();
    assert!(err.contains("changé"), "{err}");
    assert!(h.core.project_hosts(&p.id).unwrap().hosts.is_empty());

    let v = h
        .core
        .accept_network_proposal(&p.id, &proposal.hash)
        .unwrap();
    assert_eq!(v.hosts.len(), 2, "the host out of every ceiling left out");
    assert!(v.proposal.as_ref().unwrap().accepted);
    assert_eq!(h.core.project_hosts(&p.id).unwrap().accepted, proposal.hash);

    // The user's own change keeps the proposal accepted (it is not asked for again).
    h.core
        .set_project_hosts(
            &p.id,
            vec![Allowed {
                host: "gitlab.acme.internal".into(),
                port: 22,
                connector: id.clone(),
            }],
        )
        .unwrap();
    assert!(
        h.core
            .project_network(&p.id)
            .unwrap()
            .proposal
            .unwrap()
            .accepted
    );
    // Emptied: still accepted.
    h.core.set_project_hosts(&p.id, vec![]).unwrap();
    let v = h.core.project_network(&p.id).unwrap();
    assert!(v.hosts.is_empty() && v.proposal.unwrap().accepted);

    // The file changes: a new fingerprint, asked for again; the list stays as it was meanwhile.
    write_file(
        &repo,
        "version: 1\nprivate_network:\n  hosts: [gitlab.acme.internal:22]\n",
    );
    h.core.read_shared(&p.id, false);
    let v = h.core.project_network(&p.id).unwrap();
    let again = v.proposal.unwrap();
    assert!(!again.accepted);
    assert_ne!(again.hash, proposal.hash);
    assert!(v.hosts.is_empty());
    h.core.private_network.close();
    h.core.gate.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_team_imposes_the_list_written_by_the_core_and_not_changed_here() {
    let (h, _fake, _ch, id, _) = served(
        "privlist-team",
        &["gitlab.acme.internal:22", "nexus.acme.internal:443"],
    )
    .await;
    let (p, repo) = h.project(false).await;
    write_file(
        &repo,
        "version: 1\nprivate_network:\n  hosts: [nexus.acme.internal:443]\n",
    );
    h.core
        .projects
        .write()
        .iter_mut()
        .find(|x| x.id == p.id)
        .unwrap()
        .team = Some("t1".into());
    h.core.team_layers.write().insert(
        "t1".into(),
        crate::team_settings::Layers {
            enforced: [(
                "private_network.hosts".to_string(),
                json!(["gitlab.acme.internal:22"]),
            )]
            .into_iter()
            .collect(),
            ..Default::default()
        },
    );
    h.core.read_shared(&p.id, true);
    // Written when the file was read: the team's, not the repository's.
    let list = h.core.project_hosts(&p.id).unwrap();
    assert_eq!(
        list.hosts,
        vec![Allowed {
            host: "gitlab.acme.internal".into(),
            port: 22,
            connector: id.clone(),
        }]
    );
    let v = h.core.project_network(&p.id).unwrap();
    assert_eq!(v.fixed_by.as_deref(), Some("t1"));
    assert!(v.proposal.is_none());
    // Neither changed nor accepted here.
    let err = h
        .core
        .set_project_hosts(&p.id, vec![])
        .unwrap_err()
        .to_string();
    assert!(err.contains("imposée"), "{err}");
    assert!(h.core.accept_network_proposal(&p.id, "x").is_err());

    // The team's defaults propose, where the repository says nothing.
    write_file(&repo, "version: 1\n");
    h.core.team_layers.write().insert(
        "t1".into(),
        crate::team_settings::Layers {
            defaults: [(
                "private_network.hosts".to_string(),
                json!(["nexus.acme.internal:443"]),
            )]
            .into_iter()
            .collect(),
            ..Default::default()
        },
    );
    h.core.read_shared(&p.id, true);
    let v = h.core.project_network(&p.id).unwrap();
    assert!(v.fixed_by.is_none());
    let proposal = v.proposal.unwrap();
    assert_eq!(proposal.by, ProposedBy::Team);
    assert_eq!(proposal.team.as_deref(), Some("t1"));
    h.core.private_network.close();
    h.core.gate.stop();
}

#[test]
fn no_mcp_tool_reads_or_writes_a_private_network_s_list() {
    let tools = crate::mcp::tools::Tools::router().list_all();
    for t in &tools {
        let name = t.name.to_lowercase();
        let about = t.description.as_deref().unwrap_or_default().to_lowercase();
        assert!(
            !name.contains("private_network")
                && !name.contains("connector")
                && !name.contains("network"),
            "{name}"
        );
        assert!(
            !about.contains("private_network.hosts") && !about.contains("private-network.json"),
            "{name}"
        );
    }
    assert!(tools.len() > 20);
}

fn known(id: &str, reach: Reach) -> Known {
    Known {
        id: id.into(),
        name: id.to_uppercase(),
        reach,
        ceiling: vec![Pattern::parse("gitlab.acme.internal:22").unwrap()],
    }
}

#[test]
fn a_connector_cut_for_more_than_ten_minutes_that_a_project_needs_is_said_once() {
    let mut lists = Lists::default();
    for p in ["demo", "api"] {
        lists.projects.insert(
            p.into(),
            ProjectList {
                hosts: vec![Allowed {
                    host: "gitlab.acme.internal".into(),
                    port: 22,
                    connector: "acme".into(),
                }],
                ..Default::default()
            },
        );
    }
    let now = 100 * DOWN_ASK_MS;
    let cut = |ago: u64| Reach::Down {
        since_ms: now - ago,
    };
    // Cut for 10 minutes and more, needed by two projects: one, naming both.
    let d = down_connectors(&[known("acme", cut(DOWN_ASK_MS))], &lists, now);
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].projects, vec!["api".to_string(), "demo".to_string()]);
    assert_eq!(d[0].since, now - DOWN_ASK_MS);
    // Under 10 minutes, connected, or needed by no project: nothing.
    assert!(down_connectors(&[known("acme", cut(DOWN_ASK_MS - 1))], &lists, now).is_empty());
    assert!(down_connectors(&[known("acme", Reach::Up)], &lists, now).is_empty());
    assert!(down_connectors(&[known("other", cut(DOWN_ASK_MS * 3))], &lists, now).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_box_asks_for_a_connector_cut_for_ten_minutes_and_lets_it_go_when_it_comes_back() {
    let (h, fake, ch, id, addr) = served("privlist-box", &["gitlab.acme.internal:22"]).await;
    h.core.settings.write().mcp_enabled = true;
    let (p, _) = h.project(false).await;
    h.core
        .set_project_hosts(
            &p.id,
            vec![Allowed {
                host: "gitlab.acme.internal".into(),
                port: 22,
                connector: id.clone(),
            }],
        )
        .unwrap();
    let connector_views = |v: crate::inboxviews::InboxViews| -> Vec<crate::inboxviews::InboxItem> {
        v.views
            .into_iter()
            .filter(|x| x.source == crate::inboxviews::ViewSource::Connector)
            .collect()
    };
    // Connected: nothing.
    assert!(connector_views(h.core.inbox_views(None).await).is_empty());
    // Cut: nothing for 10 minutes.
    ch.close();
    let registry = h.core.private_network.registry().unwrap();
    until("cut", || !registry.is_connected(&id)).await;
    assert!(connector_views(h.core.inbox_views(None).await).is_empty());
    // 10 minutes later: one view, on the project that needs it, counted in « À toi ».
    privatelist::AHEAD_MS.store(DOWN_ASK_MS + 1000, std::sync::atomic::Ordering::Relaxed);
    let all = h.core.inbox_views(None).await;
    let total = all.total;
    let views = connector_views(all);
    assert_eq!(views.len(), 1);
    let v = &views[0];
    assert_eq!(v.project_id, p.id);
    assert_eq!(v.title, "Acme");
    assert!(v.key.starts_with(&format!("connector:{id}:")));
    assert_eq!(v.connector.as_ref().unwrap().projects, vec![p.id.clone()]);
    assert!(total >= 1);
    // The same once read again: one per connector.
    assert_eq!(connector_views(h.core.inbox_views(None).await).len(), 1);
    // Kept as served, once: the watch tells its project when it comes back, though it never saw it cut (ESC-72).
    let served = h.core.private_network.take_served();
    assert_eq!(served.len(), 1, "{served:?}");
    assert_eq!(served[0].2, vec![p.id.clone()]);
    assert!(h.core.private_network.take_served().is_empty());
    // Back: gone.
    let _back = fake.connect(addr, &["gitlab.acme.internal:22"]).await;
    until("back", || registry.is_connected(&id)).await;
    assert!(connector_views(h.core.inbox_views(None).await).is_empty());
    privatelist::AHEAD_MS.store(0, std::sync::atomic::Ordering::Relaxed);
    h.core.private_network.close();
    h.core.gate.stop();
}

/// The watch tells a project's box to read again when one of its connectors is cut or back since its last look, and
/// when one the box served is back, though the watch never saw it cut: the window read it between two looks, and the
/// connector came back before the next (ESC-72, the e2e of RP-8).
#[test]
fn the_watch_tells_a_connector_back_that_the_box_served_though_it_never_saw_it_cut() {
    let acme = |since: u64| ("acme".to_string(), since, vec!["api".to_string()]);
    let other = ("other".to_string(), 5, vec!["web".to_string()]);
    let tell =
        |was: &[privatelist::Down], served: &[privatelist::Down], now: &[privatelist::Down]| {
            privatelist::projects_to_tell(was, served, now)
                .into_iter()
                .collect::<Vec<_>>()
        };
    // Nothing cut, nothing served, nothing cut now: nothing.
    assert!(tell(&[], &[], &[]).is_empty());
    // Cut, or back, since the last look: its projects.
    assert_eq!(tell(&[], &[], &[acme(1)]), ["api"]);
    assert_eq!(tell(&[acme(1)], &[], &[]), ["api"]);
    // Cut again since another time: a new cut.
    assert_eq!(tell(&[acme(1)], &[], &[acme(2)]), ["api"]);
    // Still cut, served meanwhile: nothing to tell.
    assert!(tell(&[acme(1)], &[acme(1)], &[acme(1)]).is_empty());
    // Served cut, back before the watch looked: told, though it never saw it cut.
    assert_eq!(tell(&[], &[acme(1)], &[]), ["api"]);
    // Served cut, still cut while the watch had not seen it yet: told as a new cut, for the other windows.
    assert_eq!(tell(&[], &[acme(1)], &[acme(1)]), ["api"]);
    // Another connector, unchanged, not told.
    assert!(tell(&[other.clone()], &[other.clone()], &[other.clone()]).is_empty());
}

/// RP-8 (ESC-605): a build of development reads the e2e's wait before the box asks; without it, 10 minutes. nextest runs
/// each test in its own process, so the variable set here is seen by no other.
#[test]
fn the_e2e_may_shorten_the_wait_before_the_box_asks_in_a_build_of_development() {
    std::env::remove_var(privatelist::TEST_DOWN_ASK_VAR);
    assert_eq!(privatelist::down_ask_ms(), DOWN_ASK_MS);
    std::env::set_var(privatelist::TEST_DOWN_ASK_VAR, "2000");
    assert_eq!(
        privatelist::down_ask_ms(),
        if cfg!(debug_assertions) {
            2000
        } else {
            DOWN_ASK_MS
        }
    );
    std::env::set_var(privatelist::TEST_DOWN_ASK_VAR, "deux secondes");
    assert_eq!(privatelist::down_ask_ms(), DOWN_ASK_MS);
    std::env::remove_var(privatelist::TEST_DOWN_ASK_VAR);
}
