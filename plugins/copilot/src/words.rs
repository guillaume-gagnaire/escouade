//! What Escouade knows of Copilot CLI beside its conversation: the arguments of its server, its modes, its models and
//! their prices, the month's credits, the answers its requests take, and the lines said in the app's language. All
//! pure, from what its real runs showed (Copilot CLI 1.0.98 on a Copilot Free account, docs/PROTOCOL.md, « Copilot
//! SDK »).

use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// The versions of the protocol Escouade speaks (`connect`): 3 (Copilot CLI up to 1.0.115) and 4 (SDK v2, Copilot CLI
/// 1.0.116 of 2026-11-25), whose `session.create` and `session.resume` take their options nested (`events`,
/// `permissions`, `interaction`, `inference`, `mcp`), the rest of the protocol as it was (`client::session_params`).
pub const PROTOCOLS: [u64; 2] = [3, 4];
/// The newest of them, the one the refusal names.
pub const PROTOCOL: u64 = 4;

/// The variables a token of GitHub reaches Copilot in, taken before its own sign-in.
pub const INHERITED_TOKENS: [&str; 3] = ["COPILOT_GITHUB_TOKEN", "GH_TOKEN", "GITHUB_TOKEN"];

/// The variables whose values Copilot strips from its commands, its MCP servers and its hooks (`--secret-env-vars`), in
/// its process and its interface alike: the tokens it may be given, and `ESCOUADE_MCP_TOKEN`, which it is not given
/// (the core's private file holds the token itself, from Escouade 2.2.0-beta.12), stripped all the same should it come.
/// Never `ESCOUADE_HOOK_TOKEN`: Copilot strips it from its hooks too (tried on 1.0.98), and `escouade-hook` needs it.
pub const SECRETS: &str = "GH_TOKEN,GITHUB_TOKEN,COPILOT_GITHUB_TOKEN,ESCOUADE_MCP_TOKEN";

/// Whether `path` is in what changes what Copilot runs, in the agent's folder `dir`: a folder `.copilot` anywhere under
/// it, its `.github/copilot` (its settings, their hooks) or `.github/hooks`, whatever the case and the names Windows takes
/// for them (`.copilot.`, `.copilot::$INDEX_ALLOCATION`). A write there is no work of the agent's: it runs with its next
/// session, or its next hook. What cannot be placed is in it.
pub fn in_its_settings(path: &str, dir: &str) -> bool {
    let parts = |s: &str| -> Option<Vec<String>> {
        let mut out: Vec<String> = Vec::new();
        for part in s.replace('\\', "/").to_lowercase().split('/') {
            let part = part.split(':').next().unwrap_or(part);
            // `..` before the trailing dots go, which would make it nothing and skip it.
            if part == ".." {
                out.pop()?;
                continue;
            }
            match part.trim_end_matches(['.', ' ']) {
                // `...`, `.. `: a name of dots and spaces alone, which Windows may read as another folder.
                "" if part.len() > 1 => return None,
                "" => {}
                p => out.push(p.to_string()),
            }
        }
        Some(out)
    };
    let (Some(p), Some(d)) = (parts(path), parts(dir)) else {
        return true;
    };
    let rest = p.strip_prefix(d.as_slice()).unwrap_or(&p);
    // Their short names under Windows too (`COPILO~1`, `GITHUB~1`).
    let named = |n: &String, long: &str, short: &str| n == long || n == short;
    rest.iter().any(|n| named(n, ".copilot", "copilo~1"))
        || rest
            .windows(2)
            .any(|w| named(&w[0], ".github", "github~1") && (w[1] == "copilot" || w[1] == "hooks"))
}

/// Whether a write of `path` always has a card, in the agent's folder `dir`: in `.git`, in Copilot's settings, and in what
/// any agent runs at its next start there (`.claude`, `.gemini`, `.husky`, `.mcp.json`…, ESC-895).
pub fn kept(path: &str, dir: &str) -> bool {
    escouade_acp::in_git_folder(path, dir)
        || escouade_acp::in_config_folder(path, dir)
        || in_its_settings(path, dir)
}

/// The variable the entry of Escouade 2.2.0-beta.1 to beta.11 named (`${ESCOUADE_MCP_TOKEN}`): set by no launch since
/// the core's private file holds the token (ESC-433), and among `SECRETS`, so that no command of Copilot's has it.
pub const TOKEN_VAR: &str = "ESCOUADE_MCP_TOKEN";

