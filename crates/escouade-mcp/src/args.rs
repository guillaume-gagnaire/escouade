//! The arguments of the MCP server's tools: what the model sends, and the schema it reads (each
//! field's `#[schemars(description)]` its argument's). The tools that take them are the app's
//! (`mcp::tools`).

use escouade_model::model::Column;
use rmcp::schemars;
use serde::Deserialize;

// The arguments' descriptions are the model's (English, one line each: a doc comment's line
// breaks would stay in them).

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListAgentsArgs {
    #[schemars(
        description = "Only the agents of this project: its id, or its name in any case. Leave it out for every project's."
    )]
    pub project: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListFoldersArgs {
    #[schemars(
        description = "The project: its id, or its name in any case. An agent of Escouade may leave it out for its own."
    )]
    pub project: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CreateFolderArgs {
    #[schemars(
        description = "The project: its id, or its name in any case. An agent of Escouade may leave it out for its own."
    )]
    pub project: Option<String>,
    #[schemars(description = "The folder's name, as the sidebar shows it.")]
    pub name: String,
    #[schemars(
        description = "The agents to put in it, in this order: each one's id, or its name in any case. They leave their place."
    )]
    pub agents: Option<Vec<String>>,
    #[schemars(
        description = "The folder's principal, shown first and standing for the folder: one of its agents, by id or name."
    )]
    pub principal: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct UpdateFolderArgs {
    #[schemars(
        description = "The project: its id, or its name in any case. An agent of Escouade may leave it out for its own."
    )]
    pub project: Option<String>,
    #[schemars(description = "The folder: its id, or its name in any case.")]
    pub folder: String,
    #[schemars(description = "The new name of the folder.")]
    pub name: Option<String>,
    #[schemars(
        description = "The new principal: an agent of the folder, by id or name, or an empty string for none."
    )]
    pub principal: Option<String>,
    #[schemars(
        description = "Its rank among the folders and agents the read tools list, from 0, not counting the agents that wait (they come first) nor archived ones; past the end, the bottom."
    )]
    pub position: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DeleteFolderArgs {
    #[schemars(
        description = "The project: its id, or its name in any case. An agent of Escouade may leave it out for its own."
    )]
    pub project: Option<String>,
    #[schemars(description = "The folder: its id, or its name in any case.")]
    pub folder: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MoveAgentArgs {
    #[schemars(description = "The agent: its id, or its name in any case.")]
    pub agent: String,
    #[schemars(
        description = "The folder to put it in: its id, or its name in any case; an empty string for outside any folder. Left out, it stays where it is."
    )]
    pub folder: Option<String>,
    #[schemars(
        description = "Its rank among the folders and agents the read tools list in that place, in the folder or in the project's list, from 0, not counting the agents that wait (they come first, or under the folder's principal), the principal nor archived ones. Left out, the bottom."
    )]
    pub position: Option<u32>,
    #[schemars(
        description = "The project to look for its name in (two projects may each have an agent of that name): its id, or its name in any case."
    )]
    pub project: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListTicketsArgs {
    #[schemars(description = "The project: its id, or its name in any case.")]
    pub project: String,
    #[schemars(
        description = "Only the tickets of this column of the board: todo (to do), doing (in progress), review (to test) or done. Leave it out for every column's."
    )]
    pub column: Option<ColumnArg>,
}

/// A column of the board, as a tool's argument names it.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum ColumnArg {
    Todo,
    Doing,
    Review,
    Done,
}

impl From<ColumnArg> for Column {
    fn from(c: ColumnArg) -> Self {
        match c {
            ColumnArg::Todo => Column::Todo,
            ColumnArg::Doing => Column::Doing,
            ColumnArg::Review => Column::Review,
            ColumnArg::Done => Column::Done,
        }
    }
}

impl PositionArg {
    pub fn name(self) -> &'static str {
        match self {
            PositionArg::Top => "top",
            PositionArg::Bottom => "bottom",
            PositionArg::Before => "before",
        }
    }
}

impl ColumnArg {
    pub fn name(self) -> &'static str {
        match self {
            ColumnArg::Todo => "todo",
            ColumnArg::Doing => "doing",
            ColumnArg::Review => "review",
            ColumnArg::Done => "done",
        }
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListPullRequestsArgs {
    #[schemars(
        description = "The project: its id, or its name in any case. An agent of Escouade may leave it out for its own."
    )]
    pub project: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetPullRequestArgs {
    #[schemars(
        description = "The project: its id, or its name in any case. An agent of Escouade may leave it out for its own."
    )]
    pub project: Option<String>,
    #[schemars(description = "The pull request's number.")]
    pub number: u64,
    #[schemars(
        description = "The repository it is in (owner/name), when it is not the project's target: as list_pull_requests gives it (repo). Only a repository an agent or a ticket of the project knows."
    )]
    pub repo: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetTicketArgs {
    #[schemars(
        description = "The ticket: its key (like ATL-12, in any case) or its id. An agent of Escouade may leave it out to read its own ticket."
    )]
    pub ticket: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetTicketImageArgs {
    #[schemars(
        description = "The ticket: its key (like ATL-12, in any case) or its id. An agent of Escouade may leave it out to read an image of its own ticket."
    )]
    pub ticket: Option<String>,
    #[schemars(
        description = "The image's file, as get_ticket gives it. Give this or index, not both."
    )]
    pub file: Option<String>,
    #[schemars(
        description = "The image's rank in the list get_ticket gives, from 0. Give this or file, not both."
    )]
    pub index: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetTicketFileArgs {
    #[schemars(
        description = "The ticket: its key (like ATL-12, in any case) or its id. An agent of Escouade may leave it out to read a file of its own ticket."
    )]
    pub ticket: Option<String>,
    #[schemars(
        description = "The file's file, as get_ticket gives it (files). Give this or index, not both."
    )]
    pub file: Option<String>,
    #[schemars(
        description = "The file's rank in the list get_ticket gives (files), from 0. Give this or file, not both."
    )]
    pub index: Option<u32>,
    #[schemars(
        description = "Where to start reading, in bytes from the start of the file (0 for its start). Leave it out to read its end."
    )]
    pub offset: Option<u64>,
    #[schemars(
        description = "The most bytes to read: 8192 by default, 1 at least and 65536 at most."
    )]
    pub bytes: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetAgentSummaryArgs {
    #[schemars(description = "The agent: its id, or its name in any case.")]
    pub agent: String,
    #[schemars(
        description = "The project to look for its name in (two projects may each have an agent of that name): its id, or its name in any case."
    )]
    pub project: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListBackgroundWorkArgs {
    #[schemars(description = "The agent: its id, or its name in any case.")]
    pub agent: String,
    #[schemars(
        description = "The project to look for its name in (two projects may each have an agent of that name): its id, or its name in any case."
    )]
    pub project: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetBackgroundOutputArgs {
    #[schemars(description = "The agent: its id, or its name in any case.")]
    pub agent: String,
    #[schemars(
        description = "The project to look for its name in (two projects may each have an agent of that name): its id, or its name in any case."
    )]
    pub project: Option<String>,
    #[schemars(
        description = "The subagent or task to read: its id, as list_background_work gives it (id). A subagent may also be named by its taskId."
    )]
    pub id: String,
    #[schemars(
        description = "The most bytes of the output to give, its end: 8192 by default, 1 at least and 65536 at most (a task that still runs gives 8192 at most). Not for a subagent's report, which is given whole."
    )]
    pub bytes: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct StopBackgroundWorkArgs {
    #[schemars(description = "The agent: its id, or its name in any case.")]
    pub agent: String,
    #[schemars(
        description = "The project to look for its name in (two projects may each have an agent of that name): its id, or its name in any case."
    )]
    pub project: Option<String>,
    #[schemars(
        description = "The subagent or task to stop: its id, as list_background_work gives it (id). A subagent may also be named by its taskId."
    )]
    pub id: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MessageSubagentArgs {
    #[schemars(description = "The agent whose subagent it is: its id, or its name in any case.")]
    pub agent: String,
    #[schemars(
        description = "The project to look for its name in (two projects may each have an agent of that name): its id, or its name in any case."
    )]
    pub project: Option<String>,
    #[schemars(
        description = "The subagent to write to: its id, as list_background_work gives it (id). It may also be named by its taskId."
    )]
    pub subagent: String,
    #[schemars(
        description = "The message, 32,000 characters at most. The agent is asked to pass it on to the subagent, which reads it headed by your name (Message from <you>: …), as coming from you and not from the user."
    )]
    pub text: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListRequestsArgs {
    #[schemars(
        description = "Only this agent's requests: its id, or its name in any case. Leave it out for every agent's."
    )]
    pub agent: Option<String>,
    #[schemars(
        description = "Only the requests of this project's agents (and the project to look for the agent's name in: two projects may each have an agent of that name): its id, or its name in any case. Leave it out for every project's."
    )]
    pub project: Option<String>,
}

