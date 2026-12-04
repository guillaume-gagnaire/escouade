//! The lines the client writes in the conversation, in the app's language (`fr`, else English). `{name}` is the
//! harness's, as its manifest names it.

pub(crate) fn tr(lang: &str, fr: String, en: String) -> String {
    if lang == "fr" {
        fr
    } else {
        en
    }
}

pub(crate) fn protocol_refused(lang: &str, name: &str, version: &str) -> String {
    let ours = crate::PROTOCOL;
    tr(
        lang,
        format!("{name} parle ACP {version}, Escouade ACP {ours} : mets {name} à jour."),
        format!("{name} speaks ACP {version}, Escouade ACP {ours}: update {name}."),
    )
}

pub(crate) fn session_refused(lang: &str, name: &str, e: &str) -> String {
    tr(
        lang,
        format!("{name} n’a pas ouvert la session de l’agent : {e}. S’il demande une connexion, connecte-le dans un terminal."),
        format!("{name} didn’t open the agent’s session: {e}. If it asks for a sign-in, sign it in in a terminal."),
    )
}

/// Its harness asks to be signed in (`authenticate`, ESC-20) and none of its methods fits the account, or it refused
/// the one chosen: no session, the account to connect. `offered`: the ids of its methods, when none fit; `refused`: its
/// words.
pub(crate) fn connect_account(
    lang: &str,
    name: &str,
    by_key: bool,
    offered: Option<&str>,
    refused: Option<&str>,
) -> String {
    let (why_fr, why_en) = match (refused, offered) {
        (Some(e), _) => (
            format!("il a refusé la connexion : {e}"),
            format!("it refused the sign-in: {e}"),
        ),
        (None, Some(o)) if by_key => (
            format!("il n’offre pas de connexion par clé d’API (ses méthodes : {o})"),
            format!("it offers no sign-in by API key (its methods: {o})"),
        ),
        (None, Some(o)) => (
            format!("il n’offre pas de connexion gardée sur cette machine (ses méthodes : {o})"),
            format!("it offers no sign-in kept on this machine (its methods: {o})"),
        ),
        (None, None) => (String::new(), String::new()),
    };
    match by_key {
        true => tr(
            lang,
            format!("Connecte ce compte : {name} n’ouvre pas la session de l’agent sans connexion, et {why_fr}. Donne de nouveau sa clé dans Réglages › Comptes, « Changer la clé… »."),
            format!("Connect this account: {name} doesn’t open the agent’s session without a sign-in, and {why_en}. Give its key again in Settings › Accounts, “Change the key…”."),
        ),
        false => tr(
            lang,
            format!("Connecte ce compte : {name} n’ouvre pas la session de l’agent sans connexion, et {why_fr}. Connecte-le dans Réglages › Comptes, ou donne-lui une clé d’API."),
            format!("Connect this account: {name} doesn’t open the agent’s session without a sign-in, and {why_en}. Sign it in in Settings › Accounts, or give it an API key."),
        ),
    }
}

pub(crate) fn not_resumed(lang: &str, name: &str) -> String {
    tr(
        lang,
        format!("La session {name} n’a pas pu être reprise : nouvelle session (contexte vidé)"),
        format!("The {name} session couldn’t be resumed: new session (context cleared)"),
    )
}

/// The agent's harness loads no session (`loadSession` false): a new one, said (ESC-491).
pub(crate) fn no_load(lang: &str, name: &str) -> String {
    tr(
        lang,
        format!("{name} ne reprend pas sa session : l’agent repart d’une session neuve."),
        format!("{name} doesn’t resume its session: the agent starts again on a new session."),
    )
}

/// What the new session is given in place of the one lost: the agent's instructions, and what Escouade knows of what it
/// did (`recap`).
pub(crate) fn given_again(lang: &str, recap: bool) -> String {
    match recap {
        true => tr(
            lang,
            "Ses consignes lui sont redonnées avec son prochain message, et un résumé de ce qu’il a fait.".into(),
            "Its instructions are given again with its next message, and a summary of what it did.".into(),
        ),
        false => tr(
            lang,
            "Ses consignes lui sont redonnées avec son prochain message.".into(),
            "Its instructions are given again with its next message.".into(),
        ),
    }
}

pub(crate) fn fence_missing(lang: &str, name: &str) -> String {
    tr(
        lang,
        format!("{name} lit et écrit les fichiers lui-même, sans les faire passer par Escouade (son manifeste le dit) : la clôture des projets privés ne tiendrait pas, l’agent ne démarre pas dans ce projet privé."),
        format!("{name} reads and writes files by itself, without passing them through Escouade (its manifest says so): the fence of private projects wouldn’t hold, the agent doesn’t start in this private project."),
    )
}

pub(crate) fn read_only_missing(lang: &str, name: &str) -> String {
    tr(
        lang,
        format!("{name} n’a pas de mode qui ne change rien (son manifeste n’en dit aucun) : il ne tient pas une discussion en lecture seule."),
        format!("{name} has no mode that changes nothing (its manifest names none): it doesn’t hold a read-only discussion."),
    )
}

pub(crate) fn fence_leak(lang: &str, name: &str, path: &str) -> String {
    tr(
        lang,
        format!("{name} a lu ou modifié {path} sans le faire passer par Escouade : la clôture des projets privés ne tient pas pour ces accès, que seules ses permissions protègent."),
        format!("{name} read or changed {path} without passing it through Escouade: the fence of private projects doesn’t hold for these, which only its permissions protect."),
    )
}

pub(crate) fn outside(lang: &str) -> String {
    tr(
        lang,
        "Hors du dossier de l’agent".into(),
        "Outside the agent’s folder".into(),
    )
}

pub(crate) fn mcp_tool(lang: &str, server: &str, tool: &str) -> String {
    tr(
        lang,
        format!("Serveur MCP {server}, outil {tool}"),
        format!("MCP server {server}, tool {tool}"),
    )
}

pub(crate) fn not_translated(lang: &str, name: &str, what: &str) -> String {
    tr(lang, format!("{name} : {what}"), format!("{name}: {what}"))
}

/// What the agent is told of a file refused (in English: the model reads it).
pub(crate) fn fenced_file(path: &str) -> String {
    format!("Refused by Escouade: {path} is in a private project, out of this agent's reach.")
}

pub(crate) fn not_absolute(path: &str) -> String {
    format!("Refused by Escouade: {path} is not an absolute path.")
}

pub(crate) fn out_of_reach(path: &str) -> String {
    format!("Refused by Escouade: {path} is out of this agent's folders.")
}

pub(crate) fn read_only_file(path: &str) -> String {
    format!("Refused by Escouade: this agent is read-only, {path} is not written.")
}
