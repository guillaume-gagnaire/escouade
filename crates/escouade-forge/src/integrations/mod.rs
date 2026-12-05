//! External ticket systems (Jira, Trello, GitHub Issues, Linear, ClickUp, GitLab Issues, Azure Boards): their accounts, the tickets a project
//! imports from them, and the sync of their states with the Kanban's columns.

#[cfg(test)]
mod azure_tests;
#[cfg(any(test, feature = "testing"))]
pub mod fake;
#[cfg(test)]
mod github_tests;
#[cfg(test)]
mod gitlab_tests;
pub mod jira;
pub mod kept;
pub mod sandbox_keychain;
pub mod secrets;
pub mod source;
pub mod text;

use crate::model::*;
use anyhow::{anyhow, Result};
use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// The accounts as saved (`integrations.json`, apart from the settings; their secrets in the
/// system's keychain, `secrets`): their secrets never go to the window.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Accounts {
    pub jira: Option<Account>,
    pub trello: Option<Account>,
    pub github: Option<Account>,
    pub linear: Option<Account>,
    pub clickup: Option<Account>,
    /// The code hosts' accounts but github.com's (`github`): one per instance
    /// (`crate::forge::accounts`).
    pub forges: Vec<crate::forge::accounts::ForgeAccount>,
    /// The hosts whose token a « Déconnecter » could not take out of the keychain: taken out at
    /// the next start, unless the instance has a token of its own again.
    pub forget_forges: Vec<String>,
    /// The services whose entry in the system's keychain a « Déconnecter » (or a switch to the
    /// GitHub CLI's token) could not delete: deleted at the next start, unless the service has a
    /// token of its own again. Their names only, never a secret.
    #[serde(deserialize_with = "known_services")]
    pub to_forget: Vec<Service>,
    /// The sources' accounts after the first of each service (ESC-397), kept in
    /// `ticket-accounts.json` (`secrets::save_accounts`): a version from before, which writes
    /// `integrations.json` again without what it does not know, leaves them as they are.
    #[serde(skip)]
    pub more: MoreAccounts,
    /// `plugins::accounts::VAULT` once the secrets are also under the plugins' names
    /// (`plugin:<id>:account:<account>`, INT-6); 0 (left out) while they are under the former
    /// ones only. A version from before ignores it, and finds its entries as they were.
    #[serde(skip_serializing_if = "is_zero")]
    pub vault: u32,
    /// The file keeps a copy of the secrets the keychain holds (`secrets::file_keeps_copy`).
    /// Known while the app runs, never saved.
    #[serde(skip)]
    pub file_copy: bool,
}

impl Accounts {
    pub fn get(&self, s: Service) -> Option<&Account> {
        match s {
            Service::JIRA => self.jira.as_ref(),
            Service::TRELLO => self.trello.as_ref(),
            Service::GITHUB => self.github.as_ref(),
            Service::LINEAR => self.linear.as_ref(),
            Service::CLICKUP => self.clickup.as_ref(),
            // The GitLab and Azure DevOps code hosts' accounts (`hosted_accounts`).
            _ => None,
        }
    }

    pub fn get_mut(&mut self, s: Service) -> Option<&mut Account> {
        match s {
            Service::JIRA => self.jira.as_mut(),
            Service::TRELLO => self.trello.as_mut(),
            Service::GITHUB => self.github.as_mut(),
            Service::LINEAR => self.linear.as_mut(),
            Service::CLICKUP => self.clickup.as_mut(),
            _ => None,
        }
    }

    pub fn set(&mut self, s: Service, a: Option<Account>) {
        match s {
            Service::JIRA => self.jira = a,
            Service::TRELLO => self.trello = a,
            Service::GITHUB => self.github = a,
            Service::LINEAR => self.linear = a,
            Service::CLICKUP => self.clickup = a,
            // Connected and disconnected as a code host.
            _ => {}
        }
    }

    /// The account `id` of `s` (`is_first`: its first one, in its own field).
    pub fn account(&self, s: Service, id: &str) -> Option<&Account> {
        if is_first(s, id) {
            return self.get(s);
        }
        self.more
            .accounts
            .iter()
            .find(|a| a.service == s && a.id == id)
            .map(|a| &a.account)
    }

