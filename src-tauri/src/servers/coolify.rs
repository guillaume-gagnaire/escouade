//! The API of Coolify (v4), as « Installer un serveur » uses it (EX-4, ESC-878, `docs/TEAM-MULTI.md` § 5, P3): the
//! servers and the projects read, a service created from a compose file, its variables set, its start, its status and
//! the end of its log.
//!
//! - **The token** goes in `Authorization` alone, marked sensitive, to the origin it was typed for, in https (http on
//!   the loopback, for the tests); no redirect is followed, so it never reaches another address.
//! - **What Coolify answers is data**: its words are bounded and masked before anything shows them.
//! - The forms are those of Coolify's public source, and of `tests/fixtures/fake-coolify.mjs`, which plays them.

use std::time::Duration;

use base64::Engine as _;
use serde::Serialize;
use serde_json::{json, Value};

use crate::model::Settings;

/// How long a request may take: Coolify parses the compose file before it answers a creation.
const WAIT: Duration = Duration::from_secs(60);
/// The most an answer may weigh.
const MAX_BODY: usize = 8 * 1024 * 1024;
/// How much of Coolify's own words is shown.
const MAX_WORDS: usize = 300;

/// Why a request did not pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    /// The token refused (401).
    Token,
    /// The token lacks a permission, or the API is closed to it (403): Coolify's words.
    Permission(String),
    /// No answer.
    Net(String),
    /// It answers, but not as Coolify's API.
    NotCoolify,
    /// The domain is another resource's (409): its name, when Coolify says it.
    Domain(Option<String>),
    /// Another refusal, with its status.
    Other(u16, String),
}

/// A machine Coolify deploys on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Machine {
    pub uuid: String,
    pub name: String,
    /// Where it is reached: its address, or the one of Coolify for its own machine.
    pub host: String,
}

/// What a service to create is.
pub struct NewService<'a> {
    pub name: &'a str,
    pub description: &'a str,
    pub project: &'a str,
    pub environment: &'a str,
    pub server: &'a str,
    pub compose: &'a str,
    /// The compose service and its public address with the container's port (`https://domain:46480`).
    pub url: Option<(&'a str, String)>,
}

pub struct Coolify {
    http: reqwest::Client,
    origin: String,
    token: reqwest::header::HeaderValue,
    /// What is never shown: the token.
    secret: String,
}

impl Coolify {
    /// The API at `origin` (checked by the caller: https, or the loopback), with `token`.
    pub fn new(settings: &Settings, origin: &str, token: &str) -> Result<Coolify, ApiError> {
        let mut header = reqwest::header::HeaderValue::from_str(&format!("Bearer {token}"))
            .map_err(|_| ApiError::Token)?;
        header.set_sensitive(true);
        let http = crate::tls::app_builder(settings)
            .and_then(|b| {
                b.timeout(WAIT)
                    .redirect(reqwest::redirect::Policy::none())
                    .build()
            })
            .map_err(|e| ApiError::Net(said(&e)))?;
        Ok(Coolify {
            http,
            origin: origin.trim_end_matches('/').to_string(),
            token: header,
            secret: token.to_string(),
        })
    }

