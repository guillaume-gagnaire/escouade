//! Escouade en voiture, the core's part (CAR-1, ESC-723; `docs/CAR.md` § 5 to 8, spec « a-distance/en-voiture »): a
//! « WhatsApp » of the agents that run, which the user calls by voice from CarPlay or Android Auto. The native app
//! draws; the core knows and refuses:
//!
//! - **`Origin`** (`typed`, `dictated`, `car`): how a message of the user came, set by its caller (never read in its
//!   text), kept with the message (its item's `origin` in the conversation, the Overseer's `UserMessage`) and shown
//!   (« dicté en voiture »).
//! - **`Drives`**: whether a paired device says its user drives (`device_car_state`), in memory alone, off by itself
//!   after `DRIVING_TTL_MS` without news.
//! - **`car_agents`**: the list of § 5.1 (the Overseer first when it is on, then the agents that wait for the user,
//!   then those at work, the latest first in each; neither the finished nor the stopped, nor a ticket to test, nor a
//!   private project; `MAX_LINES`; never a message's text); `servers.aggregateView` to `false`: numbers alone.
//! - **The car's instruction** (§ 6.1), added to `<escouade-voice>` of a `car` message, and **`ear_text`** (§ 6.2),
//!   the core's guard on what is said.
//! - **The refusals of § 7.2**: no green light from the car, neither by the Overseer nor for an agent. A turn born of a
//!   `car` message (`AgentMeta::car`) is refused the tools of `GREEN_LIGHTS`, and its request goes to the box « À
//!   toi »; a device that drives is refused the commands that give one (`Core::car_gate`); a `car` message never goes
//!   to an agent that acts without asking (`acts_alone`): it waits in « À toi ».
//! - **`servers.carMode`** (C5): true by default, false under `servers.contentlessNotifications`; off, the list and the
//!   car's voice are refused for this space; `voice.dictation` off refuses the voice too.

use crate::core::Core;
use crate::i18n::Lang;
use crate::locks::{AGGREGATE_VIEW, CAR_MODE, CONTENTLESS, DICTATION};
use crate::model::{now_ms, AgentStatus, Column};
use anyhow::{bail, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;

/// How long a device's « I drive » holds without news: it says it again every 10 minutes (§ 8.1).
pub const DRIVING_TTL_MS: i64 = 15 * 60 * 1000;
/// The most lines of the car's list (§ 5.1).
pub const MAX_LINES: usize = 12;
/// The most characters said of a turn (§ 6.2).
pub const EAR_MAX: usize = 600;

// ---------- the origin of a message ----------

/// How a message of the user came: typed, dictated (the app's dictation), or said in the car. Set by the caller (the
/// native app of the car), never deduced from the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    #[default]
    Typed,
    Dictated,
    Car,
}

impl Origin {
    /// The `origin` of its item in the conversation (`push_user_from`): none for a typed one.
    pub fn kind(self) -> Option<&'static str> {
        match self {
            Origin::Typed => None,
            Origin::Dictated => Some("dictated"),
            Origin::Car => Some("car"),
        }
    }

    pub fn is_car(self) -> bool {
        self == Origin::Car
    }
}

// ---------- whether the user drives ----------

/// The devices whose user drives, by device id: when they last said so. In memory alone (§ 8.1).
#[derive(Default)]
pub struct Drives {
    since: Mutex<HashMap<String, i64>>,
}

impl Drives {
    /// `device` says its user drives (`driving`) or no longer does, at `now`.
    pub fn set(&self, device: &str, driving: bool, now: i64) {
        let mut m = self.since.lock();
        if driving {
            m.insert(device.to_string(), now);
        } else {
            m.remove(device);
        }
    }

    /// Whether `device`'s user drives at `now`: said within `DRIVING_TTL_MS`. One gone stale is forgotten.
    pub fn driving(&self, device: &str, now: i64) -> bool {
        let mut m = self.since.lock();
        m.retain(|_, at| now - *at < DRIVING_TTL_MS);
        m.contains_key(device)
    }
}

// ---------- what the agent is told, and what is said of its turn ----------