/// The name of Escouade's MCP server.
pub const SERVER: &str = escouade_acp::SERVER;

/// The models of its menu until a process of the account has listed them: those its real run on a Free account ran
/// (`gpt-6-luna` chosen by `auto`, `gpt-5-mini` taken by `session.model.switchTo`). Never `auto`, which picks a model
/// itself.
pub const MODELS: [(&str, &str); 2] = [("gpt-6-luna", "GPT-6 Luna"), ("gpt-5-mini", "GPT-5 mini")];

/// `fr` or `en`, as the app speaks.
pub(crate) fn said(lang: &str, fr: String, en: String) -> String {
    if lang == "fr" {
        fr
    } else {
        en
    }
}

/// The arguments of its server: no update of its own, no built-in MCP server (GitHub's, with the account), no
/// temporary folder open without a question, and the tokens kept from its commands.
pub fn server_args() -> Vec<String> {
    [
        "--server",
        "--stdio",
        "--no-auto-update",
        "--disable-builtin-mcps",
        "--disallow-temp-dir",
    ]
    .iter()
    .map(|s| s.to_string())
    .chain(std::iter::once(format!("--secret-env-vars={SECRETS}")))
    .collect()
}

/// Whether `model` takes a reasoning effort: never « auto », which picks the model itself (Copilot CLI 1.0.98 refuses
/// the session: « Reasoning effort is not supported when using the "auto" model », seen at ESC-52 with the account of
/// `copilot login`, which lists it first).
pub fn takes_effort(model: &str) -> bool {
    !model.eq_ignore_ascii_case("auto")
}

/// The permission mode of Copilot for Escouade's `mode` (`session.permissions.setMode`): `allow-all` without
/// permissions, else `manual`, Escouade's rules answering the safe requests themselves (`translate`). Never `assisted`:
/// experimental, and its judge failed on the real run.
pub fn permission_mode(mode: &str) -> &'static str {
    if mode == "bypassPermissions" {
        "allow-all"
    } else {
        "manual"
    }
}

/// The mode of Copilot's agent for Escouade's `mode` (`session.mode.set`): `plan` to plan, `autopilot` for « Auto » (it
/// goes on by itself up to the end of its task), else `interactive`.
pub fn agent_mode(mode: &str) -> &'static str {
    match mode {
        "plan" => "plan",
        "auto" => "autopilot",
        _ => "interactive",
    }
}

/// Whether `auth.getStatus` says Copilot is signed in as the account: an account of its own never on the GitHub CLI's
/// (`gh-cli`), which Copilot takes by itself without a sign-in of its own and is the same for every account.
pub fn signed_in(auth: &Value, own_home: bool) -> bool {
    auth["isAuthenticated"] == true && !(own_home && auth["authType"] == "gh-cli")
}