    /// The accounts of `s` with their ids, its first one first.
    pub fn list(&self, s: Service) -> Vec<(String, &Account)> {
        let first = self.get(s).map(|a| (s.as_str().to_string(), a));
        first
            .into_iter()
            .chain(
                self.more
                    .accounts
                    .iter()
                    .filter(|a| a.service == s)
                    .map(|a| (a.id.clone(), &a.account)),
            )
            .collect()
    }

    /// The account `id` of `s` is `a` now (none: it goes).
    pub fn put(&mut self, s: Service, id: &str, a: Option<Account>) {
        if is_first(s, id) {
            return self.set(s, a);
        }
        match (
            self.more
                .accounts
                .iter()
                .position(|m| m.service == s && m.id == id),
            a,
        ) {
            (Some(i), Some(a)) => self.more.accounts[i].account = a,
            (Some(i), None) => {
                self.more.accounts.remove(i);
            }
            (None, Some(a)) => self.more.accounts.push(SourceAccount {
                id: id.to_string(),
                service: s,
                account: a,
            }),
            (None, None) => {}
        }
    }

    /// The account of `s` that is the same as `a` (`same_account`): its id.
    pub fn same_as(&self, s: Service, a: &Account) -> Option<String> {
        self.list(s)
            .into_iter()
            .find(|(_, b)| same_account(s, a, b))
            .map(|(id, _)| id)
    }

    /// The GitLab code host's accounts, one per instance: GitLab Issues' too.
    pub fn gitlab_accounts(&self) -> Vec<&crate::forge::accounts::ForgeAccount> {
        self.hosted_accounts(Service::GITLAB)
    }

    /// The code host's accounts a source has as its own (GitLab Issues: GitLab's; Azure Boards:
    /// Azure DevOps', one per organization); none for the others.
    pub fn hosted_accounts(&self, s: Service) -> Vec<&crate::forge::accounts::ForgeAccount> {
        let Some(kind) = hosted_kind(s) else {
            return Vec::new();
        };
        self.forges.iter().filter(|a| a.kind == kind).collect()
    }

    /// An account of `s` is connected (for GitLab and Azure Boards, a code host's one).
    pub fn connected(&self, s: Service) -> bool {
        match hosted_kind(s) {
            Some(_) => !self.hosted_accounts(s).is_empty(),
            None => !self.list(s).is_empty(),
        }
    }

    /// What the window knows of them: each account of a source (several per service, ESC-397),
    /// or one line not connected for a source without any.
    pub fn views(&self) -> Vec<AccountView> {
        let mut views = Vec::new();
        for service in source::registry().services() {
            if hosted_kind(service).is_some() {
                views.push(self.hosted_view(service));
                continue;
            }
            let list = self.list(service);
            if list.is_empty() {
                views.push(AccountView {
                    service,
                    id: String::new(),
                    connected: false,
                    label: String::new(),
                    in_file: false,
                    unread: false,
                    plugin: String::new(),
                    servers: Vec::new(),
                });
            }
            for (id, a) in list {
                views.push(AccountView {
                    service,
                    id,
                    connected: true,
                    label: a.label.clone(),
                    in_file: a.in_file,
                    unread: a.unread,
                    plugin: a.plugin.clone(),
                    servers: Vec::new(),
                });
            }
        }
        views
    }

    /// GitLab Issues' and Azure Boards' view: their code host's accounts, their instance named
    /// but gitlab.com's (an Azure DevOps organization, by its address's end).
    fn hosted_view(&self, service: Service) -> AccountView {
        let list = self.hosted_accounts(service);
        let label = list
            .iter()
            .map(|a| match a.host().as_str() {
                "gitlab.com" => a.label.clone(),
                crate::forge::azure::CLOUD => format!(
                    "{} · {}",
                    a.label,
                    a.url.trim_end_matches('/').rsplit('/').next().unwrap_or("")
                ),
                host => format!("{} · {host}", a.label),
            })
            .collect::<Vec<_>>()
            .join(", ");
        AccountView {
            service,
            id: String::new(),
            connected: !list.is_empty(),
            label,
            in_file: list.iter().any(|a| a.in_file),
            unread: !list.is_empty() && list.iter().all(|a| a.unread),
            plugin: String::new(),
            servers: Vec::new(),
        }
    }
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// `id` names the first account of `s`, the one in its own field of `integrations.json`: empty
/// (a link or a ticket from before ESC-397), or the service's own name.
pub fn is_first(s: Service, id: &str) -> bool {
    id.is_empty() || id == s.as_str()
}

/// `a` and `b` name the same account of `s` (empty and the service's name are its first).
pub fn same_id(s: Service, a: &str, b: &str) -> bool {
    (is_first(s, a) && is_first(s, b)) || a == b
}

/// The sources' accounts after the first of each service (`ticket-accounts.json`).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct MoreAccounts {
    pub accounts: Vec<SourceAccount>,
    /// The keychain's names of their secrets that a « Déconnecter » could not delete: deleted at
    /// the next start (`Accounts::to_forget` for these accounts).
    pub to_forget: Vec<String>,
}