/// The car's instruction (§ 6.1), in the agent's language.
pub fn instruction(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => "L’utilisateur conduit : le plus important d’abord, une seule question, fermée si possible ; ce qui demande à voir, dis « je te le garde pour le téléphone ». Rien ne se valide, ne se lance ni ne s’autorise depuis la voiture : ce qui le demande attend dans « À toi ».",
        Lang::En => "The user is driving: what matters most first, a single question, closed if possible; for what needs to be seen, say “I’ll keep it for your phone”. Nothing is validated, launched or allowed from the car: what needs it waits in “For you”.",
    }
}

/// `text` as a `car` message is sent to the agent: the voice conversation's instruction with the car's, in one
/// `<escouade-voice>` (the window shows the message without it).
pub fn with_instruction(lang: Lang, text: &str) -> String {
    use crate::voice::spoken::{instruction as voice, INSTRUCTION_CLOSE};
    let voice = voice(lang);
    let open = voice.trim_end_matches(INSTRUCTION_CLOSE);
    format!(
        "{}\n\n{open} {}{INSTRUCTION_CLOSE}",
        text.trim_end(),
        instruction(lang)
    )
}

/// What a block taken out of what is said becomes.
fn detail(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => "du détail, sur ton téléphone",
        Lang::En => "some detail, on your phone",
    }
}

/// Said of a turn without a passage for the ear.
pub fn no_passage(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => "C’est fait. La réponse est sur ton téléphone.",
        Lang::En => "Done. The answer is on your phone.",
    }
}

/// Said of a turn that ended on an error.
pub fn failed(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => "L’agent s’est arrêté sur une erreur.",
        Lang::En => "The agent stopped on an error.",
    }
}

/// What is said in the car of a turn whose whole answer is `answer` (§ 6.2): its passage `<spoken>`, under the guard
/// of `ear_guard`; « C'est fait… » without one; « L'agent s'est arrêté… » when the turn `error`ed.
pub fn ear_text(lang: Lang, answer: &str, error: bool) -> String {
    if error {
        return failed(lang).to_string();
    }
    let Some(passage) = passage(answer) else {
        return no_passage(lang).to_string();
    };
    let said = ear_guard(lang, passage);
    if said.is_empty() {
        no_passage(lang).to_string()
    } else {
        said
    }
}

/// The last passage `<spoken>` of `text`, raw (one whose end was cut off runs to the end).
pub(crate) fn passage(text: &str) -> Option<&str> {
    use crate::voice::spoken::{CLOSE, OPEN};
    let start = text.rfind(OPEN)? + OPEN.len();
    let inner = match text[start..].find(CLOSE) {
        Some(i) => &text[start..start + i],
        None => &text[start..],
    };
    (!inner.trim().is_empty()).then_some(inner)
}

/// The guard of what is said (§ 6.2): the code blocks and the tables become « du détail, sur ton téléphone », the
/// Markdown is read as words, the paths and the addresses are taken out, and it is cut past `EAR_MAX` characters.
pub fn ear_guard(lang: Lang, text: &str) -> String {
    let mut kept: Vec<String> = Vec::new();
    let mut fence: Option<&str> = None;
    let mut in_table = false;
    let said_detail = |kept: &mut Vec<String>| {
        if kept.last().map(String::as_str) != Some(detail(lang)) {
            kept.push(detail(lang).to_string());
        }
    };
    for line in text.lines() {
        let t = line.trim();
        if let Some(f) = fence {
            if t.starts_with(f) {
                fence = None;
            }
            continue;
        }
        if let Some(f) = ["```", "~~~"].into_iter().find(|f| t.starts_with(f)) {
            fence = Some(f);
            said_detail(&mut kept);
            continue;
        }
        let table = t.starts_with('|') && t.len() > 1;
        if table {
            if !in_table {
                said_detail(&mut kept);
            }
            in_table = true;
            continue;
        }
        in_table = false;
        kept.push(line.to_string());
    }
    let words = crate::voice::spoken::for_the_ear(&kept.join("\n"));
    let words: Vec<&str> = words.split_whitespace().filter(|w| !unsaid(w)).collect();
    let mut out = words.join(" ");
    for p in [" ,", " .", " ;", " :", " !", " ?"] {
        out = out.replace(p, &p[1..]);
    }
    cut(out.trim(), EAR_MAX)
}