/// The models of the account as the menu takes them (the core's `ToldModel`): those of `models.list` (`listed`), else of
/// `session.model.list` (`of_session.list`), each with its efforts, whether it reads images and its multiplier; on a
/// Free account both are empty (tried), and the menu keeps its declared models, each with its tier of price
/// (`modelPriceCategories`). A model its policy disables is left out.
pub fn catalog(listed: Option<&Value>, of_session: Option<&Value>) -> Vec<Value> {
    let tiers: Vec<(String, String)> = of_session
        .and_then(|s| s["modelPriceCategories"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|c| {
            Some((
                c["id"].as_str()?.to_string(),
                c["priceCategory"].as_str()?.to_string(),
            ))
        })
        .collect();
    let tier = |id: &str| tiers.iter().find(|(m, _)| m == id).map(|(_, t)| t.clone());
    let list = listed
        .and_then(|l| l["models"].as_array())
        .filter(|a| !a.is_empty())
        .or_else(|| of_session.and_then(|s| s["list"].as_array()))
        .cloned()
        .unwrap_or_default();
    let mut models: Vec<Value> = list
        .iter()
        .filter(|m| m["policy"]["state"] != "disabled")
        .filter_map(|m| {
            let id = m["id"].as_str()?;
            let multiplier = match &m["billing"]["multiplier"] {
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            };
            let efforts: Vec<String> = m["supportedReasoningEfforts"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| e.as_str().map(str::to_string))
                .collect();
            let price = m["modelPickerPriceCategory"]
                .as_str()
                .map(str::to_string)
                .or_else(|| tier(id));
            Some(json!({
                "id": id,
                "label": m["name"].as_str().unwrap_or(id),
                "efforts": efforts,
                "defaultEffort": m["defaultReasoningEffort"].as_str(),
                "images": m["capabilities"]["supports"]["vision"] == true,
                "default": false,
                "price": price,
                "multiplier": multiplier,
            }))
        })
        .collect();
    if models.is_empty() {
        models = MODELS
            .iter()
            .map(|&(id, label)| {
                json!({
                    "id": id, "label": label, "efforts": [], "defaultEffort": null, "images": false,
                    "default": false, "price": tier(id),
                })
            })
            .collect();
    }
    if let Some(first) = models.first_mut() {
        first["default"] = json!(true);
    }
    models
}

/// The paths the read or the write `r` (a `permissionRequest`) touches: as asked (`path`, `fileName`, those of `fileEdits`, a
/// move's two ends) and as Copilot resolved it (`resolvedPath`, links followed).
pub fn paths_of(r: &Value) -> Vec<&str> {
    let mut paths: Vec<&str> = ["path", "fileName", "resolvedPath"]
        .iter()
        .filter_map(|k| r[*k].as_str())
        .filter(|p| !p.is_empty())
        .collect();
    for edit in r["fileEdits"].as_array().into_iter().flatten() {
        paths.extend(
            ["before", "after"]
                .iter()
                .filter_map(|k| edit[*k]["path"].as_str()),
        );
    }
    paths
}

/// « Projet privé » (ESC-140): whether the permission `r` Copilot asks (its `permissionRequest`) names a path of `fence`
/// (as Copilot names them): the path read or written, those its command may touch (`possiblePaths`, a list, and
/// `resolvedPaths`, what each resolves to by its spelling), where it runs, or its command's text. Copilot asks
/// for any path out of the agent's folder but in « Tout accepter » (`allow-all`), where nothing is asked, and a command
/// can reach a path it does not name: a guard of Escouade's, not a barrier.
pub fn fenced(r: &Value, fence: &[String]) -> bool {
    if fence.is_empty() {
        return false;
    }
    let mut texts = paths_of(r);
    texts.extend(
        ["fullCommandText", "resolvedWorkingDirectory"]
            .iter()
            .filter_map(|k| r[*k].as_str()),
    );
    texts.extend(
        r["possiblePaths"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str),
    );
    for (spelled, resolved) in r["resolvedPaths"].as_object().into_iter().flatten() {
        texts.push(spelled);
        texts.extend(resolved.as_str());
    }
    texts
        .iter()
        .any(|t| fence.iter().any(|p| escouade_acp::names(t, p)))
}

/// The identifiers of the commands the permission `r` asks (`commands[].identifier`), what « Pour cette session » remembers.
pub fn commands_of(r: &Value) -> Vec<&str> {
    r["commands"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["identifier"].as_str())
        .collect()
}

/// The paths the command `r` may touch, as Copilot read them in it, a relative one from the folder it runs in (else `cwd`,
/// the agent's), and as it resolved each.
pub fn touched(r: &Value, cwd: &str) -> Vec<String> {
    let from = r["resolvedWorkingDirectory"].as_str().unwrap_or(cwd);
    let asked = r["possiblePaths"].as_array().into_iter().flatten();
    let resolved = r["resolvedPaths"].as_object().into_iter().flatten();
    asked
        .chain(resolved.map(|(_, p)| p))
        .filter_map(Value::as_str)
        .map(|p| {
            let rooted = p.starts_with(['/', '\\']) || p.as_bytes().get(1) == Some(&b':');
            if rooted {
                p.to_string()
            } else {
                format!("{from}/{p}")
            }
        })
        .collect()
}

/// Whether the command `r` may write where Escouade always asks (`kept`): a path Copilot read in it, the folder it runs in,
/// or a word of its text, quotes and escapes taken off, the value of an option among them. A word only its shell can read (a
/// pattern, a variable, a substitution) may name one. A guard, not a barrier: what a script writes is not seen.
pub fn may_write_kept(r: &Value, cwd: &str) -> bool {
    let there = |p: &str| kept(p, cwd);
    let text = r["fullCommandText"].as_str().unwrap_or_default();
    if text.contains(['*', '?', '[', '{', '$', '%', '`', '~'])
        || r["resolvedWorkingDirectory"].as_str().is_some_and(there)
        || touched(r, cwd).iter().any(|p| there(p))
    {
        return true;
    }
    // A backslash separates the folders of a path, or escapes a letter: read both ways.
    [text.to_string(), text.replace('\\', "")]
        .iter()
        .any(|text| {
            text.replace(['"', '\'', '^'], "")
                .split(|c: char| c.is_whitespace() || ";|&<>()=,".contains(c))
                .filter(|word| !word.is_empty())
                .any(|word| {
                    // `-t.claude`: an option and its value in one word.
                    let value = word.find('.').filter(|_| word.starts_with('-'));
                    there(word) || value.is_some_and(|i| there(&word[i..]))
                })
        })
}

/// What the agent is told of a permission `fenced` refused.
pub fn fence_refusal(lang: &str) -> String {
    said(
        lang,
        "Refusé par Escouade : ce chemin est celui d’un autre projet, et l’un des deux est privé."
            .into(),
        "Refused by Escouade: this path is another project’s, and one of the two is private."
            .into(),
    )
}

/// The answer « Pour cette session » to the permission `data` (`permission.requested`): what it is remembered for, by
/// its kind. Never `approve-permanently` nor `approve-for-location`, which write a rule of their own in Copilot's
/// config (decided by the user on 2026-10-18). A write and a command go for once: Copilot's own approval would cover every
/// path, those of `kept` too, so the client remembers them (`Agent::writes_allowed`, `Agent::commands_allowed`).
pub fn session_approval(data: &Value) -> Value {
    let r = &data["permissionRequest"];
    let approval = match r["kind"].as_str().unwrap_or_default() {
        "read" => json!({ "kind": "read" }),
        "mcp" => json!({ "kind": "mcp", "serverName": r["serverName"], "toolName": r["toolName"] }),
        "url" => {
            let host = r["url"].as_str().and_then(host_of);
            return match host {
                Some(domain) => json!({ "kind": "approve-for-session", "domain": domain }),
                None => json!({ "kind": "approve-once" }),
            };
        }
        _ => return json!({ "kind": "approve-once" }),
    };
    json!({ "kind": "approve-for-session", "approval": approval })
}

/// The host of an address, in lower case. An address it cannot tell, a name beyond ASCII among them, has none: its
/// permission goes for once. By hand: the crate `url` would bring macros out of the closed list (`rust_native.json`).
pub(crate) fn host_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme_ok = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    let authority = rest[..end].rsplit('@').next()?;
    let host = match authority.strip_prefix('[') {
        Some(v6) => format!("[{}]", v6.split_once(']')?.0),
        None => authority.split(':').next()?.to_string(),
    };
    let host_ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '[' | ']' | ':'));
    (scheme_ok && host_ok).then(|| host.to_ascii_lowercase())
}