/// How `answer_permission` answers. `Always` is no choice the schema offers (nor the error of a
/// decision that is none lists it): a lasting permission rule is the user's to give, in the window,
/// so it is read to be refused with the reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
#[schemars(rename_all = "lowercase", inline)]
pub enum DecisionArg {
    Allow,
    Deny,
    #[schemars(skip)]
    Always,
}

impl<'de> Deserialize<'de> for DecisionArg {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let said = String::deserialize(deserializer)?;
        match said.as_str() {
            "allow" => Ok(DecisionArg::Allow),
            "deny" => Ok(DecisionArg::Deny),
            "always" => Ok(DecisionArg::Always),
            other => Err(serde::de::Error::custom(format!(
                "unknown decision `{other}`, expected `allow` or `deny`"
            ))),
        }
    }
}

impl DecisionArg {
    pub fn name(self) -> &'static str {
        match self {
            DecisionArg::Allow => "allow",
            DecisionArg::Deny => "deny",
            DecisionArg::Always => "always",
        }
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AnswerPermissionArgs {
    #[schemars(description = "The agent that asks: its id, or its name in any case.")]
    pub agent: String,
    #[schemars(
        description = "The project to look for the agent's name in (two projects may each have an agent of that name): its id, or its name in any case."
    )]
    pub project: Option<String>,
    #[schemars(
        description = "The request to answer: its id, as list_requests gives it (request)."
    )]
    pub request: String,
    #[schemars(
        description = "allow: the tool runs (or the plan is approved); deny: it does not (or the agent keeps planning). Always allow is not offered: a lasting permission rule is the user's to give, in the window."
    )]
    pub decision: DecisionArg,
    #[schemars(
        description = "Only with deny: what the agent should know of the refusal, or do instead. Leave it out to refuse without a word."
    )]
    pub message: Option<String>,
}

/// One question's answer, for `answer_question`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(inline)]
pub struct QuestionAnswer {
    #[schemars(
        description = "The question this answers: its text, as list_requests gives it. Leave it out when the request asks a single question."
    )]
    pub question: Option<String>,
    #[schemars(
        description = "The options picked, by their labels as list_requests gives them: one, or several when the question allows it (multiSelect). Give this or text, not both."
    )]
    pub choices: Option<Vec<String>>,
    #[schemars(
        description = "A free answer, when no option fits. Give this or choices, not both."
    )]
    pub text: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AnswerQuestionArgs {
    #[schemars(description = "The agent that asks: its id, or its name in any case.")]
    pub agent: String,
    #[schemars(
        description = "The project to look for the agent's name in (two projects may each have an agent of that name): its id, or its name in any case."
    )]
    pub project: Option<String>,
    #[schemars(
        description = "The request to answer: its id, as list_requests gives it (request)."
    )]
    pub request: String,
    #[schemars(
        description = "One answer for each of the request's questions: the options picked (choices) or a free text."
    )]
    pub answers: Vec<QuestionAnswer>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct WaitTicketArgs {
    #[schemars(
        description = "The tickets to watch (20 at most): their keys (like ATL-12, in any case) or their ids."
    )]
    pub tickets: Vec<String>,
    #[schemars(
        description = "The most seconds to wait: 120 by default, 240 at most (a longer wait is cut to it), 1 at least."
    )]
    pub timeout: Option<u64>,
    #[schemars(
        description = "The since the previous wait_ticket answered, or that an action on the ticket gave (approve_ticket, reject_ticket, resume_ticket, resolve_conflict, dismiss_block: the ticket as it was before), as it was given, even across other tool calls: a ticket whose state differs from the one it holds is answered at once, a change made between the two calls included. Leave it out and each ticket's state at the call is the one compared."
    )]
    pub since: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CreateTicketArgs {
    #[schemars(description = "The project: its id, or its name in any case.")]
    pub project: String,
    #[schemars(description = "The ticket's title, on one line (200 characters at most).")]
    pub title: String,
    #[schemars(
        description = "What to do, in a few sentences or paragraphs (10,000 characters at most). Leave it out for none."
    )]
    pub description: Option<String>,
    #[schemars(
        description = "The acceptance criteria, one per item (30 at most, 500 characters each): the ticket's agent checks each one in its report. Leave them out for two default ones."
    )]
    pub criteria: Option<Vec<String>>,
    #[schemars(
        description = "The tickets of the same project this one comes after, by key (like ATL-12, in any case) or id: it starts once all are done. Leave it out for none."
    )]
    pub after: Option<Vec<String>>,
    #[schemars(
        description = "Images to attach (screenshots, mock-ups; 20 at most, 5 MB each and 18 MB in all: PNG, JPEG, GIF or WebP, read from their content), which the ticket's agent gets with its first message. Leave them out for none."
    )]
    pub images: Option<Vec<ImageArg>>,
    #[schemars(
        description = "Other files to attach, of any format (a spreadsheet, an archive, a log, a PDF…; 20 at most, each no bigger than the size the settings allow, Settings › Advanced › Attachments), whose paths the ticket's agent gets with its first message. Leave them out for none."
    )]
    pub files: Option<Vec<FileArg>>,
    #[schemars(
        description = "The harness its agents run on, by its id (claude, codex, opencode, copilot, cursor…: list_projects gives those the project may use, in harnesses, with their models, efforts and accounts), or auto for the project's. A harness the project may not use (its plugin off or not installed, its program not found, turned off for the project, a private project it is not turned on for, no account of it serving the project) is refused, with why. With account auto, its agents still go from one account of that harness to another at the usage limit. Leave it out for auto (the default)."
    )]
    pub harness: Option<String>,
    #[schemars(
        description = "The account its agents start on, every time: its name (in any case) or its id, or auto (the default), the current account of the ticket's harness. Set on an account, its agents stay there: at its usage limit or past the threshold to change accounts, they wait for its reset. An account its project may not use is refused, with why."
    )]
    pub account: Option<String>,
    #[schemars(
        description = "The model of its agents, as the window's model menu offers it for the harness of the ticket, else of its account, else of its project (sonnet, opus, haiku for Claude Code; gpt-6-luna… for Codex; list_projects gives the project's models), or auto (the default): the Kanban's, else its account's."
    )]
    pub model: Option<String>,
    #[schemars(
        description = "The effort of its agents (low, medium, high, xhigh or max: those of the harness and of the model, see list_projects), or auto (the default): the Kanban's, else its account's (a model that takes none, Haiku, goes without)."
    )]
    pub effort: Option<String>,
    #[schemars(
        description = "Share it with the team (true): Escouade writes its file .escouade/tickets/<id>.yml in the project's folder and keeps its status up to date; the user commits it, Escouade never does. Left out: as the project's « Partager chaque nouveau ticket » says. Refused while the user has given no name."
    )]
    pub shared: Option<bool>,
    #[schemars(
        description = "Its own target branch, over the Kanban's for this ticket alone: its worktree starts from it, its validation merges into it, its pull request goes to it (a local branch, or a remote one like origin/main through the local branch made to track it). Leave it out, or give the Kanban's, for the Kanban's. A branch the repository does not have is refused, and so is one in a project of several repositories."
    )]
    pub target: Option<String>,
}

/// A file to attach to a ticket, as `create_ticket` and `update_ticket` take it.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(inline)]
pub struct FileArg {
    #[schemars(
        description = "Its name (only what follows the last slash is kept, made safe as the window makes it). Required with data; with path it is the file's name by default."
    )]
    pub name: Option<String>,
    #[schemars(
        description = "Its content in base64, for a small file (a request weighs 32 MiB at most: give a bigger file by its path). Give this or path, not both."
    )]
    pub data: Option<String>,
    #[schemars(
        description = "The full path of a file on this computer, which is copied. An agent of Escouade can only give a file of its working folder (a safeguard of the server, not a security boundary). Give this or data, not both."
    )]
    pub path: Option<String>,
}

/// A file of a ticket, as the tools that name one take it.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(inline)]
pub struct FileRef {
    #[schemars(
        description = "The file's file, as get_ticket gives it (files). Give this or index, not both."
    )]
    pub file: Option<String>,
    #[schemars(
        description = "The file's rank in the list get_ticket gives (files), from 0. Give this or file, not both."
    )]
    pub index: Option<u32>,
}

/// An image to attach to a ticket, as `create_ticket`, `update_ticket` and the like take it.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(inline)]
pub struct ImageArg {
    #[schemars(
        description = "Its name (100 characters at most; only what follows the last slash is kept). Required with data; with path it is the file's name by default."
    )]
    pub name: Option<String>,
    #[schemars(
        description = "Its media type, as an indication only: the image's type is the one its content has (PNG, JPEG, GIF or WebP)."
    )]
    pub media_type: Option<String>,
    #[schemars(description = "Its content in base64. Give this or path, not both.")]
    pub data: Option<String>,
    #[schemars(
        description = "The full path of an image file on this computer (5 MB at most). An agent of Escouade can only give a file of its working folder (a safeguard of the server, not a security boundary). Give this or data, not both."
    )]
    pub path: Option<String>,
}