/// A word not to say: a path, an address (a link, a mail), a file's name.
fn unsaid(word: &str) -> bool {
    let w = word.trim_matches(|c: char| {
        matches!(
            c,
            '(' | ')' | '«' | '»' | '"' | '\'' | ',' | ';' | ':' | '!' | '?'
        )
    });
    let w = w.trim_end_matches('.');
    if w.is_empty() {
        return false;
    }
    let lower = w.to_ascii_lowercase();
    if lower.contains("://") || lower.starts_with("www.") {
        return true;
    }
    if w.contains('@') && w.contains('.') {
        return true;
    }
    // A path: a separator between two characters of a name (« et/ou » is said).
    let path = (w.contains('\\')
        || w.matches('/').count() >= 2
        || w.starts_with('/')
        || w.starts_with("./")
        || w.starts_with("~/"))
        || (w.contains('/') && w.contains('.'));
    if path {
        return true;
    }
    // A file's name: a known extension.
    const FILES: &[&str] = &[
        "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "svelte", "md", "json", "toml", "yml",
        "yaml", "py", "go", "java", "kt", "swift", "css", "html", "sh", "ps1", "txt", "lock",
        "sql", "xml", "env", "log", "c", "h", "cpp",
    ];
    if let Some((stem, ext)) = w.rsplit_once('.') {
        if !stem.is_empty() && FILES.contains(&ext.to_ascii_lowercase().as_str()) {
            return true;
        }
    }
    false
}

/// `text` cut to `max` characters: at the end of its last sentence within them when that keeps half of it, else at
/// its last space, « … » after.
fn cut(text: &str, max: usize) -> String {
    let Some((at, _)) = text.char_indices().nth(max) else {
        return text.to_string();
    };
    let head = &text[..at];
    let sentence = head
        .char_indices()
        .filter(|(i, c)| matches!(c, '.' | '!' | '?') && head[i + c.len_utf8()..].starts_with(' '))
        .map(|(i, c)| i + c.len_utf8())
        .next_back();
    if let Some(end) = sentence.filter(|e| *e * 2 >= head.len()) {
        return head[..end].to_string();
    }
    let end = head.rfind(' ').unwrap_or(head.len());
    format!("{}…", head[..end].trim_end())
}

// ---------- what no car gives ----------

/// The tools of Escouade's MCP server that give a green light (§ 7.1): authorize (« oui » to a permission, a plan),
/// approve, validate, launch a ticket or an agent, delete, publish, add an instruction, answer a request in the
/// user's stead, change what runs on its own. `answer_permission` is one only when it allows.
pub const GREEN_LIGHTS: &[&str] = &[
    "add_directive",
    "answer_ask",
    "answer_permission",
    "approve_ticket",
    "create_agent",
    "create_scheduled_task",
    "delete_agent",
    "delete_folder",
    "delete_scheduled_task",
    "delete_ticket",
    "forget_memory",
    "move_ticket",
    "resume_ticket",
    "set_board",
    "settle_inbox_view",
    "share_docs",
    "start_ticket",
    "update_scheduled_task",
];

/// Whether a call of `tool` with `args` gives a green light: refused to a turn born in the car.
pub fn green_light(tool: &str, args: Option<&Map<String, Value>>) -> bool {
    if !GREEN_LIGHTS.contains(&tool) {
        return false;
    }
    if tool == "answer_permission" {
        // « Refuser » is permitted from the car.
        let decision = args
            .and_then(|a| a.get("decision"))
            .and_then(Value::as_str)
            .unwrap_or("");
        return !decision.eq_ignore_ascii_case("deny");
    }
    true
}

/// Whether an agent in `mode` acts without asking at all (Bypass, which a harness that declares no mode runs in): a
/// `car` message never goes to it (§ 7.1, C8). « Auto », the agents' default, still asks for what its classifier
/// does not judge safe, and that is refused from the car: the message goes (asked on ESC-723: « Bypass seul »).
pub fn acts_alone(mode: &str) -> bool {
    mode == crate::bypass::BYPASS
}

/// What the car is told when it asks for a green light: it waits in « À toi ».
pub fn refused_text(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => "Depuis la voiture : déposé dans À toi. Escouade refuse les feux verts depuis la voiture (autoriser, approuver un plan, valider, lancer, supprimer, publier, ajouter une consigne) ; la demande attend l’utilisateur dans « À toi », pour son téléphone, à l’arrêt. Dis-lui « je te le garde pour le téléphone ».",
        Lang::En => "From the car: left in For you. Escouade refuses green lights from the car (allow, approve a plan, validate, launch, delete, publish, add an instruction); the request waits for the user in “For you”, for their phone, once stopped. Tell them “I’ll keep it for your phone”.",
    }
}