/// The values of a form (`elicitation.requested`) from its card: each field's answer (by the question the card made of
/// it, `input.questions[].id` its field), as its schema types it.
pub fn form_content(schema: &Value, input: &Value) -> Value {
    let props = &schema["properties"];
    let mut out = Map::new();
    for q in input["questions"].as_array().into_iter().flatten() {
        let (Some(field), Some(text)) = (q["id"].as_str(), q["question"].as_str()) else {
            continue;
        };
        let Some(answer) = input["answers"][text].as_str().map(str::trim) else {
            continue;
        };
        if answer.is_empty() {
            continue;
        }
        let value = match props[field]["type"].as_str() {
            Some("number") => answer
                .replace(',', ".")
                .parse::<f64>()
                .ok()
                .and_then(serde_json::Number::from_f64)
                .map(Value::Number),
            Some("integer") => answer.parse::<i64>().ok().map(Value::from),
            Some("boolean") => Some(json!(is_yes(answer))),
            Some("array") => Some(json!(answer
                .split(", ")
                .map(str::to_string)
                .collect::<Vec<_>>())),
            _ => None,
        }
        .unwrap_or_else(|| json!(answer));
        out.insert(field.to_string(), value);
    }
    Value::Object(out)
}

/// Whether the answer to a field yes or no says yes, in either language.
pub fn is_yes(answer: &str) -> bool {
    ["fr", "en"].iter().any(|l| answer == yes(l)) || answer.eq_ignore_ascii_case("true")
}