/// A source's account after its first: its id (`<service>-<8 hex>`, never given again) and its
/// account.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SourceAccount {
    pub id: String,
    pub service: Service,
    #[serde(flatten)]
    pub account: Account,
}

/// The id of a new account of `s` after its first: never one an account had, so that a link to a
/// disconnected account never goes to another one.
pub fn new_account_id(s: Service) -> String {
    let n = uuid::Uuid::new_v4().simple().to_string();
    format!("{}-{}", s.as_str(), &n[..8])
}

/// `a` and `b` are the same account of `s`: on the same Jira site with the same e-mail; for the
/// others, the same user for the service (else the same label).
pub fn same_account(s: Service, a: &Account, b: &Account) -> bool {
    let eq = |x: &str, y: &str| !x.is_empty() && x.trim().eq_ignore_ascii_case(y.trim());
    if s == Service::JIRA {
        return eq(a.site.trim_end_matches('/'), b.site.trim_end_matches('/'))
            && eq(&a.email, &b.email);
    }
    if a.plugin != b.plugin {
        return false;
    }
    if !a.user.is_empty() || !b.user.is_empty() {
        return eq(&a.user, &b.user);
    }
    eq(&a.label, &b.label)
}

/// The code host whose accounts are a source's own: GitLab Issues', Azure Boards'.
pub fn hosted_kind(s: Service) -> Option<&'static str> {
    let kind = source::registry().get(s)?;
    kind.host().filter(|_| !kind.own_account())
}

/// The services of the list this version knows: one a later version added (the app rolled back)
/// is left out, rather than the whole file and every account with it.
fn known_services<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Service>, D::Error> {
    let names: Vec<Value> = Vec::deserialize(d)?;
    Ok(names
        .into_iter()
        .filter_map(|n| serde_json::from_value::<Service>(n).ok())
        .filter(|s| source::registry().get(*s).is_some())
        .collect())
}

/// An account: what its form gave ("Connecter…"), then what its check found.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Account {
    /// Jira: the site's address (`https://atlas.atlassian.net`).
    pub site: String,
    /// Jira: the e-mail its API token belongs to.
    pub email: String,
    /// Trello: the API key. A secret, as the token is.
    pub key: String,
    /// The API token (the personal API key of Linear, of ClickUp); for GitHub, empty: the GitHub CLI's
    /// (`gh auth token`).
    pub token: String,
    /// As the window shows it: "ada@atlas.dev · atlas.atlassian.net", "@ada".
    pub label: String,
    /// Who it is for the service (Jira account id, Trello member id, GitHub login): what "mine"
    /// filters on.
    pub user: String,
    /// The plugin that serves it, chosen when it was added (`plugins::accounts`); empty for
    /// Escouade's own hand.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub plugin: String,
    /// The system's keychain refused its key and token: they stay in `integrations.json` (they
    /// move at the next start that it takes them). Known while the app runs, never saved.
    #[serde(skip)]
    pub in_file: bool,
    /// The system's keychain holds its key and token, and did not give them at this start (out of
    /// reach, refused, the entry gone or unreadable): no call goes out without them. Known while
    /// the app runs, never saved.
    #[serde(skip)]
    pub unread: bool,
}

/// What `integration_connect` adds to the label of a GitHub account without a token of its own:
/// it uses the CLI's.
pub const VIA_GH: &str = " · via gh";

/// An account as the window knows it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub service: Service,
    /// The account's id among its service's (`SourceLink::account`); empty for a source without
    /// any, and for GitLab Issues and Azure Boards (their code host's accounts).
    pub id: String,
    pub connected: bool,
    pub label: String,
    /// Its token stays in `integrations.json`: the system's keychain refused it.
    pub in_file: bool,
    /// The system's keychain did not give its token at this start (`Account::unread`).
    pub unread: bool,
    /// The plugin that serves it, when another than Escouade's own hand (`Account::plugin`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub plugin: String,
    /// The plugins that may serve a new account of it, Escouade's first: the form offers the
    /// choice when there are several (`Core::integration_accounts`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub servers: Vec<crate::plugins::accounts::Server>,
}