/// What the car says of an agent that waits for a permission (an agent in « Auto » that asks): it is answered once
/// stopped, never from the car (§ 7.1).
pub fn asking_text(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => "Il te demande quelque chose, tu répondras à l’arrêt.",
        Lang::En => "It is asking you something; you’ll answer once stopped.",
    }
}

/// What the car is told of a message kept for an agent that acts without asking.
pub fn kept_text(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => "Il agit sans te demander : je te le garde pour le téléphone.",
        Lang::En => "It acts without asking you: I’ll keep it for your phone.",
    }
}

/// A request's title within its bound.
fn cut_title(title: &str) -> String {
    let max = crate::asks::TITLE_MAX;
    match title.char_indices().nth(max - 1) {
        Some((at, _)) => format!("{}…", &title[..at]),
        None => title.to_string(),
    }
}

// ---------- the list ----------

/// Where an agent of the list stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CarState {
    /// It waits for the user: a permission, a question, a plan.
    Waiting,
    /// It works.
    Working,
    /// At rest, there to be called (its turn ended, it was stopped or it failed): a contact does not leave the list.
    Ready,
}

/// A line of the car's list: never a message's text.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CarAgent {
    pub id: String,
    pub name: String,
    /// Its project's name; none for the Overseer.
    pub project: Option<String>,
    pub state: CarState,
    pub overseer: bool,
    /// The squad lead of its project (`Project.chef`): always listed, right after the Overseer.
    pub chef: bool,
    /// The face of its line (ESC-836, `design/car-2-4`): its project's colour, as the app keeps it
    /// (`oklch(0.72 0.12 48)` or `#rrggbb`), and its tile's letters (« Lettres de la tuile », else the initials
    /// of its name). None for the Overseer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub letters: Option<String>,
    /// The key and the title of its ticket, its name in the car in place of its worktree's; none without a ticket.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ticket: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// The car's list (`car_agents`).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CarAgents {
    /// Numbers alone (`servers.aggregateView` to `false`): no line.
    pub counts_only: bool,
    /// The agents that wait for the user, and those at work (the Overseer counted in neither).
    pub waiting: usize,
    pub working: usize,
    pub agents: Vec<CarAgent>,
}

impl Core {
    /// Why the car is refused on this space: `servers.carMode` to `false`, or the notifications without content
    /// (C5). `voice`: the call by voice too, which `voice.dictation` off refuses as well.
    pub fn car_refusal(&self, voice: bool) -> Option<String> {
        let locks = self.locks.read();
        if locks.value(CAR_MODE) == Some(&Value::Bool(false))
            || locks.value(CONTENTLESS) == Some(&Value::Bool(true))
        {
            return Some(tr!(
                "Escouade en voiture est interdit sur cet espace par sa stratégie (servers.carMode).",
                "Escouade in the car is denied on this space by its policy (servers.carMode)."
            ));
        }
        if voice && locks.value(DICTATION) == Some(&Value::Bool(false)) {
            return Some(tr!(
                "La dictée est coupée sur cet espace par sa stratégie (voice.dictation) : pas d’appel en voiture.",
                "Dictation is off on this space by its policy (voice.dictation): no call from the car."
            ));
        }
        None
    }

