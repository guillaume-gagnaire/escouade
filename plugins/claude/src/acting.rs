//! The tools of Escouade's server that act, which Claude Code asks for in Plan and in Auto (ESC-962).
//!
//! In « Demander » and « Édits auto », Claude Code asks before every tool of Escouade. In Plan it lets a tool that only
//! reads go to its classifier, and in Auto it lets every one go: no card. An agent of Escouade acts on its own project and
//! on every one that is not private, so a card stands before each tool that acts, in those two modes too: a rule « ask »
//! of its process, which holds whatever its classifier says and over a rule of the user's that allows it.
//!
//! **Acting** is to approve, send back, delete, resolve, settle, set, start, stop, answer for the user, schedule, cancel.
//! Making or changing a ticket, writing a message, the memory or the spec, reporting one's progress is writing, not acting:
//! no card, the server bounds it to the agent's own project (ESC-942). Neither for a tool that reads.
//!
//! The squad lead the user chose for the project (`projects[].chef`) has none of these rules: it stays autonomous under
//! Claude Code's classifier, by the rule of delegation Escouade already holds (ESC-934). Nor in Bypass, where a rule « ask »
//! would still ask.
//!
//! Every tool of the server is in one of the two lists: a test of the core (`mcp/tests.rs`) reads them against the tools
//! it serves, and fails for a new tool in neither.

/// The tools that act: a card before each, in Plan and in Auto, but for the squad lead.
pub const ACTING: [&str; 26] = [
    // Approve, send back, start, take up again, settle a ticket's block.
    "approve_ticket",
    "reject_ticket",
    "start_ticket",
    "resume_ticket",
    "resolve_conflict",
    "dismiss_block",
    // Delete.
    "delete_ticket",
    "delete_folder",
    "delete_agent",
    "delete_scheduled_task",
    // Set a project, start, stop, move an agent to another account.
    "set_board",
    "create_agent",
    "stop_agent",
    "stop_background_work",
    "switch_agent_account",
    // Answer for the user, settle a line of their box.
    "answer_permission",
    "answer_question",
    "answer_ask",
    "claim_inbox_view",
    "settle_inbox_view",
    // Schedule.
    "create_scheduled_task",
    "update_scheduled_task",
    "pause_scheduled_task",
    // The user's instructions, and undoing an action.
    "add_directive",
    "revoke_directive",
    "undo_action",
];

/// The tools that read or write without acting: no card of this rule (Claude Code's own mode decides).
pub const NOT_ACTING: [&str; 57] = [
    // Read.
    "list_projects",
    "list_agents",
    "list_folders",
    "list_tickets",
    "get_ticket",
    "list_pull_requests",
    "get_pull_request",
    "get_ticket_image",
    "get_ticket_file",
    "list_asks",
    "get_ask",
    "wait_ask",
    "get_ask_file",
    "get_board",
    "get_workflow",
    "search_memory",
    "read_memory",
    "get_spec_tree",
    "read_spec_page",
    "search_spec",
    "get_usage",
    "list_backups",
    "get_agent_summary",
    "list_background_work",
    "get_background_output",
    "list_requests",
    "wait_ticket",
    "list_scheduled_tasks",
    "list_directives",
    "list_browsers",
    "read_browser",
    "get_page",
    "capture_browser",
    "browser_console",
    // Write: tickets, folders, messages, memory, spec, one's own requests and progress.
    "create_ticket",
    "update_ticket",
    "move_ticket",
    "split_ticket",
    "create_folder",
    "update_folder",
    "move_agent",
    "send_message",
    "message_subagent",
    "report_progress",
    "write_memory",
    "forget_memory",
    "write_spec_page",
    "ask_user",
    "update_ask",
    "withdraw_ask",
    // A proposal the member accepts or not, a request left to the user: nothing done for them.
    "team_propose",
    "leave_to_user",
    // Showing: Escouade asks the user itself for an origin that is not the project's launch.
    "open_browser",
    "close_browser",
    "drive_browser",
    "show_page",
    "close_page",
];

/// The server's name in Claude Code's tools (`mcp__escouade__<tool>`).
const SERVER: &str = "mcp__escouade__";

/// Whether the agent's process has the rules in `mode`: in Plan and in Auto, for an agent that is not its project's squad
/// lead.
pub fn carded(mode: &str, chef: bool) -> bool {
    !chef && matches!(mode, "plan" | "auto")
}

/// The rules « ask » of the tools that act.
pub fn rules() -> Vec<String> {
    ACTING.iter().map(|t| format!("{SERVER}{t}")).collect()
}