/// Where an account's tickets live: a Jira project, a Trello board, a GitHub repository, a Linear
/// team, a ClickUp list.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Container {
    pub id: String,
    pub name: String,
    /// Where it is in its service's hierarchy, as the window groups it: a ClickUp list's
    /// « Space › Folder ». None for the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// The project's own repository (its remote's), which the import offers to link at once.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
}

/// The states of a container, and those each column gives by default.
#[derive(Debug, Clone, Serialize, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatesView {
    pub states: Vec<ExternalState>,
    pub defaults: BTreeMap<Column, ExternalState>,
}

/// A filter of the import modal, shown as a chip.
#[derive(Debug, Clone, Serialize, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueFilter {
    pub id: String,
    pub label: String,
}

/// What the import asks of a source.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Query {
    /// Typed in the search field.
    pub text: String,
    /// The ids of the chips turned on (`IssueFilter::id`).
    pub filters: Vec<String>,
    /// Only the tickets that carry this label (automatic import).
    pub label: Option<String>,
    /// The page after the first one (« Afficher plus »): `IssuePage::next` of the one before.
    pub page: Option<String>,
}

/// An external ticket as the import modal lists it, and as it is imported.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ExternalIssue {
    pub service: Service,
    /// What its API knows it by (`ExternalRef::id`).
    pub id: String,
    /// As shown: ATL-1287, #142, #42.
    pub key: String,
    pub title: String,
    /// As shown, in the interface's language for the names Escouade knows: Story, Bug, Tâche ;
    /// Carte ; Issue.
    pub kind: String,
    /// What the window colours it by, the same in every language: `task`, `subtask`, `bug`,
    /// `story`, `epic` (Jira), `card` (Trello), `issue` (GitHub); empty for a type it does not
    /// know (one a Jira was set up with).
    pub kind_code: String,
    /// Its priority, assignee and state, those it has.
    pub meta: Vec<String>,
    pub url: String,
    /// As markdown.
    pub description: String,
    /// Those its description or checklists list.
    pub criteria: Vec<String>,
    pub container: String,
    /// Already on the project's Kanban.
    pub imported: bool,
}

/// A page of a source's tickets for the import modal, and the chips that filter them.
#[derive(Debug, Clone, Serialize, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssuePage {
    pub issues: Vec<ExternalIssue>,
    pub filters: Vec<IssueFilter>,
    /// What asks for the next page (`Query::page`), when the service has more.
    pub next: Option<String>,
    /// How many tickets match in all, when the service says so.
    pub total: Option<u64>,
}

/// Where the Trello, GitHub, Linear and ClickUp APIs are (Jira's is the account's site);
/// `ESCOUADE_TRELLO_API`, `ESCOUADE_GITHUB_API`, `ESCOUADE_LINEAR_API` and `ESCOUADE_CLICKUP_API`
/// put a fake one in their place (tests, demos).
#[derive(Debug, Clone, PartialEq)]
pub struct Bases {
    pub trello: String,
    pub github: String,
    pub linear: String,
    pub clickup: String,
}

impl Bases {
    pub fn from_env() -> Self {
        let var = |k: &str, default: &str| {
            std::env::var(k)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| default.to_string())
                .trim_end_matches('/')
                .to_string()
        };
        Self {
            trello: var("ESCOUADE_TRELLO_API", "https://api.trello.com/1"),
            github: var("ESCOUADE_GITHUB_API", "https://api.github.com"),
            linear: var("ESCOUADE_LINEAR_API", "https://api.linear.app"),
            clickup: var("ESCOUADE_CLICKUP_API", "https://api.clickup.com/api/v2"),
        }
    }

    /// The fake services among the bases of the plugins in WASM, by the host they stand in for: what `net/fetch` lets
    /// them reach in a build of development and the tests.
    #[cfg(any(debug_assertions, test))]
    pub fn faked(&self) -> std::collections::HashMap<String, String> {
        let azure = crate::forge::azure::api_override("https://dev.azure.com").unwrap_or_default();
        let bitbucket =
            crate::forge::bitbucket::api_override("https://bitbucket.org").unwrap_or_default();
        [
            ("api.trello.com", &self.trello),
            ("api.linear.app", &self.linear),
            ("api.clickup.com", &self.clickup),
            ("api.github.com", &self.github),
            ("dev.azure.com", &azure),
            ("api.bitbucket.org", &bitbucket),
        ]
        .into_iter()
        .filter(|(host, base)| !base.is_empty() && !base.contains(host))
        .map(|(host, base)| (host.to_string(), base.clone()))
        .collect()
    }
}