    /// The car's list (§ 5.1), as a list of contacts (the user's rule, 2026-12-08): the Overseer first when it is on;
    /// then the squad lead of each project (`Project.chef`); then every other agent that is not archived, whatever its
    /// state or its ticket's column: those that wait for the user, then those at work, then those at rest, the latest
    /// first in each. Never an agent of a private project; `MAX_LINES`, the most useful first. The numbers (`waiting`,
    /// `working`) count, as before, the agents that wait and work, but those of a ticket to test or done.
    pub fn car_agents(&self) -> Result<CarAgents> {
        if let Some(why) = self.car_refusal(false) {
            bail!(why);
        }
        let counts_only = self.locks.read().value(AGGREGATE_VIEW) == Some(&Value::Bool(false));
        let projects: HashMap<String, (String, bool, String, String)> = self
            .projects
            .read()
            .iter()
            .map(|p| {
                let letters = if p.tile_letters.trim().is_empty() {
                    crate::browserdrive::initials(&p.name)
                } else {
                    p.tile_letters.trim().to_string()
                };
                (
                    p.id.clone(),
                    (p.name.clone(), p.private, p.color.clone(), letters),
                )
            })
            .collect();
        // The ticket of each agent (its key and title), the newest when it had several.
        let mut tickets: HashMap<String, (i64, String, String)> = HashMap::new();
        for t in self.tickets.read().iter() {
            if let Some(agent) = &t.agent_id {
                let newer = tickets
                    .get(agent)
                    .is_none_or(|(at, _, _)| t.created_at >= *at);
                if newer {
                    tickets.insert(
                        agent.clone(),
                        (t.created_at, t.key.clone(), t.title.clone()),
                    );
                }
            }
        }
        let chefs: std::collections::HashSet<String> = self
            .projects
            .read()
            .iter()
            .filter(|p| !p.private)
            .filter_map(|p| p.chef.clone())
            .collect();
        let to_test: std::collections::HashSet<String> = self
            .tickets
            .read()
            .iter()
            .filter(|t| matches!(t.column, Column::Review | Column::Pr | Column::Done))
            .filter_map(|t| t.agent_id.clone())
            .collect();
        let state_of = |status: AgentStatus| match status {
            AgentStatus::Waiting => CarState::Waiting,
            AgentStatus::Running => CarState::Working,
            _ => CarState::Ready,
        };
        let mut overseer = None;
        let mut leads = Vec::new();
        let mut agents = Vec::new();
        let (mut waiting, mut working) = (0, 0);
        for a in self.agent_views() {
            if a.meta.archived {
                continue;
            }
            if self.is_overseer(&a.meta.id) {
                overseer = Some(a);
                continue;
            }
            let Some((project, private, color, letters)) = projects.get(&a.meta.project_id) else {
                continue;
            };
            if *private {
                continue;
            }
            let status = a.meta.status;
            // The numbers: the agents that wait and those at work, as before the contacts at rest.
            if status.is_active() && !to_test.contains(&a.meta.id) {
                if status == AgentStatus::Waiting {
                    waiting += 1;
                } else {
                    working += 1;
                }
            }
            let chef = chefs.contains(&a.meta.id);
            let ticket = tickets.get(&a.meta.id);
            let line = CarAgent {
                ticket: ticket.map(|(_, key, _)| key.clone()),
                title: ticket.map(|(_, _, title)| title.clone()),
                id: a.meta.id,
                name: a.meta.name,
                project: Some(project.clone()),
                state: state_of(status),
                overseer: false,
                chef,
                color: Some(color.clone()),
                letters: Some(letters.clone()),
            };
            if chef {
                leads.push((a.meta.last_activity, line));
            } else {
                agents.push((a.meta.last_activity, line));
            }
        }
        if counts_only {
            return Ok(CarAgents {
                counts_only,
                waiting,
                working,
                agents: Vec::new(),
            });
        }
        // Those that wait first, then those at work, then those at rest; the latest first in each.
        let rank = |s: CarState| match s {
            CarState::Waiting => 0,
            CarState::Working => 1,
            CarState::Ready => 2,
        };
        leads.sort_by_key(|(at, _)| -*at);
        agents.sort_by_key(|(at, a)| (rank(a.state), -*at));
        let mut lines = Vec::new();
        if let Some(o) = overseer.filter(|_| self.overseer_wanted()) {
            lines.push(CarAgent {
                id: o.meta.id,
                name: crate::overseer::NAME.to_string(),
                project: None,
                state: state_of(o.meta.status),
                overseer: true,
                chef: false,
                color: None,
                letters: None,
                ticket: None,
                title: None,
            });
        }
        lines.extend(leads.into_iter().map(|(_, a)| a));
        lines.extend(agents.into_iter().map(|(_, a)| a));
        lines.truncate(MAX_LINES);
        Ok(CarAgents {
            counts_only,
            waiting,
            working,
            agents: lines,
        })
    }