/// An image of a ticket, as the tools that name one take it.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(inline)]
pub struct ImageRef {
    #[schemars(
        description = "The image's file, as get_ticket gives it. Give this or index, not both."
    )]
    pub file: Option<String>,
    #[schemars(
        description = "The image's rank in the list get_ticket gives, from 0. Give this or file, not both."
    )]
    pub index: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateTicketArgs {
    #[schemars(description = "The ticket: its key (like ATL-12, in any case) or its id.")]
    pub ticket: String,
    #[schemars(
        description = "The new title, on one line (200 characters at most). Leave it out to keep the current one."
    )]
    pub title: Option<String>,
    #[schemars(
        description = "The new description (10,000 characters at most, not counting the line saying who edited it, which is added after it). Leave it out to keep the current one."
    )]
    pub description: Option<String>,
    #[schemars(
        description = "The new acceptance criteria, one per item, replacing all the current ones (an empty list gives the two default ones). Leave it out to keep the current ones."
    )]
    pub criteria: Option<Vec<String>>,
    #[schemars(
        description = "The tickets of the same project it now comes after, by key or id, replacing all the current ones (an empty list takes them all away). Leave it out to keep the current ones."
    )]
    pub after: Option<Vec<String>>,
    #[schemars(
        description = "Images to attach, added after the ones the ticket has (same form and limits as create_ticket's images: 20 images in all at most). Leave it out to add none."
    )]
    pub add_images: Option<Vec<ImageArg>>,
    #[schemars(
        description = "Images of the ticket to take away, each named by its file or its rank in the list get_ticket gives. The images you do not name stay. Leave it out to take none away."
    )]
    pub remove_images: Option<Vec<ImageRef>>,
    #[schemars(
        description = "Other files to attach, added after the ones the ticket has (same form and limits as create_ticket's files: 20 files in all at most). Leave it out to add none."
    )]
    pub add_files: Option<Vec<FileArg>>,
    #[schemars(
        description = "Files of the ticket to take away, each named by its file or its rank in the list get_ticket gives (files). The files you do not name stay. Leave it out to take none away."
    )]
    pub remove_files: Option<Vec<FileRef>>,
    #[schemars(
        description = "The harness its agents run on, by its id (claude, codex, opencode, copilot, cursor…: list_projects gives those the project may use, in harnesses, with their models, efforts and accounts), or auto for the project's. A harness the project may not use (its plugin off or not installed, its program not found, turned off for the project, a private project it is not turned on for, no account of it serving the project) is refused, with why. With account auto, its agents still go from one account of that harness to another at the usage limit. Moved to another harness, its account, model and effort go back to auto unless given with it. Leave it out to keep it."
    )]
    pub harness: Option<String>,
    #[schemars(
        description = "The account its agents start on, every time: its name (in any case) or its id, or auto, the current account of the ticket's harness. Set on an account, its agents stay there: at its usage limit or past the threshold to change accounts, they wait for its reset. An account its project may not use is refused, with why. Leave it out to keep it."
    )]
    pub account: Option<String>,
    #[schemars(
        description = "The model of its agents, as the window's model menu offers it for the harness of the ticket, else of its account, else of its project (sonnet, opus, haiku for Claude Code; gpt-6-luna… for Codex; list_projects gives the project's models), or auto: the Kanban's, else its account's. Leave it out to keep it."
    )]
    pub model: Option<String>,
    #[schemars(
        description = "The effort of its agents (low, medium, high, xhigh or max: those of the harness and of the model, see list_projects), or auto: the Kanban's, else its account's (a model that takes none, Haiku, goes without). Leave it out to keep it."
    )]
    pub effort: Option<String>,
    #[schemars(
        description = "true shares it with the team (its file .escouade/tickets/<id>.yml, committed by the user), false stops sharing it (its file is deleted, to be committed). Any column. Leave it out to keep it."
    )]
    pub shared: Option<bool>,
    #[schemars(
        description = "Its own target branch, over the Kanban's (the Kanban's: empty or its name). Given alone, in any column but Done, never while its validation runs: its agent's worktree goes to it too, and a validation stopped because its branch does not start from its target is no longer blocked. Leave it out to keep it."
    )]
    pub target: Option<String>,
}

/// Where `move_ticket` puts a ticket.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum PositionArg {
    Top,
    Bottom,
    Before,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MoveTicketArgs {
    #[schemars(description = "The ticket to move: its key (like ATL-12, in any case) or its id.")]
    pub ticket: String,
    #[schemars(
        description = "Where it goes in the To do column: top (first), bottom (last) or before (just before the ticket named by before)."
    )]
    pub position: PositionArg,
    #[schemars(
        description = "Only with position before: the To do ticket of the same project to put this one just before, by key or id."
    )]
    pub before: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct StartTicketArgs {
    #[schemars(
        description = "The ticket to launch: its key (like ATL-12, in any case) or its id."
    )]
    pub ticket: String,
    #[schemars(
        description = "The harness its agents run on, by its id (claude, codex, opencode, copilot, cursor…: list_projects gives those the project may use, in harnesses, with their models, efforts and accounts), or auto for the project's. A harness the project may not use (its plugin off or not installed, its program not found, turned off for the project, a private project it is not turned on for, no account of it serving the project) is refused, with why. With account auto, its agents still go from one account of that harness to another at the usage limit. It is the ticket's from then on; moved to another harness, its account, model and effort go back to auto unless given with it. Leave it out to leave it as it is."
    )]
    pub harness: Option<String>,
    #[schemars(
        description = "The account this ticket's agent starts on: its name (in any case) or its id, or auto for the current account of its harness. It is the ticket's from then on, as its model and effort are, and takes precedence over the one it had. Leave it out to leave it as it is."
    )]
    pub account: Option<String>,
    #[schemars(
        description = "The model of this ticket's agent, as its harness names it (sonnet, opus, haiku for Claude Code; gpt-6-luna… for Codex; list_projects gives the project's models), for this ticket alone: it takes precedence over the Kanban's, e.g. keep opus on an architecture ticket while the Kanban is on sonnet. An empty string, or auto, goes back to the Kanban's. Leave it out to leave it as it is."
    )]
    pub model: Option<String>,
    #[schemars(
        description = "The effort of this ticket's agent (low, medium, high, xhigh or max: those of its harness and model, see list_projects), for this ticket alone: it takes precedence over the Kanban's (a model that takes none, Haiku, goes without). An empty string, or auto, goes back to the Kanban's. Leave it out to leave it as it is."
    )]
    pub effort: Option<String>,
    #[schemars(
        description = "The folder the agents of this ticket go in (their sidebar folder), kept on the ticket (also when it is resumed): its id or its name in any case, made under that name if there is none. Leave it out: your own folder, made for you (named after you) if you have none. An empty string: no folder. Left out, from another project or from outside Escouade: no automatic folder."
    )]
    pub folder: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetWorkflowArgs {
    #[schemars(description = "The project: its id, or its name in any case.")]
    pub project: String,
}

const MEMORY_PROJECT: &str = "The project: its id, or its name in any case. An agent of Escouade may leave it out for its own.";

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SearchMemoryArgs {
    #[schemars(description = MEMORY_PROJECT)]
    pub project: Option<String>,
    #[schemars(
        description = "What to look for, in a few words (any language). Empty: the memories by name, up to limit."
    )]
    pub query: String,
    #[schemars(description = "The most memories answered: 10 when left out, 50 at most.")]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ReadMemoryArgs {
    #[schemars(description = MEMORY_PROJECT)]
    pub project: Option<String>,
    #[schemars(description = "The memory's name, as search_memory gives it.")]
    pub name: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct WriteMemoryArgs {
    #[schemars(description = MEMORY_PROJECT)]
    pub project: Option<String>,
    #[schemars(
        description = "Its name, short, in kebab-case (made so: lower case letters, digits and dashes). A memory of that name is replaced: read it first to keep what it says."
    )]
    pub name: String,
    #[schemars(
        description = "One line that says what it is about, so that a search and the index tell when it matters (300 characters at most)."
    )]
    pub description: String,
    #[serde(rename = "type")]
    #[schemars(
        description = "Its kind: feedback (a way to work, a trap to avoid; the default), project (a constraint of the work under way), reference (where to find something) or user (what the user prefers)."
    )]
    pub kind: Option<crate::memory::Kind>,
    #[schemars(
        description = "What to remember, in Markdown: the rule, then why, then how to apply it (20,000 characters at most)."
    )]
    pub body: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ForgetMemoryArgs {
    #[schemars(description = MEMORY_PROJECT)]
    pub project: Option<String>,
    #[schemars(description = "The memory's name.")]
    pub name: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetBoardArgs {
    #[schemars(description = "The project: its id, or its name in any case.")]
    pub project: String,
}

/// What validating a ticket does, as `set_board` names it.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum ActionArg {
    Merge,
    Pr,
    Push,
    Keep,
}