    async fn call(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, ApiError> {
        let mut request = self
            .http
            .request(method, format!("{}/api/v1{path}", self.origin))
            .header(reqwest::header::AUTHORIZATION, self.token.clone())
            .header(reqwest::header::ACCEPT, "application/json");
        if let Some(body) = &body {
            request = request.json(body);
        }
        let mut answer = request.send().await.map_err(|e| ApiError::Net(said(&e)))?;
        let status = answer.status();
        let mut bytes = Vec::new();
        while let Some(chunk) = answer.chunk().await.map_err(|e| ApiError::Net(said(&e)))? {
            if bytes.len() + chunk.len() > MAX_BODY {
                return Err(ApiError::NotCoolify);
            }
            bytes.extend_from_slice(&chunk);
        }
        let value = serde_json::from_slice::<Value>(&bytes);
        if status.is_success() {
            return value.map_err(|_| ApiError::NotCoolify);
        }
        let value = value.unwrap_or(Value::Null);
        let words = self.words(&value);
        Err(match status.as_u16() {
            401 => ApiError::Token,
            403 => ApiError::Permission(words),
            409 if value.get("conflicts").is_some() => ApiError::Domain(
                value["conflicts"][0]["resource_name"]
                    .as_str()
                    .map(|n| self.shown(n)),
            ),
            // A redirection, or a refusal that is no JSON: something else than the API answers there.
            300..=399 => ApiError::NotCoolify,
            404 if words.is_empty() => ApiError::NotCoolify,
            code => ApiError::Other(code, words),
        })
    }

    /// What Coolify says of a refusal: its message, then the first error of each field.
    fn words(&self, v: &Value) -> String {
        let mut out = v["message"].as_str().unwrap_or_default().to_string();
        if let Some(errors) = v["errors"].as_object() {
            for (field, e) in errors {
                let e = e
                    .as_str()
                    .or_else(|| e.get(0).and_then(Value::as_str))
                    .unwrap_or_default();
                out.push_str(&format!(" {field}: {e}"));
            }
        }
        self.shown(&out)
    }

    /// `text` as a screen may show it: on one line, masked, bounded.
    fn shown(&self, text: &str) -> String {
        let text = masked(text, &[&self.secret]);
        let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        line.chars().take(MAX_WORDS).collect()
    }

    async fn get(&self, path: &str) -> Result<Value, ApiError> {
        self.call(reqwest::Method::GET, path, None).await
    }

    async fn post(&self, path: &str, body: Value) -> Result<Value, ApiError> {
        self.call(reqwest::Method::POST, path, Some(body)).await
    }

    /// The machines that can take a deployment. Coolify's own has a name of its containers' network: it is reached by
    /// the host of Coolify's address then.
    pub async fn machines(&self) -> Result<Vec<Machine>, ApiError> {
        let list = self.get("/servers").await?;
        let own = escouade_cert::refusal::host_of(&self.origin).unwrap_or_default();
        let usable = |m: &&Value| {
            let is = |k: &str| {
                m.get(k)
                    .or_else(|| m["settings"].get(k))
                    .and_then(Value::as_bool)
                    .unwrap_or(true)
            };
            is("is_reachable") && is("is_usable")
        };
        Ok(list
            .as_array()
            .ok_or(ApiError::NotCoolify)?
            .iter()
            .filter(usable)
            .filter_map(|m| {
                let ip = m["ip"].as_str().unwrap_or_default().trim();
                let local = ip.is_empty()
                    || ip == "host.docker.internal"
                    || escouade_cert::refusal::is_local(ip);
                Some(Machine {
                    uuid: id_of(&m["uuid"])?,
                    name: self.shown(m["name"].as_str().unwrap_or_default()),
                    host: if local { own.clone() } else { ip.to_string() },
                })
            })
            .collect())
    }

    /// The project named `name` and its environment (« production », else the first), created when there is none.
    pub async fn project(&self, name: &str) -> Result<(String, String), ApiError> {
        let list = self.get("/projects").await?;
        let found = list
            .as_array()
            .ok_or(ApiError::NotCoolify)?
            .iter()
            .find(|p| p["name"].as_str().is_some_and(|n| same_name(n, name)))
            .and_then(|p| id_of(&p["uuid"]));
        let uuid = match found {
            Some(uuid) => uuid,
            None => {
                let made = self.post("/projects", json!({ "name": name })).await?;
                id_of(&made["uuid"]).ok_or(ApiError::NotCoolify)?
            }
        };
        let project = self.get(&format!("/projects/{uuid}")).await?;
        let names: Vec<&str> = project["environments"]
            .as_array()
            .map(|e| e.iter().filter_map(|e| e["name"].as_str()).collect())
            .unwrap_or_default();
        let environment = names
            .iter()
            .find(|n| **n == "production")
            .or(names.first())
            .ok_or_else(|| {
                ApiError::Other(
                    404,
                    tr!(
                        "Le projet {name} n’a aucun environnement.",
                        "The project {name} has no environment."
                    ),
                )
            })?
            .to_string();
        Ok((uuid, environment))
    }

    /// The service created, not started. Its id.
    pub async fn create(&self, new: &NewService<'_>) -> Result<String, ApiError> {
        let mut body = json!({
            "name": new.name,
            "description": new.description,
            "project_uuid": new.project,
            "environment_name": new.environment,
            "server_uuid": new.server,
            "docker_compose_raw":
                base64::engine::general_purpose::STANDARD.encode(new.compose),
            "instant_deploy": false,
        });
        if let Some((name, url)) = &new.url {
            body["urls"] = json!([{ "name": name, "url": url }]);
        }
        let made = self.post("/services", body).await?;
        id_of(&made["uuid"]).ok_or(ApiError::NotCoolify)
    }

    /// The variables of the service: `(name, value, secret)`. A secret one is locked: Coolify never shows it again.
    pub async fn variables(
        &self,
        service: &str,
        vars: &[(&str, &str, bool)],
    ) -> Result<(), ApiError> {
        let data: Vec<Value> = vars
            .iter()
            .map(|(key, value, secret)| {
                json!({ "key": key, "value": value, "is_literal": true, "is_shown_once": secret })
            })
            .collect();
        self.call(
            reqwest::Method::PATCH,
            &format!("/services/{service}/envs/bulk"),
            Some(json!({ "data": data })),
        )
        .await
        .map(|_| ())
    }

    /// The service deployed. One that runs already is left as it is.
    pub async fn start(&self, service: &str) -> Result<(), ApiError> {
        match self
            .post(&format!("/services/{service}/start"), json!({}))
            .await
        {
            Err(ApiError::Other(400, words)) if words.contains("already running") => Ok(()),
            other => other.map(|_| ()),
        }
    }

    /// The service's status (`starting:unhealthy`, `running:healthy`, `exited`…).
    pub async fn status(&self, service: &str) -> Result<String, ApiError> {
        let s = self.get(&format!("/services/{service}")).await?;
        Ok(s["status"].as_str().unwrap_or_default().to_string())
    }

    /// The end of the log of the compose service `name`.
    pub async fn log(&self, service: &str, name: &str, lines: usize) -> Result<String, ApiError> {
        let v = self
            .get(&format!(
                "/services/{service}/logs?sub_service_name={name}&lines={lines}"
            ))
            .await?;
        Ok(v["logs"].as_str().unwrap_or_default().to_string())
    }
}

/// An id of Coolify as it goes in a path: letters, digits and dashes alone.
fn id_of(v: &Value) -> Option<String> {
    v.as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 64
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        .map(str::to_string)
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The error of a request in its causes' words, without its address.
fn said(e: &reqwest::Error) -> String {
    let mut out = String::new();
    let mut cause: Option<&dyn std::error::Error> = std::error::Error::source(e);
    while let Some(c) = cause {
        let words = c.to_string();
        if !out.contains(&words) {
            if !out.is_empty() {
                out.push_str(": ");
            }
            out.push_str(&words);
        }
        cause = c.source();
    }
    if out.is_empty() {
        out = if e.is_timeout() {
            tr!("pas de réponse à temps", "no answer in time")
        } else {
            tr!("connexion impossible", "no connection")
        };
    }
    out.chars().take(MAX_WORDS).collect()
}

/// `text` without `secrets`, then without anything that looks like one (a named secret, a token of a known form, 32
/// bytes in hexadecimal).
pub fn masked(text: &str, secrets: &[&str]) -> String {
    let mut text = text.to_string();
    for s in secrets.iter().filter(|s| !s.is_empty()) {
        text = text.replace(s, escouade_base::secrets::MASK);
    }
    let text = escouade_base::secrets::mask_secrets(&text);
    // A claim key as `ESCOUADE_CLAIM_KEY` holds it, whoever drew it.
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    for c in text.chars().chain(std::iter::once('\0')) {
        if c.is_ascii_hexdigit() {
            run.push(c);
            continue;
        }
        if run.len() >= 64 {
            out.push_str(escouade_base::secrets::MASK);
        } else {
            out.push_str(&run);
        }
        run.clear();
        if c != '\0' {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_is_shown_without_its_secrets() {
        let key = "ab".repeat(32);
        let text =
            format!("start 7|tokenofthetest\nkey {key} end\nPASSWORD=hunter2hunter2 deadbeef");
        let shown = masked(&text, &["7|tokenofthetest"]);
        assert!(!shown.contains("tokenofthetest"), "{shown}");
        assert!(!shown.contains(&key), "{shown}");
        assert!(!shown.contains("hunter2"), "{shown}");
        assert!(
            shown.contains("deadbeef") && shown.contains("start "),
            "{shown}"
        );
    }

    #[test]
    fn an_id_never_changes_the_path() {
        assert_eq!(id_of(&json!("ab-12")).as_deref(), Some("ab-12"));
        for bad in ["", "../x", "a/b", "a?b", "a b"] {
            assert_eq!(id_of(&json!(bad)), None, "{bad}");
        }
    }
}
