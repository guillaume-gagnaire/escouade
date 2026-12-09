//! The shared files of a team's project on the team server (TS-9), in the core, against the real
//! `escouade-team-server`: two data folders of one machine, each its own core, its own repository of the project, its
//! own copy of the team. The helpers the tests of the team use (`pair`, `on_server`); the pages, decisions and
//! documents that went there left the core with the Docs (ESC-848): their copy is brought into `.escouade/` once
//! (`docsmigrate_tests`), and the memory alone stays on the server (`teammemory_tests`).

use std::sync::Arc;

use crate::core_tests::{harness, Harness};
use crate::integrations::secrets::{MemoryStore, SecretStore};
use crate::model::Project;
use crate::teams::Teams;

pub(crate) struct Server {
    server: Arc<escouade_team_server::Server>,
    host: String,
    /// The relay's address, the one the data folders know; the server's own, behind it.
    addr: std::net::SocketAddr,
    target: std::net::SocketAddr,
    relay: Vec<tokio::task::JoinHandle<()>>,
    conns: Arc<parking_lot::Mutex<Vec<tokio::task::JoinHandle<()>>>>,
    dir: tempfile::TempDir,
}

impl Server {
    async fn start() -> Server {
        let dir = tempfile::tempdir().unwrap();
        let mut config = escouade_team_server::config::Config::in_folder(dir.path().join("server"));
        // Two data folders of one address, many calls: never refused for their rate.
        config.rates.per_address.burst = 100_000.0;
        config.rates.per_address.per_second = 100_000.0;
        config.rates.per_device.burst = 100_000.0;
        config.rates.per_device.per_second = 100_000.0;
        let server = Arc::new(escouade_team_server::Server::open(config).await.unwrap());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let target = listener.local_addr().unwrap();
        let s = server.clone();
        tokio::spawn(async move {
            let _ = s.serve(listener, None, std::future::pending()).await;
        });
        let front = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = front.local_addr().unwrap();
        let mut s = Server {
            server,
            host: format!("127.0.0.1:{}", addr.port()),
            addr,
            target,
            relay: Vec::new(),
            conns: Arc::default(),
            dir,
        };
        s.relay_on(front);
        s
    }

    fn relay_on(&mut self, front: tokio::net::TcpListener) {
        let (to, conns) = (self.target, self.conns.clone());
        self.relay.push(tokio::spawn(async move {
            while let Ok((mut inbound, _)) = front.accept().await {
                let task = tokio::spawn(async move {
                    if let Ok(mut outbound) = tokio::net::TcpStream::connect(to).await {
                        let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
                    }
                });
                conns.lock().push(task);
            }
        }));
    }

    /// The server unreachable: nothing listens at its address, and every connection is cut.
    pub(crate) async fn stop(&mut self) {
        for t in self.relay.drain(..) {
            t.abort();
            let _ = t.await;
        }
        for t in self.conns.lock().drain(..) {
            t.abort();
        }
    }

    pub(crate) async fn again(&mut self) {
        let mut tries = 0;
        let front = loop {
            match tokio::net::TcpListener::bind(self.addr).await {
                Ok(l) => break l,
                Err(_) if tries < 50 => {
                    tries += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
                Err(e) => panic!("{e}"),
            }
        };
        self.relay_on(front);
    }

    /// Every byte the server keeps.
    pub(crate) fn kept(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut todo = vec![self.dir.path().join("server")];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    todo.push(p);
                } else if let Ok(b) = std::fs::read(&p) {
                    out.extend(b);
                }
            }
        }
        out
    }
}

pub(crate) fn holds(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}

/// A data folder: its core, its teams, its project of the team.
pub(crate) struct Side {
    pub(crate) h: Harness,
    pub(crate) teams: Arc<Teams>,
    pub(crate) p: Project,
}

impl Side {
    async fn new(name: &str, store: Arc<dyn SecretStore>) -> Side {
        let h = harness(name);
        let teams = Arc::new(Teams::open(
            h.core.data.root().join("teams"),
            store,
            Arc::new(crate::model::Settings::default),
            Arc::new(|| {}),
        ));
        // As the app does: the Kanban of the team (TS-6) and the docs read the same journal.
        h.core.set_teams(teams.clone());
        let (p, _) = h.project(false).await;
        Side { h, teams, p }
    }

    fn of_team(&mut self, team: &str) {
        let mut projects = self.h.core.projects.write();
        let p = projects.iter_mut().find(|x| x.id == self.p.id).unwrap();
        p.team = Some(team.to_string());
        self.p = p.clone();
    }

    /// The team read (as the watch does), then a pass of the project's shared files (its memory).
    pub(crate) async fn round(&self, team: &str) {
        let _ = self.teams.sync(team).await;
        self.h.core.team_docs_pass(&self.p.id).await.unwrap();
    }
}

/// Alice's team with Bob in it, and the project of each made the team's.
pub(crate) async fn pair(name: &str) -> (Server, Side, Side, String) {
    let server = Server::start().await;
    let store: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
    let mut alice = Side::new(&format!("{name}-a"), store.clone()).await;
    let mut bob = Side::new(&format!("{name}-b"), store.clone()).await;
    let token = server.server.new_team_token().await.unwrap();
    let id = alice
        .teams
        .create(&server.host, &token, "ACME", None)
        .await
        .unwrap()
        .team
        .id;
    let invite = alice.teams.invite(&id, "member", None).await.unwrap();
    bob.teams.join(&invite.url, "").await.unwrap();
    crate::teams_tests::let_in(&alice.teams, &bob.teams, &id).await;
    alice.of_team(&id);
    bob.of_team(&id);
    (server, alice, bob, id)
}

pub(crate) async fn on_server(alice: &mut Side, bob: &mut Side) {
    let view = alice
        .h
        .core
        .team_docs_choose(&alice.p.id, true, None)
        .await
        .unwrap();
    assert!(view.on_server);
    let journal = view.journal.clone().unwrap();
    let view = bob
        .h
        .core
        .team_docs_choose(&bob.p.id, true, Some(journal))
        .await
        .unwrap();
    assert!(view.on_server);
    alice.p = alice.h.core.project(&alice.p.id).unwrap();
    bob.p = bob.h.core.project(&bob.p.id).unwrap();
}