impl ActionArg {
    pub fn name(self) -> &'static str {
        match self {
            ActionArg::Merge => "merge",
            ActionArg::Pr => "pr",
            ActionArg::Push => "push",
            ActionArg::Keep => "keep",
        }
    }
}

/// How a merge goes in, as `set_board` names it.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum StrategyArg {
    Merge,
    Squash,
    Rebase,
}

impl StrategyArg {
    pub fn name(self) -> &'static str {
        match self {
            StrategyArg::Merge => "merge",
            StrategyArg::Squash => "squash",
            StrategyArg::Rebase => "rebase",
        }
    }
}

/// What a merge conflict does, as `set_board` names it.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum ConflictArg {
    Ask,
    Agent,
    Abort,
}

impl ConflictArg {
    pub fn name(self) -> &'static str {
        match self {
            ConflictArg::Ask => "ask",
            ConflictArg::Agent => "agent",
            ConflictArg::Abort => "abort",
        }
    }
}

// Named as `get_board` answers them (camelCase), so that its answer can be given back as it is.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetBoardArgs {
    #[schemars(description = "The project: its id, or its name in any case.")]
    pub project: String,
    #[schemars(
        description = "What approving a ticket does: merge (into the target branch), pr (push its branch and open a pull request), push (push its branch only) or keep (nothing: the changes stay in its worktree). Leave it out to keep the current one."
    )]
    pub action: Option<ActionArg>,
    #[schemars(
        description = "The target branch: where tickets merge, the base of their pull request and of their branch. One of the project's local branches, unless it is the current one (the Kanban's own, or the branch get_board shows while the Kanban has none): it is then left as it is. Leave it out to keep the current one."
    )]
    pub target: Option<String>,
    #[schemars(
        description = "How a merge goes in: merge (a merge commit), squash or rebase. Leave it out to keep the current one."
    )]
    pub strategy: Option<StrategyArg>,
    #[schemars(
        description = "true: the pull request opens as a draft. Leave it out to keep the current one."
    )]
    pub draft: Option<bool>,
    #[schemars(
        description = "true: the ticket's worktree is deleted once it is approved. Leave it out to keep the current one."
    )]
    pub cleanup: Option<bool>,
    #[schemars(
        description = "true: the commit messages are written by Haiku in the Conventional Commits form. Leave it out to keep the current one."
    )]
    pub conventional: Option<bool>,
    #[schemars(
        description = "What a merge conflict does: ask (the user decides), agent (the ticket's agent resolves it) or abort (cancel the merge). Leave it out to keep the current one."
    )]
    pub conflict: Option<ConflictArg>,
    #[schemars(
        description = "The most tickets in progress at once: from 1 to maxParallelLimit of get_board (16 on a desktop, 64 on a server, lower when a ceiling is imposed). Leave it out to keep the current one."
    )]
    pub max_parallel: Option<u32>,
    #[schemars(
        description = "true: the autopilot starts the To do tickets by itself as soon as a place is free; false: they wait to be launched by hand. Leave it out to keep the current one."
    )]
    pub autopilot: Option<bool>,
    #[schemars(
        description = "The model of the tickets' agents, as the project's harness names it (sonnet, opus, haiku for Claude Code; gpt-6-luna… for Codex; list_projects gives its models). An empty string is the app's default model. Leave it out to keep the current one."
    )]
    pub model: Option<String>,
    #[schemars(
        description = "The effort of the tickets' agents: low, medium, high, xhigh or max, those of the project's harness and model (list_projects). An empty string is the app's default effort. Leave it out to keep the current one."
    )]
    pub effort: Option<String>,
    #[schemars(
        description = "The permission mode of the tickets' agents: auto, default, plan or acceptEdits. An empty string is the app's default mode. bypassPermissions (no permission request at all) is the user's to give, in the window: it is refused here unless the Kanban is already on it. auto does not apply to a model that has no auto mode (Haiku): its agents go in the default mode. Leave it out to keep the current one."
    )]
    pub mode: Option<String>,
    #[schemars(
        description = "true: the tests run again before approving a ticket, and a failing test sends it back to its agent. Refused to turn it on when the Kanban has no test command: it is set in the window, the server runs no command (it is off with none, as get_board says). Leave it out to keep the current one."
    )]
    pub tests_first: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ApproveTicketArgs {
    #[schemars(
        description = "The ticket to approve: its key (like ATL-12, in any case) or its id."
    )]
    pub ticket: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RejectTicketArgs {
    #[schemars(
        description = "The ticket to send back: its key (like ATL-12, in any case) or its id."
    )]
    pub ticket: String,
    #[schemars(
        description = "What is wrong, or what to do: the agent reads it as test feedback, followed by who sent the ticket back."
    )]
    pub comment: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ResumeTicketArgs {
    #[schemars(
        description = "The blocked In progress ticket to take up: its key (like ATL-12, in any case) or its id."
    )]
    pub ticket: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ResolveConflictArgs {
    #[schemars(
        description = "The To review ticket stopped on a merge conflict: its key (like ATL-12, in any case) or its id."
    )]
    pub ticket: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DismissBlockArgs {
    #[schemars(
        description = "The blocked To review ticket: its key (like ATL-12, in any case) or its id."
    )]
    pub ticket: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DeleteTicketArgs {
    #[schemars(
        description = "The ticket to delete, in any column: its key (like ATL-12, in any case) or its id."
    )]
    pub ticket: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CreateAgentArgs {
    #[schemars(description = "The project: its id, or its name in any case.")]
    pub project: String,
    #[schemars(
        description = "The agent's first message: what it should do. The agent reads it headed by your name (Message from <you>: …), as coming from you and not from the user."
    )]
    pub message: String,
    #[schemars(
        description = "true: the agent works in a worktree of its own; false: in the project's folder. Leave it out to do as the project does by default."
    )]
    pub worktree: Option<bool>,
    #[schemars(
        description = "The harness the agent runs on, by its id (claude, codex, opencode, copilot, cursor…: list_projects gives those the project may use, in harnesses, with their models, efforts and accounts), or auto (the default) for the project's. A harness the project may not use is refused, with why; its model, effort and account are checked against it."
    )]
    pub harness: Option<String>,
    #[schemars(
        description = "The model, as the project's harness names it (sonnet, opus, haiku for Claude Code; gpt-6-luna… for Codex; list_projects gives its models). Leave it out for the default model."
    )]
    pub model: Option<String>,
    #[schemars(
        description = "The account of the project's harness the agent runs on, when several are set up: its name (in any case) or its id (list_projects gives the project's accounts), or auto (the default): the project's, else the first usable one. An account its project may not use, or at its usage limit, is refused, with why."
    )]
    pub account: Option<String>,
    #[schemars(
        description = "The agent's effort (low, medium, high, xhigh or max: those of the harness and of the model, see list_projects), or auto (the default): its account's (a model that takes none, Haiku, goes without)."
    )]
    pub effort: Option<String>,
    #[schemars(
        description = "The folder the new agent goes in (its sidebar folder): its id or its name in any case, made under that name if there is none. Leave it out: your own folder, made for you (named after you) if you have none. An empty string: no folder. Left out, from another project or from outside Escouade: no automatic folder."
    )]
    pub folder: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SendMessageArgs {
    #[schemars(description = "The agent: its id, or its name in any case.")]
    pub agent: String,
    #[schemars(
        description = "The project to look for its name in (two projects may each have an agent of that name): its id, or its name in any case."
    )]
    pub project: Option<String>,
    #[schemars(
        description = "The message, 32,000 characters at most. The agent reads it, and the conversation shows it, headed by your name (Message from <you>: …), as coming from you and not from the user."
    )]
    pub text: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct StopAgentArgs {
    #[schemars(description = "The agent: its id, or its name in any case.")]
    pub agent: String,
    #[schemars(
        description = "The project to look for its name in (two projects may each have an agent of that name): its id, or its name in any case."
    )]
    pub project: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SwitchAgentAccountArgs {
    #[schemars(description = "The agent: its id, or its name in any case (yourself included).")]
    pub agent: String,
    #[schemars(
        description = "The account to move it to, of its harness: its id or its name in any case, as get_usage gives them; auto for the account a new agent of its project would go to."
    )]
    pub account: String,
    #[schemars(
        description = "The project to look for its name in (two projects may each have an agent of that name): its id, or its name in any case."
    )]
    pub project: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DeleteAgentArgs {
    #[schemars(
        description = "The agent to delete, one you made with create_agent: its id, or its name in any case."
    )]
    pub agent: String,
    #[schemars(
        description = "The project to look for its name in (two projects may each have an agent of that name): its id, or its name in any case."
    )]
    pub project: Option<String>,
    #[schemars(
        description = "true: its worktree and its branch go too (a branch that was there before it stays); false: they stay. The user may change it in the window. Leave it out: as the window offers it (they go)."
    )]
    pub worktree: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ReportProgressArgs {
    #[schemars(
        description = "What you are doing, in one line of 120 characters at most. An empty line takes the previous one off."
    )]
    pub line: String,
}