pub fn yes(lang: &str) -> String {
    said(lang, "Oui".into(), "Yes".into())
}

pub fn no(lang: &str) -> String {
    said(lang, "Non".into(), "No".into())
}

/// Refused: the protocol of its server is not the one Escouade speaks.
pub fn protocol_refused(lang: &str, version: &Value) -> String {
    let ours = PROTOCOL;
    said(
        lang,
        format!("Copilot CLI parle le protocole {version}, Escouade le protocole {ours} : mets Copilot CLI à jour (npm install -g @github/copilot@latest)."),
        format!("Copilot CLI speaks protocol {version}, Escouade protocol {ours}: update Copilot CLI (npm install -g @github/copilot@latest)."),
    )
}

/// Refused: no account is signed in to Copilot (an account of its own on the GitHub CLI's is not).
pub fn not_signed_in(lang: &str) -> String {
    said(
        lang,
        "Copilot CLI n’est connecté à aucun compte GitHub sur ce compte : connecte-le dans Réglages › Comptes et harness (« Se connecter… », copilot login).".into(),
        "Copilot CLI isn’t signed in to any GitHub account on this account: sign it in in Settings › Accounts and harnesses (“Sign in…”, copilot login).".into(),
    )
}

/// No session opened for the agent (`session.create` refused): what Copilot CLI said.
pub fn session_refused(lang: &str, e: &str) -> String {
    said(
        lang,
        format!("Copilot CLI n’a pas ouvert la session de l’agent : {e}"),
        format!("Copilot CLI didn’t open the agent’s session: {e}"),
    )
}

/// The month's credits, read: how much is used (0 to 100, one decimal) and when they are given again (epoch ms).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Credits {
    pub pct: f64,
    pub resets_at: i64,
}

impl Credits {
    /// As a meter of `usage::parse_windows` (`QuotaMeter`).
    pub fn meter(self) -> Value {
        json!({ "minutes": null, "pct": self.pct, "resetsAt": self.resets_at })
    }
}

/// The month's credits as Copilot's quota says them (`quotaSnapshots` of each `assistant.usage` and of
/// `account.getQuota`, `snapshots` of `session.quota.get`), read at `now` (epoch ms): those of `chat` (the AI credits,
/// with a billing by tokens), else of `premium_interactions`; none when the plan has no limit or none is told.
pub fn credits(snapshots: &Value, now: i64) -> Option<Credits> {
    let told = |k: &str| {
        let s = snapshots.get(k).filter(|s| s.is_object())?;
        (s["remainingPercentage"].is_number() && s["entitlementRequests"].as_f64() != Some(0.0))
            .then_some(s)
    };
    let s = told("chat").or_else(|| told("premium_interactions"))?;
    if s["isUnlimitedEntitlement"] == true {
        return None;
    }
    let remaining = s["remainingPercentage"].as_f64()?.clamp(0.0, 100.0);
    let told_reset = s["resetDateEpochMs"].as_i64().or_else(|| {
        s["resetDate"]
            .as_str()
            .and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok())
            .map(|d| d.timestamp_millis())
    });
    // `account.getQuota` says the time of its reading (tried): the credits are given again on the first of the month
    // (UTC), as the turns' snapshots say.
    let resets_at = told_reset
        .filter(|&t| t > now + 60_000)
        .unwrap_or_else(|| next_month(now));
    Some(Credits {
        pct: ((100.0 - remaining) * 10.0).round() / 10.0,
        resets_at,
    })
}

/// The first of the month after `now` (epoch ms), at midnight UTC.
pub fn next_month(now: i64) -> i64 {
    use chrono::{Datelike, TimeZone};
    let d = chrono::Utc
        .timestamp_millis_opt(now)
        .single()
        .unwrap_or_else(chrono::Utc::now);
    let (y, m) = if d.month() == 12 {
        (d.year() + 1, 1)
    } else {
        (d.year(), d.month() + 1)
    };
    chrono::Utc
        .with_ymd_and_hms(y, m, 1, 0, 0, 0)
        .single()
        .map_or(now, |t| t.timestamp_millis())
}