    /// `device_car_state`: the device of the call says its user drives, or no longer does. A phone's alone.
    pub fn car_state_set(&self, driving: bool) -> Result<()> {
        let Some(device) = crate::remoteapi::current_device() else {
            bail!(tr!(
                "Seul un téléphone appairé dit qu’il est en voiture.",
                "Only a paired phone says it is in the car."
            ));
        };
        self.drives.set(&device, driving, now_ms());
        Ok(())
    }

    /// The call comes from a device whose user drives (§ 7.2): no green light from it.
    pub fn car_session(&self) -> bool {
        crate::remoteapi::current_device().is_some_and(|d| self.drives.driving(&d, now_ms()))
    }

    /// Refused when the call comes from a device whose user drives: `what` is a green light (§ 7.1).
    pub fn car_gate(&self) -> Result<()> {
        if self.car_session() {
            bail!(tr!(
                "Depuis la voiture : rien ne s’autorise, ne se valide ni ne se lance. Ça t’attend dans « À toi », pour ton téléphone, à l’arrêt.",
                "From the car: nothing is allowed, validated or launched. It waits for you in “For you”, for your phone, once stopped."
            ));
        }
        Ok(())
    }

    /// A message said in the car for the agent `id` that acts without asking, kept in « À toi » (§ 7.1): a request
    /// to answer from the phone, its answer (the message, as the user sends it once stopped) going to the agent.
    pub(crate) fn car_keep(
        self: &std::sync::Arc<Self>,
        id: &str,
        name: &str,
        project_id: &str,
        text: &str,
    ) -> Result<()> {
        use crate::asks::AskDraft;
        use crate::asks::{AskAuthor, AskKind, AskRecommend};
        let chef = self
            .project(project_id)
            .is_ok_and(|p| p.chef.as_deref() == Some(id));
        let draft = AskDraft {
            kind: AskKind::Answer,
            title: cut_title(&tr!(
                "Message dicté en voiture pour {name}, gardé : à lui envoyer ?",
                "Message said in the car for {name}, kept: send it?"
            )),
            body: tr!(
                "Tu as dicté ce message en voiture pour {name}, qui agit sans te demander (mode Bypass ou Auto). Escouade ne le lui a pas envoyé : relis-le et réponds ici avec ce qu’il doit recevoir.\n\n> {quoted}",
                "You said this message in the car for {name}, which acts without asking you (Bypass or Auto mode). Escouade did not send it: read it again and answer here with what it should receive.\n\n> {quoted}",
                quoted = text.trim().replace('\n', "\n> ")
            ),
            recommend: Some(AskRecommend {
                option: None,
                text: Some(text.trim().to_string()),
                why: tr!("Ton message, tel que dicté.", "Your message, as said."),
            }),
            unblocks: tr!("Le message de la voiture", "The message from the car"),
            wake: true,
            ..AskDraft::default()
        };
        let author = AskAuthor {
            agent: Some(id.to_string()),
            name: name.to_string(),
            chef,
        };
        self.ask_deposit(author, project_id, None, draft, Vec::new())
            .map(|_| ())
    }

    /// The tool `tool` the agent `id` called in a turn born in the car (§ 7.2), refused: what it asked is left in « À
    /// toi » (a go-ahead its answer takes back to it, from the phone). What it is told.
    pub(crate) fn car_refuse_tool(
        self: &std::sync::Arc<Self>,
        id: &str,
        tool: &str,
        args: Option<&Map<String, Value>>,
        project: Option<String>,
    ) -> String {
        use crate::asks::AskDraft;
        use crate::asks::{AskAuthor, AskKind};
        let lang = crate::i18n::claude();
        let (name, own) = match self.agent(id) {
            Ok(h) => {
                let rt = h.lock();
                (rt.meta.name.clone(), rt.meta.project_id.clone())
            }
            Err(_) => return refused_text(lang).to_string(),
        };
        let name = if self.is_overseer(id) {
            crate::overseer::NAME.to_string()
        } else {
            name
        };
        let project_id = project.unwrap_or(own);
        let chef = self
            .project(&project_id)
            .is_ok_and(|p| p.chef.as_deref() == Some(id));
        // What it asked, as its arguments say it (never a secret: the box refuses one).
        let asked = args
            .map(|a| serde_json::to_string_pretty(a).unwrap_or_default())
            .unwrap_or_default();
        let asked: String = asked.chars().take(3_000).collect();
        let draft = AskDraft {
            kind: AskKind::Confirm,
            title: cut_title(&tr!(
                "Depuis la voiture, {name} voulait {tool} : le faire ?",
                "From the car, {name} wanted {tool}: do it?"
            )),
            body: tr!(
                "Pendant que tu conduisais, {name} a appelé {tool}. Escouade l’a refusé : aucun feu vert ne part de la voiture. Réponds oui pour qu’il le fasse, non pour qu’il s’en passe.\n\n```json\n{asked}\n```",
                "While you were driving, {name} called {tool}. Escouade refused it: no green light leaves the car. Answer yes for it to do it, no for it to do without.\n\n```json\n{asked}\n```"
            ),
            unblocks: tr!("Ce que l’agent voulait faire", "What the agent wanted to do"),
            wake: true,
            ..AskDraft::default()
        };
        let author = AskAuthor {
            agent: Some(id.to_string()),
            name,
            chef,
        };
        match self.ask_deposit(author, &project_id, None, draft, Vec::new()) {
            Ok(_) => refused_text(lang).to_string(),
            Err(e) => {
                log::warn!("agent {id}: the car's refusal of {tool} not left in the box: {e:#}");
                format!(
                    "{} ({})",
                    refused_text(lang),
                    tr_in!(
                        lang,
                        "la boîte l’a refusé : {e} ; dis-le à l’utilisateur",
                        "the box refused it: {e}; tell the user"
                    )
                )
            }
        }
    }