/// The most tickets one `split_ticket` makes.
pub const SPLIT_MAX: usize = 10;

/// One of the tickets `split_ticket` makes.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(inline)]
pub struct SubTicket {
    #[schemars(description = "The ticket's title, on one line (200 characters at most).")]
    pub title: String,
    #[schemars(description = "What to do in this ticket (10,000 characters at most).")]
    pub description: Option<String>,
    #[schemars(
        description = "Its acceptance criteria, one per item. Leave them out for two default ones."
    )]
    pub criteria: Option<Vec<String>>,
    #[schemars(
        description = "The images of your ticket this one gets a copy of, each named by its file or its rank in the list get_ticket gives. Leave it out for all of them, give an empty list for none."
    )]
    pub images: Option<Vec<ImageRef>>,
    #[schemars(
        description = "The other files of your ticket this one gets a copy of, each named by its file or its rank in the list get_ticket gives (files). Leave it out for all of them, give an empty list for none."
    )]
    pub files: Option<Vec<FileRef>>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SplitTicketArgs {
    #[schemars(description = "The tickets to make (10 at most), each with a title.")]
    pub tickets: Vec<SubTicket>,
    #[schemars(
        description = "true (the default): each ticket comes after the one before it, the first after yours; false: all come after yours alone and may run in parallel."
    )]
    pub chain: Option<bool>,
}

// ---------- scheduled tasks (ESC-448) ----------

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListScheduledTasksArgs {
    #[schemars(description = "The project: its id, or its name in any case.")]
    pub project: String,
}

/// How often a scheduled task comes back, as a tool's argument names it.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum RhythmArg {
    Daily,
    Weekly,
    Monthly,
    Cron,
}

/// The fields of a scheduled task that `create_scheduled_task` and `update_scheduled_task` share.
#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledFieldsArgs {
    #[schemars(
        description = "What each of its tickets is to do: the prompt its agent gets, in a few sentences or paragraphs (10,000 characters at most)."
    )]
    pub description: Option<String>,
    #[schemars(
        description = "The acceptance criteria of each of its tickets, one per item (30 at most, 500 characters each)."
    )]
    pub criteria: Option<Vec<String>>,
    #[schemars(
        description = "How often it comes back: daily (every day at time), weekly (on days at time), monthly (on day at time) or cron (as the cron expression cron says)."
    )]
    pub rhythm: Option<RhythmArg>,
    #[schemars(
        description = "The days of the week of a weekly rhythm, 1 (Monday) to 7 (Sunday), like [1, 4]."
    )]
    pub days: Option<Vec<u8>>,
    #[schemars(
        description = "The day of the month of a monthly rhythm, 1 to 31 (a month without it is skipped)."
    )]
    pub day: Option<u8>,
    #[schemars(
        description = "The time of a daily, weekly or monthly rhythm, in the machine's time, as HH:MM (24 hours), like 07:00."
    )]
    pub time: Option<String>,
    #[schemars(
        description = "The cron expression of a cron rhythm: five fields (minute, hour, day of the month, month, day of the week), like 0 7 * * 1, in the machine's time."
    )]
    pub cron: Option<String>,
    #[schemars(
        description = "When Escouade was closed at a due time: true (the default for a new task) runs it at Escouade's return, once however many were missed; false waits for the next due time."
    )]
    pub catch_up: Option<bool>,
    #[schemars(
        description = "The account its tickets' agents start on: its name (in any case) or its id, or auto (the default), the current account of the project's harness."
    )]
    pub account: Option<String>,
    #[schemars(
        description = "The model of its tickets' agents, as the window's model menu offers it (sonnet, opus, haiku for Claude Code…), or auto (the default)."
    )]
    pub model: Option<String>,
    #[schemars(
        description = "The effort of its tickets' agents (low, medium, high, xhigh or max), or auto (the default)."
    )]
    pub effort: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CreateScheduledTaskArgs {
    #[schemars(description = "The project: its id, or its name in any case.")]
    pub project: String,
    #[schemars(
        description = "The task's title, on one line (200 characters at most): its tickets have it."
    )]
    pub title: String,
    #[serde(flatten)]
    pub fields: ScheduledFieldsArgs,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct UpdateScheduledTaskArgs {
    #[schemars(description = "The project: its id, or its name in any case.")]
    pub project: String,
    #[schemars(description = "The scheduled task: its id, or its title in any case.")]
    pub task: String,
    #[schemars(description = "Its new title, on one line (200 characters at most).")]
    pub title: Option<String>,
    #[serde(flatten)]
    pub fields: ScheduledFieldsArgs,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PauseScheduledTaskArgs {
    #[schemars(description = "The project: its id, or its name in any case.")]
    pub project: String,
    #[schemars(description = "The scheduled task: its id, or its title in any case.")]
    pub task: String,
    #[schemars(
        description = "true pauses it (its due times pass without a ticket), false resumes it (from its next due time). Left out, true."
    )]
    pub paused: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DeleteScheduledTaskArgs {
    #[schemars(description = "The project: its id, or its name in any case.")]
    pub project: String,
    #[schemars(description = "The scheduled task: its id, or its title in any case.")]
    pub task: String,
}

// ---------- the Overseer's (ESC-462) ----------

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AddDirectiveArgs {
    #[schemars(
        description = "The id of the user's message that gives the instruction, as it came marked: m-3 for “[User’s message · m-3 · typed]”. Only a message of the user gives one."
    )]
    pub message: String,
    #[schemars(
        description = "The user's exact words in that message that give it (“you may merge on the portal”): they must be in the message, and name each action."
    )]
    pub quote: String,
    #[schemars(
        description = "What it says, in a few words, as the list of instructions shows it."
    )]
    pub summary: String,
    #[schemars(
        description = "The actions it allows: merge, push, tag, publish, approve (approve a ticket)."
    )]
    pub actions: Vec<String>,
    #[schemars(description = "Only on this project: its id, or its name in any case.")]
    pub project: Option<String>,
    #[schemars(description = "Only for this ticket: its key or its id.")]
    pub ticket: Option<String>,
    #[schemars(
        description = "Only for this release (a version, v2.3.0): a tag or a publication that names it."
    )]
    pub release: Option<String>,
    #[schemars(
        description = "Its end: a date and time in RFC 3339, or a date (YYYY-MM-DD, until the end of that day)."
    )]
    pub until: Option<String>,
    #[schemars(description = "true for one action only: used once, it is over.")]
    pub once: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RevokeDirectiveArgs {
    #[schemars(
        description = "The instruction to withdraw: its id (c-4). Or leave it out and give actions: every active instruction that allows one of them is withdrawn."
    )]
    pub directive: Option<String>,
    #[schemars(
        description = "The actions no instruction is to allow any more: merge, push, tag, publish, approve."
    )]
    pub actions: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct UndoActionArgs {
    #[schemars(
        description = "The action to undo: its id (a-7), as list_directives lists the latest actions."
    )]
    pub action: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct LeaveToUserArgs {
    #[schemars(description = "The agent whose request it is: its id, or its name in any case.")]
    pub agent: String,
    #[schemars(
        description = "Its project, when the agent's name is not enough: its id, or its name in any case."
    )]
    pub project: Option<String>,
    #[schemars(description = "The request's id, as list_requests gives it.")]
    pub request: String,
    #[schemars(
        description = "Why you leave it to the user, in one sentence: what the request does and what you would answer, said for the user."
    )]
    pub why: String,
    #[schemars(
        description = "For a permission: what you recommend the user answers (allow or deny), shown on the request in the box « À toi ». The user answers it; you never grant what you may not."
    )]
    pub recommend: Option<RecommendArg>,
}

/// What the Overseer recommends the user answers to a permission it leaves to them (ESC-646).
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum RecommendArg {
    Allow,
    Deny,
}

impl RecommendArg {
    pub fn name(self) -> &'static str {
        match self {
            RecommendArg::Allow => "allow",
            RecommendArg::Deny => "deny",
        }
    }
}