/// The question of the card of a session's ceiling of credits reached (`session_limits_exhausted.requested`:
/// `usedAiCredits` of `maxAiCredits`).
pub fn limit_question(lang: &str, data: &Value) -> String {
    let n = |k: &str| {
        let v = data[k].as_f64().unwrap_or(0.0);
        let s = format!("{v:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    let (used, max) = (n("usedAiCredits"), n("maxAiCredits"));
    said(
        lang,
        format!("Le plafond de crédits d’IA de la session est atteint ({used} sur {max}). Que faire de l’appel en attente ?"),
        format!("The session’s ceiling of AI credits is reached ({used} of {max}). What about the call waiting?"),
    )
}

/// The choices of that card, each with the answer it gives Copilot (`session.ui.handlePendingSessionLimitsExhausted`):
/// the ceiling raised by as much again, lifted, or the call given up.
pub fn limit_choices(lang: &str, data: &Value) -> Vec<(String, Value)> {
    let max = data["maxAiCredits"].as_f64().unwrap_or(0.0);
    let mut out = Vec::new();
    if max > 0.0 {
        out.push((
            said(
                lang,
                format!("Ajouter {max} crédits"),
                format!("Add {max} credits"),
            ),
            json!({ "action": "add", "additionalAiCredits": max }),
        ));
    }
    out.push((
        said(lang, "Lever le plafond".into(), "Lift the ceiling".into()),
        json!({ "action": "unset" }),
    ));
    out.push((
        said(lang, "Arrêter là".into(), "Stop here".into()),
        json!({ "action": "cancel" }),
    ));
    out
}

/// The answer to that card: the choice `answer` names, in either language; none known, the call is given up.
pub fn limit_answer(data: &Value, answer: &str) -> Value {
    ["fr", "en"]
        .iter()
        .flat_map(|l| limit_choices(l, data))
        .find(|(label, _)| label == answer)
        .map_or_else(|| json!({ "action": "cancel" }), |(_, r)| r)
}

/// The prices of the account's models, by their id (`billing.tokenPrices` of `models.list`: AI credits per batch of
/// tokens), for the calls whose cost Copilot does not tell.
pub fn prices(listed: &Value) -> HashMap<String, Value> {
    listed["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let p = m["billing"]["tokenPrices"].clone();
            p.is_object()
                .then(|| Some((m["id"].as_str()?.to_string(), p)))
                .flatten()
        })
        .collect()
}

/// What one call of the model cost, in nano-AIU (`assistant.usage`): Copilot's (`copilotUsage.totalNanoAiu`), else the
/// sum of its details (`tokenDetails`: tokens by batch), else its tokens at its model's prices (`prices`). A credit is
/// 10⁹ nano-AIU, checked at point 0.
pub fn call_nano(usage: &Value, prices: &HashMap<String, Value>) -> u64 {
    let told = &usage["copilotUsage"];
    if let Some(n) = told["totalNanoAiu"].as_u64() {
        return n;
    }
    let by_batch = |count: f64, size: f64, per_batch: f64| {
        if size > 0.0 {
            count / size * per_batch
        } else {
            0.0
        }
    };
    if let Some(details) = told["tokenDetails"].as_array().filter(|d| !d.is_empty()) {
        let f = |d: &Value, k: &str| d[k].as_f64().unwrap_or(0.0);
        return details
            .iter()
            .map(|d| by_batch(f(d, "tokenCount"), f(d, "batchSize"), f(d, "costPerBatch")))
            .sum::<f64>()
            .round() as u64;
    }
    let Some(p) = usage["model"].as_str().and_then(|m| prices.get(m)) else {
        return 0;
    };
    let n = |k: &str| usage[k].as_f64().unwrap_or(0.0);
    let price = |k: &str| p[k].as_f64().unwrap_or(0.0);
    let size = p["batchSize"].as_f64().unwrap_or(1_000_000.0);
    let (read, write) = (n("cacheReadTokens"), n("cacheWriteTokens"));
    let fresh = (n("inputTokens") - read - write).max(0.0);
    let credits = by_batch(fresh, size, price("inputPrice"))
        + by_batch(read, size, price("cacheReadPrice"))
        + by_batch(write, size, price("cacheWritePrice"))
        + by_batch(n("outputTokens"), size, price("outputPrice"));
    (credits * 1e9).round() as u64
}