    /// Whether the agent `id`'s turn was born of a `car` message (`AgentMeta::car`).
    pub fn car_turn(&self, id: &str) -> bool {
        self.agent(id).is_ok_and(|h| h.lock().meta.car)
    }

    /// The agent `id`'s turn marked as born in the car, or no longer.
    pub(crate) fn car_mark(&self, id: &str, car: bool) {
        if let Ok(h) = self.agent(id) {
            let changed = {
                let mut rt = h.lock();
                let changed = rt.meta.car != car;
                rt.meta.car = car;
                changed
            };
            if changed {
                self.request_save();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_origin_reads_and_writes_in_lowercase() {
        assert_eq!(serde_json::to_string(&Origin::Car).unwrap(), "\"car\"");
        assert_eq!(
            serde_json::from_str::<Origin>("\"dictated\"").unwrap(),
            Origin::Dictated
        );
        assert_eq!(Origin::default(), Origin::Typed);
        assert_eq!(Origin::Typed.kind(), None);
        assert_eq!(Origin::Car.kind(), Some("car"));
    }

    #[test]
    fn the_driving_state_goes_off_by_itself_after_15_minutes() {
        let d = Drives::default();
        d.set("tel", true, 1_000);
        assert!(d.driving("tel", 1_000 + DRIVING_TTL_MS - 1));
        assert!(!d.driving("autre", 1_000));
        // Said again within 10 minutes: it holds.
        d.set("tel", true, 1_000 + 10 * 60 * 1000);
        assert!(d.driving("tel", 1_000 + DRIVING_TTL_MS + 1));
        // Fifteen minutes without news: off, and forgotten.
        assert!(!d.driving("tel", 1_000 + 10 * 60 * 1000 + DRIVING_TTL_MS));
        assert!(!d.driving("tel", 1_000 + 10 * 60 * 1000));
        // Said off: off at once.
        d.set("tel", true, 5_000);
        d.set("tel", false, 5_001);
        assert!(!d.driving("tel", 5_002));
    }

    #[test]
    fn the_car_instruction_goes_in_the_voice_block() {
        let fr = with_instruction(Lang::Fr, "Où en es-tu ? ");
        assert!(
            fr.starts_with("Où en es-tu ?\n\n<escouade-voice>Conversation vocale"),
            "{fr}"
        );
        assert!(fr.ends_with("</escouade-voice>"), "{fr}");
        assert_eq!(fr.matches("<escouade-voice>").count(), 1);
        assert!(fr.contains("L’utilisateur conduit : le plus important d’abord, une seule question, fermée si possible"));
        assert!(fr.contains("je te le garde pour le téléphone"));
        assert!(with_instruction(Lang::En, "Hi").contains("The user is driving"));
    }

    #[test]
    fn ear_text_takes_code_out() {
        let t = ear_text(
            Lang::Fr,
            "Long texte\n<spoken>J’ai corrigé le test.\n```rust\nfn main() {}\n```\nIl passe.</spoken>",
            false,
        );
        assert_eq!(
            t,
            "J’ai corrigé le test. du détail, sur ton téléphone Il passe."
        );
        assert!(!t.contains("fn main"));
    }

    #[test]
    fn ear_text_takes_a_table_out() {
        let t = ear_text(
            Lang::Fr,
            "<spoken>Voici les chiffres :\n| a | b |\n|---|---|\n| 1 | 2 |\nTout est vert.</spoken>",
            false,
        );
        assert_eq!(
            t,
            "Voici les chiffres: du détail, sur ton téléphone Tout est vert."
        );
    }

    #[test]
    fn ear_text_takes_paths_and_addresses_out_and_reads_markdown() {
        let t = ear_text(
            Lang::Fr,
            "<spoken>**Corrigé** dans `src-tauri/src/car.rs` et C:\\Users\\x\\a.txt, voir https://example.com/pr/1 ou écris à moi@exemple.fr ; main.rs aussi, et/ou la [PR](https://x.y/2).</spoken>",
            false,
        );
        assert_eq!(t, "Corrigé dans et voir ou écris à; aussi, et/ou la PR.");
        for gone in ["car.rs", "Users", "https", "exemple.fr", "main.rs", "x.y"] {
            assert!(!t.contains(gone), "{gone} in {t}");
        }
    }

    #[test]
    fn ear_text_cuts_a_long_text() {
        let long = "Une phrase qui dit quelque chose d’utile. ".repeat(30);
        let t = ear_text(Lang::Fr, &format!("<spoken>{long}</spoken>"), false);
        assert!(t.chars().count() <= EAR_MAX, "{}", t.chars().count());
        assert!(t.ends_with("utile."), "{t}");
        // Without a sentence's end: at a space, « … » after.
        let words = "mot ".repeat(400);
        let t = ear_text(Lang::Fr, &format!("<spoken>{words}</spoken>"), false);
        assert!(
            t.chars().count() <= EAR_MAX + 1 && t.ends_with("mot…"),
            "{t}"
        );
    }

    #[test]
    fn ear_text_without_a_passage_or_on_an_error() {
        assert_eq!(
            ear_text(Lang::Fr, "J’ai tout fait, voir `a.rs`.", false),
            "C’est fait. La réponse est sur ton téléphone."
        );
        assert_eq!(
            ear_text(Lang::Fr, "<spoken>```\ncode\n```</spoken>", false),
            "du détail, sur ton téléphone"
        );
        assert_eq!(
            ear_text(Lang::Fr, "<spoken>https://x.y/z</spoken>", false),
            "C’est fait. La réponse est sur ton téléphone."
        );
        assert_eq!(
            ear_text(Lang::Fr, "<spoken>Fini.</spoken>", true),
            "L’agent s’est arrêté sur une erreur."
        );
        assert_eq!(
            ear_text(Lang::En, "nothing", false),
            "Done. The answer is on your phone."
        );
        // An agent that asks: answered once stopped.
        assert_eq!(
            asking_text(Lang::Fr),
            "Il te demande quelque chose, tu répondras à l’arrêt."
        );
    }

    #[test]
    fn the_green_lights() {
        let args = |d: &str| {
            let mut m = Map::new();
            m.insert("decision".into(), Value::String(d.into()));
            m
        };
        assert!(green_light("answer_permission", Some(&args("allow"))));
        assert!(green_light("answer_permission", None));
        assert!(!green_light("answer_permission", Some(&args("deny"))));
        for t in [
            "approve_ticket",
            "start_ticket",
            "create_agent",
            "add_directive",
            "delete_ticket",
            "share_docs",
        ] {
            assert!(green_light(t, None), "{t}");
        }
        for t in [
            "send_message",
            "reject_ticket",
            "answer_question",
            "list_agents",
            "revoke_directive",
            "stop_agent",
            "leave_to_user",
            "ask_user",
        ] {
            assert!(!green_light(t, None), "{t}");
        }
    }

    #[test]
    fn who_acts_without_asking() {
        assert!(acts_alone("bypassPermissions"));
        assert!(!acts_alone("auto"));
        assert!(!acts_alone("acceptEdits"));
        assert!(!acts_alone("default"));
        assert!(!acts_alone("plan"));
        assert!(!acts_alone(""));
    }
}