/// What the team's Overseer proposes to a member (OE-3).
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum ProposalArg {
    /// To entrust a ticket to the member: accepted, it is assigned to them.
    Entrust,
    /// To review their work, on the machine, from the branch pushed.
    Review,
    /// To take an interrupted ticket back on the machine.
    Resume,
    /// To change a setting of the team: for the administrators.
    Setting,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TeamProposeArgs {
    #[schemars(
        description = "The project of the team it is about: its id, or its name in any case."
    )]
    pub project: String,
    #[schemars(
        description = "What you propose: entrust (a ticket to the member), review (their work), resume (an interrupted ticket, on the machine) or setting (a setting of the team, to the administrators)."
    )]
    pub kind: ProposalArg,
    #[schemars(
        description = "The member it is for, by the name they wrote in the team's projects; left out for a setting (the administrators), or for resume (whoever held the ticket)."
    )]
    pub to: Option<String>,
    #[schemars(description = "The ticket it is about: its key or its id.")]
    pub ticket: Option<String>,
    #[schemars(
        description = "Your proposal, in one or two sentences, as the member reads it in their box (500 characters at most)."
    )]
    pub text: String,
}

// ---------- the box « À toi » (ESC-509, docs/INBOX.md § 9) ----------

/// The sort of a request.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum AskKindArg {
    Choice,
    Confirm,
    Answer,
    Task,
}

/// How urgent a request is.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum UrgencyArg {
    Normal,
    Today,
}

/// Which requests `list_asks` lists.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum AskStateArg {
    Open,
    Answered,
    All,
}

/// A file joined to a request or to one of its options.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(inline)]
pub struct AskFileArg {
    #[schemars(
        description = "Its name (only what follows the last slash is kept, made safe). Required with data; with path it is the file's name by default."
    )]
    pub name: Option<String>,
    #[schemars(
        description = "What it is, as an indication only: its type is the one its content has (a file said to be an image, by this or by its name, must be a PNG, JPEG, GIF, WebP or AVIF image)."
    )]
    pub media_type: Option<String>,
    #[schemars(
        description = "Its content in base64, for a small file (a request weighs 32 MiB at most: give a bigger file by its path). Give this or path, not both."
    )]
    pub data: Option<String>,
    #[schemars(
        description = "The path of a file on this computer, which is copied (it outlives your worktree). An agent of Escouade gives a file of its working folder only, by a path relative to it or a full one; Claude outside Escouade, a full path. Give this or data, not both."
    )]
    pub path: Option<String>,
}

/// An option of a choice.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(inline)]
pub struct AskOptionArg {
    #[schemars(description = "Its letter, a to f (by default its rank: a, b, c…).")]
    pub id: Option<String>,
    #[schemars(description = "Its label, on one line (60 characters at most).")]
    pub label: String,
    #[schemars(description = "What it is, in a few sentences (600 characters at most).")]
    pub description: Option<String>,
    #[schemars(
        description = "Its files: the renders of a design direction (dark and light), to compare side by side. They count in the request's 12 files."
    )]
    pub files: Option<Vec<AskFileArg>>,
}

/// The recommendation of a request.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(inline)]
pub struct AskRecommendArg {
    #[schemars(description = "The option recommended (a choice): its id.")]
    pub option: Option<String>,
    #[schemars(description = "The text offered (an answer), for the user to change.")]
    pub text: Option<String>,
    #[schemars(description = "Why (500 characters at most). Shown, never chosen for the user.")]
    pub why: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AskUserArgs {
    #[schemars(
        description = "choice (an option among 2 to 6, after comparing their renders), confirm (yes or no: a go-ahead), answer (a sentence the user writes) or task (something only the user can do, its steps ticked)."
    )]
    pub kind: AskKindArg,
    #[schemars(
        description = "The question, in one sentence, on one line (140 characters at most)."
    )]
    pub title: String,
    #[schemars(description = "The context, in Markdown (8,000 characters at most).")]
    pub body: Option<String>,
    #[schemars(description = "A choice's options, 2 to 6.")]
    pub options: Option<Vec<AskOptionArg>>,
    #[schemars(description = "A choice where several options may be chosen.")]
    pub multi: Option<bool>,
    #[schemars(description = "A task's steps, to tick (10 at most, 300 characters each).")]
    pub steps: Option<Vec<String>>,
    #[schemars(description = "Your recommendation, and why.")]
    pub recommend: Option<AskRecommendArg>,
    #[schemars(
        description = "What the answer unblocks, in one sentence (200 characters at most), like « DEM-13 and DEM-14 start on the direction chosen »."
    )]
    pub unblocks: Option<String>,
    #[schemars(
        description = "The tickets of the project that wait for the answer (10 at most): their keys or ids. The autopilot leaves them until it is answered; withdrawn or expired, they are blocked."
    )]
    pub tickets: Option<Vec<String>>,
    #[schemars(
        description = "normal (the default) or today. What cannot wait is a blocking question, not a request."
    )]
    pub urgency: Option<UrgencyArg>,
    #[schemars(description = "How long it lives: 14 days by default, 1 to 30.")]
    pub expires_in_days: Option<u32>,
    #[schemars(
        description = "true: the answer settles a decision of the product; once answered, you are told to propose it (propose_decision)."
    )]
    pub decision: Option<bool>,
    #[schemars(
        description = "true (the default): the answer comes to you as a message, which wakes you at rest; false: you read it by get_ask."
    )]
    pub wake: Option<bool>,
    #[schemars(
        description = "A confirm's yes label, like « Yes, publish » (24 characters at most)."
    )]
    pub yes_label: Option<String>,
    #[schemars(description = "A confirm's no label, like « Not yet » (24 characters at most).")]
    pub no_label: Option<String>,
    #[schemars(
        description = "A confirm that is a go-ahead (publish, sign, delete, spend): the user's alone, never left to an agent."
    )]
    pub gate: Option<bool>,
    #[schemars(
        description = "The request's own files: images (PNG, JPEG, GIF, WebP, AVIF), PDF, Markdown, Word, CSV or any other file. 12 files at most with the options', 25 MB each, 64 MB together."
    )]
    pub files: Option<Vec<AskFileArg>>,
    #[schemars(
        description = "The project: its id or its name. An agent of Escouade leaves it out for its own; Claude outside Escouade gives it."
    )]
    pub project: Option<String>,
    #[schemars(
        description = "The ticket it is about: its key or id. An agent of a ticket leaves it out for its own."
    )]
    pub ticket: Option<String>,
}

/// A file of a request, as the tools that name one take it.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(inline)]
pub struct AskFileRef {
    #[schemars(
        description = "The file's file, as get_ask gives it (files). Give this or index, not both."
    )]
    pub file: Option<String>,
    #[schemars(
        description = "The file's rank in the list get_ask gives (files), from 0. Give this or file, not both."
    )]
    pub index: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAskArgs {
    #[schemars(description = "The request: its id, like a-12.")]
    pub ask: String,
    #[schemars(description = "Its new title (a field left out keeps its value).")]
    pub title: Option<String>,
    #[schemars(description = "Its new context, in Markdown.")]
    pub body: Option<String>,
    #[schemars(
        description = "Its options, all of them: an option that goes takes its files with it, a new option's files come with it."
    )]
    pub options: Option<Vec<AskOptionArg>>,
    #[schemars(description = "A choice where several options may be chosen.")]
    pub multi: Option<bool>,
    #[schemars(description = "A task's steps, all of them.")]
    pub steps: Option<Vec<String>>,
    #[schemars(description = "Your recommendation, and why.")]
    pub recommend: Option<AskRecommendArg>,
    #[schemars(description = "What the answer unblocks, in one sentence.")]
    pub unblocks: Option<String>,
    #[schemars(description = "normal or today.")]
    pub urgency: Option<UrgencyArg>,
    #[schemars(description = "How long it lives from now: 1 to 30 days.")]
    pub expires_in_days: Option<u32>,
    #[schemars(description = "A confirm's yes label.")]
    pub yes_label: Option<String>,
    #[schemars(description = "A confirm's no label.")]
    pub no_label: Option<String>,
    #[schemars(description = "Files to add to the request itself.")]
    pub add_files: Option<Vec<AskFileArg>>,
    #[schemars(description = "Files to take away.")]
    pub remove_files: Option<Vec<AskFileRef>>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct WithdrawAskArgs {
    #[schemars(description = "The request: its id, like a-12.")]
    pub ask: String,
    #[schemars(
        description = "Why it no longer applies or how it was settled, in one sentence (300 characters at most): the note the user reads in its trace (« tranché dans la conversation du chef : B »)."
    )]
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListAsksArgs {
    #[schemars(description = "Only the requests of this project: its id or its name.")]
    pub project: Option<String>,
    #[schemars(
        description = "true (the default): your own requests; false: every request you see. Claude outside Escouade has the requests it left as its own."
    )]
    pub mine: Option<bool>,
    #[schemars(
        description = "open (the default: open or put off), answered (answered or read) or all."
    )]
    pub state: Option<AskStateArg>,
    #[schemars(
        description = "true: only the requests the user left to you to answer (answer_ask)."
    )]
    pub delegated: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetAskArgs {
    #[schemars(description = "The request: its id, like a-12.")]
    pub ask: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WaitAskArgs {
    #[schemars(description = "The request: its id, like a-12.")]
    pub ask: String,
    #[schemars(
        description = "The most seconds to wait: 120 by default, 240 at most (a longer wait is cut to it), 1 at least."
    )]
    pub timeout_seconds: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetAskFileArgs {
    #[schemars(description = "The request: its id, like a-12.")]
    pub ask: String,
    #[schemars(
        description = "The file's file, as get_ask gives it (files). Give this or index, not both."
    )]
    pub file: Option<String>,
    #[schemars(
        description = "The file's rank in the list get_ask gives (files), from 0. Give this or file, not both."
    )]
    pub index: Option<u32>,
    #[schemars(
        description = "A file that is no image: where to start reading, in bytes (0, its start, by default)."
    )]
    pub offset: Option<u64>,
    #[schemars(
        description = "The most bytes to read of a file that is no image: 8192 by default, 1 at least and 65536 at most."
    )]
    pub bytes: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AnswerAskArgs {
    #[schemars(description = "The request the user left to you: its id, like a-12.")]
    pub ask: String,
    #[schemars(
        description = "A choice: the options chosen, by id (one unless the choice is multi)."
    )]
    pub options: Option<Vec<String>>,
    #[schemars(description = "A confirm: yes (true) or no (false).")]
    pub yes: Option<bool>,
    #[schemars(description = "An answer: its text.")]
    pub text: Option<String>,
    #[schemars(description = "A word for the author (2,000 characters at most).")]
    pub note: Option<String>,
}