/// Sends a request to a service known by its name only (a code host) and reads its JSON answer (null when empty); an
/// error says what went wrong and what the service said.
pub async fn send_named(name: &str, rb: reqwest::RequestBuilder) -> Result<(Value, HeaderMap)> {
    let resp = rb.send().await.map_err(|e| {
        let e = anyhow::Error::from(e.without_url());
        anyhow!(tr!(
            "{name} injoignable : {e:#}",
            "{name} can’t be reached: {e:#}"
        ))
    })?;
    let status = resp.status().as_u16();
    let headers = resp.headers().clone();
    let text = resp.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(HttpError {
            status,
            message: http_error_in(crate::i18n::ui(), name, status, &text),
        }
        .into());
    }
    if text.trim().is_empty() {
        return Ok((Value::Null, headers));
    }
    let v = serde_json::from_str(&text).map_err(|_| {
        anyhow!(tr!(
            "{name} : réponse illisible",
            "{name}: unreadable answer"
        ))
    })?;
    Ok((v, headers))
}

// A service's answer other than a success, and a refusal that asking again would not change: the same types as the
// plugins' (`escouade_plugin_kit::errors`), so that a source or a host in a plugin fails as one in the core.
pub use escouade_plugin_kit::errors::{HttpError, Refused};

/// The failure stays however often the call is made again: a request refused as it is (400, 422),
/// a ticket gone (404, 410), no transition to the state. Tried again later, it would only hold
/// back its ticket's next syncs. A service out of reach, too slow, down (5xx) or busy (429), and
/// credentials refused (401, 403: they can be put right), may pass later.
pub fn lasting(e: &anyhow::Error) -> bool {
    e.downcast_ref::<Refused>().is_some()
        || e.downcast_ref::<HttpError>()
            .is_some_and(|h| matches!(h.status, 400 | 404 | 410 | 422))
}

/// An HTTP error of `service`, and what its body says.
#[cfg(any(test, feature = "testing"))]
pub fn http_error(service: Service, status: u16, body: &str) -> String {
    http_error_in(crate::i18n::ui(), service.label(), status, body)
}

pub fn http_error_in(lang: crate::i18n::Lang, name: &str, status: u16, body: &str) -> String {
    escouade_plugin_kit::errors::http_error_in(crate::i18n::kit(lang), name, status, body)
}

/// A path segment or a query value, percent-encoded (the tests' fake servers; the clients are the plugins').
#[cfg(any(test, feature = "testing"))]
pub fn encode(s: &str) -> String {
    escouade_base::text::percent_encode(s, false)
}