/// What a line of the box « À toi » is about, for `claim_inbox_view` and `settle_inbox_view`
/// (ESC-557): one of `ticket`, `agent`, `decision`, `ask`, `docs` or `pull_request`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ClaimInboxViewArgs {
    #[schemars(
        description = "A ticket « À tester » or blocked: its key (like ATL-12, in any case) or its id."
    )]
    pub ticket: Option<String>,
    #[schemars(
        description = "An agent stopped on a request (permission, question, plan): its id or its name. Its requests of now are taken in hand; a new one comes in the box."
    )]
    pub agent: Option<String>,
    #[schemars(
        description = "A decision proposed: its id, as list_decisions gives it (with project)."
    )]
    pub decision: Option<String>,
    #[schemars(description = "A request of the box: its id, like a-12.")]
    pub ask: Option<String>,
    #[schemars(description = "true: the docs to share of project.")]
    pub docs: Option<bool>,
    #[schemars(
        description = "A review the code host asks of the user: its number (with project)."
    )]
    #[serde(rename = "pullRequest")]
    pub pull_request: Option<u64>,
    #[schemars(
        description = "The project of a decision, of the docs or of a pull request: its id or its name. Your own by default."
    )]
    pub project: Option<String>,
    #[schemars(
        description = "What you are doing, in one sentence (200 characters at most), the user reads it: « vérification en cours, chaîne de tests »."
    )]
    pub note: Option<String>,
    #[schemars(description = "true: give it back, it waits for the user again (no note needed).")]
    pub release: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SettleInboxViewArgs {
    #[schemars(
        description = "A ticket « À tester » or blocked you settled another way (merged by hand): its key (like ATL-12, in any case) or its id."
    )]
    pub ticket: Option<String>,
    #[schemars(
        description = "A decision proposed by a ticket you merged: its id, as list_decisions gives it (with project)."
    )]
    pub decision: Option<String>,
    #[schemars(description = "A request of the box: its id, like a-12.")]
    pub ask: Option<String>,
    #[schemars(description = "An agent stopped on a request: its id or its name.")]
    pub agent: Option<String>,
    #[schemars(description = "true: the docs to share of project.")]
    pub docs: Option<bool>,
    #[schemars(
        description = "A review the code host asks of the user: its number (with project)."
    )]
    #[serde(rename = "pullRequest")]
    pub pull_request: Option<u64>,
    #[schemars(
        description = "The project of a decision, of the docs or of a pull request: its id or its name. Your own by default."
    )]
    pub project: Option<String>,
    #[schemars(
        description = "How it was settled, in one sentence (200 characters at most), the user reads it in the trace: « fusionné à la main sur main en 79fe7aec »."
    )]
    pub note: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListBrowsersArgs {
    #[schemars(
        description = "The project: its id, or its name in any case. An agent of Escouade leaves it out: it sees the browsers of its own project alone. Claude outside Escouade gives it."
    )]
    pub project: Option<String>,
}

/// What `read_browser` gives of a page: its HTML or its visible text.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum ReadWhatArg {
    Html,
    Text,
}

/// Where `open_browser` shows the browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum PlaceArg {
    Full,
    Beside,
    Below,
    Quiet,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct OpenBrowserArgs {
    #[schemars(
        description = "An http or https address. On an origin of your project's launch (its launch commands' addresses, localhost at the ports they declare) it opens without asking; any other address of the internet is asked of the user, once per origin. Never Escouade's own addresses, file:, data:, javascript:, blob: or another scheme; localhost, 127.0.0.1 or [::1] at a port no launch of the project declares is refused. With launch: an address of the same origin."
    )]
    pub url: Option<String>,
    #[schemars(
        description = "true: the page of your launch (your test's, else the project's launch command), at its address or at url."
    )]
    pub launch: Option<bool>,
    #[schemars(
        description = "Claude Code only: \"last\" for the last artifact you published (your Artifact tool's result), or the address of one you published in this conversation. Opened without asking, to show it; not with url or launch."
    )]
    pub artifact: Option<String>,
    #[schemars(
        description = "beside (the default): in a pane beside your conversation; below: under it; full: alone in the main area; quiet: its row alone, nothing shown."
    )]
    pub place: Option<PlaceArg>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CloseBrowserArgs {
    #[schemars(
        description = "The browser, by the key list_browsers or open_browser gives: one you opened is closed; on the page of your launch your driving stops and its row stays."
    )]
    pub browser: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ReadBrowserArgs {
    #[schemars(
        description = "The browser, by the key list_browsers gives: the id of the agent for the page of its test, run:<project>:<command>, or browser:<id>."
    )]
    pub browser: String,
    #[schemars(
        description = "A CSS selector (200 characters at most, without :has(), four levels at most): only the elements it matches, end to end, matched saying how many. Left out: the whole document."
    )]
    pub selector: Option<String>,
    #[schemars(
        description = "html (the default): the serialized DOM, masked; text: the visible text (innerText)."
    )]
    pub what: Option<ReadWhatArg>,
    #[schemars(
        description = "The most characters answered: 50000 by default, 200000 at most. Beyond it the HTML is cut at a tag, truncated true and total_chars saying how long it was."
    )]
    pub max_chars: Option<u64>,
}

/// The template of a page (`show_page`, ESC-673).
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum PageTemplateArg {
    Review,
    Diagram,
    Compare,
    Html,
    Custom,
}

/// Where a page opens.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum PageOpenArg {
    Beside,
    Quiet,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ShowPageArgs {
    #[schemars(
        description = "One line, 120 characters at most: the name of the page's row in « Navigateurs » and of its card."
    )]
    pub title: String,
    #[schemars(
        description = "review (an end-of-batch or pre-merge review), diagram (a Mermaid diagram), compare (options side by side), html (your own page: html or file) or custom (the page of one's own the user set for the project: give it your data, which it reads in window.escouade.data; refused, saying what to take, when none is set)."
    )]
    pub template: PageTemplateArg,
    #[schemars(
        description = "For review, diagram and compare: the template's data, a JSON object of its schema, 256 KB at most; for custom, any JSON value the page reads (window.escouade.data), 256 KB at most. Refused with every field that does not fit, by its path."
    )]
    pub data: Option<serde_json::Value>,
    #[schemars(
        description = "For html: the document, 2 MB at most. Give html or file, not both. What it names relatively has no folder to come from: give a file for a page with its own files."
    )]
    pub html: Option<String>,
    #[schemars(
        description = "For html: an .html file of your working folder (relative to it, or absolute within it). The files it names relatively (./app.js, img/x.png, a style sheet's url(), a script's import from \"./…\") come with it, taken from its own folder and its subfolders alone; a name that leaves the folder, a hidden file or one that is not there is left out (left_out). 64 files and 10 MB per version."
    )]
    pub file: Option<String>,
    #[schemars(
        description = "One of your pages (p-<n>): makes a new version of it rather than a new page. A page keeps its 10 last versions."
    )]
    pub page: Option<String>,
    #[schemars(
        description = "beside (the default: beside your conversation when the user is looking at it) or quiet (its row waits). The answer's opened says what happened: beside, on screen; waiting, its row waiting in « Navigateurs » for the user."
    )]
    pub open: Option<PageOpenArg>,
    #[schemars(
        description = "The request the page carries (choice or confirm), left in the user's box « À toi » as by ask_user: its options are drawn in the page (a template draws them; your own html proposes one by POST _/choose with {\"options\": [\"a\"]}) and the box shows it too. A click in the page only proposes: the answer goes when the user sends it in Escouade's band, and comes to you as ask_user's does. A go-ahead (gate) is never proposed from the page: the user answers it in Escouade. Left out on a new version, the page keeps its request."
    )]
    pub ask: Option<PageAskArg>,
}