/// A project's links as the window sends them: one per service, each with a container, and each
/// column commented once.
pub fn checked_links(mut p: ProjectIntegrations) -> ProjectIntegrations {
    let mut seen = Vec::new();
    p.links.retain(|l| {
        let keep = !l.container.trim().is_empty() && !seen.contains(&l.service);
        if keep {
            seen.push(l.service);
        }
        keep
    });
    let mut columns = Vec::new();
    for c in p.comments {
        if !columns.contains(&c) {
            columns.push(c);
        }
    }
    p.comments = columns;
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request to `service`, its JSON answer read.
    async fn call(service: Service, rb: reqwest::RequestBuilder) -> Result<Value> {
        Ok(send_named(service.label(), rb).await?.0)
    }

    #[test]
    fn a_service_refusing_says_so_in_english() {
        use crate::i18n::Lang::En;
        assert_eq!(
            [
                http_error_in(En, "Jira", 401, ""),
                http_error_in(En, "GitHub", 403, r#"{"message":"Bad credentials"}"#),
                http_error_in(En, "Trello", 404, "model not found\n"),
                http_error_in(En, "Trello", 429, ""),
                http_error_in(En, "GitHub", 502, "<html>Bad gateway</html>"),
                http_error_in(
                    En,
                    "GitHub",
                    422,
                    r#"{"message":"Unprocessable Entity","errors":["Line could not be resolved"]}"#,
                ),
            ],
            [
                "Jira refuses these credentials (401)",
                "GitHub denies access (403) — Bad credentials",
                "Trello: not found (404) — model not found",
                "Trello limits the requests (429): try again in a moment",
                "GitHub: error 502",
                "GitHub: error 422 — Line could not be resolved",
            ]
        );
    }

    #[tokio::test]
    async fn a_refusal_that_asking_again_would_not_change_is_told_apart() {
        let server = fake::FakeServer::start().await;
        let http = reqwest::Client::new();
        for (status, lasts) in [
            (400, true),
            (404, true),
            (410, true),
            (422, true),
            (401, false),
            (403, false),
            (429, false),
            (500, false),
            (503, false),
        ] {
            server.on("GET", "/x", status, Value::Null);
            let e = call(Service::GITHUB, http.get(format!("{}/x", server.url)))
                .await
                .unwrap_err();
            assert_eq!(lasting(&e), lasts, "{status}");
            // It still reads as before.
            assert_eq!(e.to_string(), http_error(Service::GITHUB, status, ""));
        }
        // Not reached: it may be, later.
        let e = call(Service::GITHUB, http.get("http://"))
            .await
            .unwrap_err();
        assert!(e.to_string().starts_with("GitHub injoignable"), "{e}");
        assert!(!lasting(&e));
        assert!(lasting(&anyhow::Error::from(Refused("non".into()))));
        assert!(!lasting(&anyhow!("Aucun compte GitHub connecté")));
    }

    #[test]
    fn an_http_error_says_what_the_service_said() {
        assert_eq!(
            http_error(Service::JIRA, 401, ""),
            "Jira refuse ces identifiants (401)"
        );
        assert_eq!(
            http_error(
                Service::JIRA,
                400,
                r#"{"errorMessages":["Le champ 'sprint' n'existe pas."],"errors":{}}"#
            ),
            "Jira : erreur 400 — Le champ 'sprint' n'existe pas."
        );
        assert_eq!(
            http_error(
                Service::JIRA,
                400,
                r#"{"errorMessages":[],"errors":{"jql":"JQL invalide"}}"#
            ),
            "Jira : erreur 400 — JQL invalide"
        );
        assert_eq!(
            http_error(
                Service::GITHUB,
                403,
                r#"{"message":"Resource not accessible by personal access token"}"#
            ),
            "GitHub refuse l'accès (403) — Resource not accessible by personal access token"
        );
        assert_eq!(
            http_error(Service::TRELLO, 404, "model not found\n"),
            "Trello : introuvable (404) — model not found"
        );
        assert_eq!(
            http_error(Service::GITHUB, 502, "<html>Bad gateway</html>"),
            "GitHub : erreur 502"
        );
        assert!(http_error(Service::TRELLO, 429, "").contains("réessaie"));
    }

    #[test]
    fn segments_are_percent_encoded() {
        assert_eq!(encode("in progress/à"), "in%20progress%2F%C3%A0");
        assert_eq!(encode("claude-ready_1.0~"), "claude-ready_1.0~");
    }

    #[test]
    fn links_are_one_per_service_with_a_container() {
        let link = |s: Service, c: &str| SourceLink {
            service: s,
            container: c.into(),
            ..Default::default()
        };
        let p = checked_links(ProjectIntegrations {
            links: vec![
                link(Service::JIRA, "ATL"),
                link(Service::TRELLO, " "),
                link(Service::JIRA, "MOB"),
                link(Service::TRELLO, "b1"),
                link(Service::GITHUB, "acme/api"),
            ],
            comments: vec![Column::Done, Column::Review, Column::Done],
            ..Default::default()
        });
        let kept: Vec<&str> = p.links.iter().map(|l| l.container.as_str()).collect();
        assert_eq!(kept, ["ATL", "b1", "acme/api"]);
        assert_eq!(p.comments, [Column::Done, Column::Review]);
    }

    #[test]
    fn the_window_sees_who_is_connected_and_never_a_secret() {
        let mut a = Accounts::default();
        a.set(
            Service::TRELLO,
            Some(Account {
                key: "k".into(),
                token: "secret".into(),
                label: "@ada".into(),
                ..Default::default()
            }),
        );
        let v = serde_json::to_string(&a.views()).unwrap();
        assert!(!v.contains("secret"));
        let views = a.views();
        assert_eq!(views.len(), 7);
        assert!(!views[0].connected);
        assert_eq!(
            (views[1].connected, views[1].label.as_str()),
            (true, "@ada")
        );
    }
}