/// What a page's request may be: a choice, or a yes or no.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum PageAskKindArg {
    Choice,
    Confirm,
}

/// The request a page carries: `ask_user`'s fields for a choice or a confirm.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(inline)]
pub struct PageAskArg {
    #[schemars(description = "choice (an option among 2 to 6) or confirm (yes or no).")]
    pub kind: PageAskKindArg,
    #[schemars(
        description = "The question, in one sentence, on one line (140 characters at most)."
    )]
    pub title: String,
    #[schemars(description = "The context, in Markdown (8,000 characters at most).")]
    pub body: Option<String>,
    #[schemars(
        description = "A choice's options, 2 to 6 (their id a to f, by default their rank). Their renders are in the page, not in files."
    )]
    pub options: Option<Vec<AskOptionArg>>,
    #[schemars(description = "A choice where several options may be chosen.")]
    pub multi: Option<bool>,
    #[schemars(description = "Your recommendation, and why.")]
    pub recommend: Option<AskRecommendArg>,
    #[schemars(
        description = "What the answer unblocks, in one sentence (200 characters at most)."
    )]
    pub unblocks: Option<String>,
    #[schemars(
        description = "The tickets of the project that wait for the answer (10 at most): their keys or ids."
    )]
    pub tickets: Option<Vec<String>>,
    #[schemars(description = "normal (the default) or today.")]
    pub urgency: Option<UrgencyArg>,
    #[schemars(description = "How long it lives: 14 days by default, 1 to 30.")]
    pub expires_in_days: Option<u32>,
    #[schemars(
        description = "true: the answer settles a decision of the product; once answered, you are told to propose it (propose_decision)."
    )]
    pub decision: Option<bool>,
    #[schemars(
        description = "true (the default): the answer comes to you as a message; false: you read it by get_ask."
    )]
    pub wake: Option<bool>,
    #[schemars(description = "A confirm's yes label (24 characters at most).")]
    pub yes_label: Option<String>,
    #[schemars(description = "A confirm's no label (24 characters at most).")]
    pub no_label: Option<String>,
    #[schemars(
        description = "A confirm that is a go-ahead (publish, sign, delete, spend): never proposed from the page, the user answers it in Escouade alone."
    )]
    pub gate: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PageArgs {
    #[schemars(description = "One of your pages, by its number (p-<n>), as show_page gave it.")]
    pub page: String,
}

/// The width `capture_browser` takes a page at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum CaptureWidthArg {
    Current,
    Full,
    Tablet,
    Mobile,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CaptureBrowserArgs {
    #[schemars(
        description = "The browser, by the key list_browsers gives: the id of the agent for the page of its test, run:<project>:<command>, or browser:<id>."
    )]
    pub browser: String,
    #[schemars(
        description = "A CSS selector (200 characters at most, without :has(), four levels at most): the first visible element it matches, what of it shows in the view. Left out: the view."
    )]
    pub selector: Option<String>,
    #[schemars(
        description = "current (the default): as shown; full, tablet (768 px) or mobile (390 px): taken at that width, then put back (the user sees the page change meanwhile)."
    )]
    pub width: Option<CaptureWidthArg>,
    #[schemars(
        description = "true: the whole document, 8000 CSS pixels high at most (not with a selector; not under macOS). false by default."
    )]
    pub full_page: Option<bool>,
}

/// From where `browser_console` reads: a cursor a read gave or an ISO 8601 time (a string), or
/// milliseconds since 1970 (a number).
#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
#[schemars(inline)]
pub enum SinceArg {
    Millis(u64),
    Text(String),
}

/// A level of the console `browser_console` keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum ConsoleLevelArg {
    Error,
    Warn,
    Info,
    Log,
    Debug,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct BrowserConsoleArgs {
    #[schemars(
        description = "The browser, by the key list_browsers gives: the id of the agent for the page of its test, run:<project>:<command>, or browser:<id>."
    )]
    pub browser: String,
    #[schemars(
        description = "From where to read: the cursor the previous browser_console answered (only what came after it), an ISO 8601 time (2026-11-26T10:00:00Z), or milliseconds since 1970 as a number. Left out: everything the buffers keep since the browser opened."
    )]
    pub since: Option<SinceArg>,
    #[schemars(
        description = "The console's levels to keep, among error, warn, info, log and debug. Left out (or empty): all."
    )]
    pub levels: Option<Vec<ConsoleLevelArg>>,
    #[schemars(
        description = "The failed requests too (a status of 400 or more, or no answer): true by default."
    )]
    pub network: Option<bool>,
    #[schemars(
        description = "The most entries of the console, and the most requests, answered: 200 by default, 500 at most. What is left comes with the next read from the cursor answered."
    )]
    pub limit: Option<u64>,
}

/// What `drive_browser` does (ESC-679, AB-7), one action per call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub enum DriveActionArg {
    Navigate,
    Back,
    Forward,
    Reload,
    Wait,
    ScrollTo,
    Scroll,
    Highlight,
    Clear,
    Width,
    Tab,
    Click,
    Type,
    Select,
    Press,
    Version,
}

/// What `wait` waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum WaitForArg {
    Load,
    Target,
}

/// The widths of the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum DriveWidthArg {
    Full,
    Tablet,
    Mobile,
}

/// A key `press` gives: the closed list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[schemars(inline)]
pub enum PressKeyArg {
    Enter,
    Escape,
    Tab,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    PageUp,
    PageDown,
    Home,
    End,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DriveBrowserArgs {
    #[schemars(
        description = "The row, by the key list_browsers gives: your agent's id for the page of your test, run:<project>:<command>, browser:<id> for a tab you opened, page:p-<n> for one of your pages."
    )]
    pub browser: String,
    #[schemars(
        description = "One action. To show (without asking, everywhere): scroll_to, scroll, highlight, clear, width, wait; reload, back, forward on a tab; version on one of your pages. To act: tab, click, type, select, press, navigate: without asking on your project's launch; outside it (an artifact, a third party's site) with the user's leave, once per origin and per browser; on one of your pages, tab alone."
    )]
    pub action: DriveActionArg,
    #[schemars(
        description = "The element: #id, a CSS selector (200 characters at most, without :has(), four levels at most), text=Envoyer (the first visible clickable element of that text), or on one of your pages a key of its template (criteria.2, sections.perf, verdict.a, nodes.A). For scroll_to, highlight, tab, click, type, select, and wait with for target."
    )]
    pub target: Option<String>,
    #[schemars(
        description = "scroll_to and highlight: the <iframe> (#id or a CSS selector) whose frame holds target, such as an artifact of claude.ai in its frame of another origin. Under Windows the gesture is made in the frame; under macOS and Linux, or without target, on the frame as a whole (the answer says frame: inside or whole). The frame's content is never read."
    )]
    pub frame: Option<String>,
    #[schemars(
        description = "navigate: an address of the browser's origin (or of your project's launch). Another origin is opened by open_browser, which asks the user."
    )]
    pub url: Option<String>,
    #[schemars(description = "wait: load (the default) or target.")]
    #[serde(rename = "for")]
    pub wait_for: Option<WaitForArg>,
    #[schemars(description = "wait: the seconds to wait at most, 30 at most (10 by default).")]
    pub timeout: Option<u64>,
    #[schemars(description = "scroll: the pixels, -5000 to 5000 (down when positive).")]
    pub by: Option<i64>,
    #[schemars(description = "highlight: the label beside the contour, 60 characters at most.")]
    pub label: Option<String>,
    #[schemars(description = "width: full, tablet (768 px) or mobile (390 px).")]
    pub width: Option<DriveWidthArg>,
    #[schemars(
        description = "type: the text, 2000 characters at most; what the field held is replaced. Never a secret of Escouade; a password field only on your project's launch and with the user's leave (asked once per browser)."
    )]
    pub text: Option<String>,
    #[schemars(description = "type: press Enter after the text.")]
    pub submit: Option<bool>,
    #[schemars(description = "select: the value of the option, or its label.")]
    pub value: Option<String>,
    #[schemars(
        description = "press: Enter, Escape, Tab, ArrowUp, ArrowDown, ArrowLeft, ArrowRight, PageUp, PageDown, Home or End, in the focused element."
    )]
    pub key: Option<PressKeyArg>,
    #[schemars(description = "version: the version of your page to show (get_page lists them).")]
    pub n: Option<u32>,
    #[schemars(
        description = "true: after the gesture, the band shows « Continuer » and the tool waits for the user's click, 5 minutes at most; user then says continued, took_hand or timeout."
    )]
    pub wait_user: Option<bool>,
    #[schemars(
        description = "true: an image of the view after the gesture, within capture_browser's bounds and leaves (20 a minute)."
    )]
    pub look: Option<bool>,
}
