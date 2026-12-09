# The spec and decisions

A project’s spec and its decisions are Markdown files in its repository, which the agents read and keep up to date with the code. You find a page or a decision with Ctrl+K, and read why something changed in “What changes”, on the ticket.

## The files

Everything is under `.escouade/`, in the project’s repository, with the code:

- `.escouade/spec/<subject>/<page>.md`: the pages of the spec, by subject;
- `.escouade/decisions/`: the register of decisions, one per file, numbered.

They are files like any other: you read and edit them in [the editor](editor) or elsewhere, and they leave with the commit of the ticket that changes them. There is no tab, no separate branch and no button to share them: git takes care of it, as for the code.

A page starts with an optional header (`title`, `subject`, `tickets`…), then its text. A file written by hand, without a header, is a page all the same.

## The agents keep the spec

Every agent of a project that has at least one page of spec is told one line when it starts: “The product’s spec is in `.escouade/spec/`: read the page of the subject, and update it if your ticket changes what the product does.”

- The agent reads and writes the files directly, or through the [MCP server](mcp) tools `get_spec_tree`, `read_spec_page`, `write_spec_page` and `search_spec`. A page a ticket’s agent writes through `write_spec_page` gets the ticket’s key in its `tickets`.
- Its changes to the spec are on its ticket’s branch, and are merged with its code.
- No decision is asked of a ticket. Nothing blocks the approval: it is for the review to see whether the spec followed.

## Why something changed: “What changes”

A ticket “To review” has a “What changes” button on its [Kanban](board) card, when the [MCP server](mcp) is on; the same view opens on its “Ticket to approve” line in the [“Your turn” box](inbox).

- **“Why”**: the answers of “Your turn” that settled it (“Your choice · “Your turn” a-12”, the question, the option chosen and the day), then what the agent says it did (“Written by the agent”) and its criteria, met or not.
- **“The spec, updated with the code”**: the pages of `.escouade/spec/` the ticket changes, with their lines added and removed; the first one also shows its first changed lines. Click a page to open its diff. Otherwise: “This ticket changes no page of the spec.”

A request of “Your turn” that an agent marks as a decision (`decision: true` of `ask_user`) stays tied to the tickets it unblocks: your answer comes back in their “What changes”.

## Finding a page or a decision: Ctrl+K

`Ctrl+K` (`⌘K` on macOS) opens “Search conversations, the spec and decisions”: the same palette as for [the conversations](overview#searching-conversations).

- A page is found by its title or its text; a decision by its number (`5` or `#5`), its title or its text.
- They are the spec and decisions of the project on screen, whatever “This project” or “All projects” says (that only sets the conversations). They come first, grouped “Spec” and “Decisions”; a number alone is enough, from one digit.
- A result opens in [the editor](editor), at the sentence found. The editor must be on in Settings › Features; otherwise the palette says so.

The search reads the files of the project’s folder, on your machine: no agent, no network.

## The decisions

The register `.escouade/decisions/` stays readable, with its numbers: a decision is quoted by its number and found with Ctrl+K. Escouade no longer numbers a new one when a ticket is approved. A choice about the product is settled in “Your turn”, and read again in the “What changes” of the tickets it unblocked.

## Since 2.3

The Docs tab and its spaces are gone. What they did is done elsewhere:

| Before | Now |
|---|---|
| The Docs tab, the map of subjects, the tree of pages | The files of `.escouade/spec/`, the editor and Ctrl+K |
| The discussions about the spec | An ordinary agent, which reads and writes the spec |
| “Plan tickets”: from the spec to tickets | The squad lead, or `create_ticket` of the MCP server |
| The documents dropped | The files attached to tickets, agents and “Your turn” |
| The docs branch and “Sync” | The ticket’s commit: the spec leaves with the code |
| The comparison to the code, importing a spec | The ticket’s review |
| A decision proposed at each ticket | The why in “What changes” |

Nothing is deleted: `.escouade/documents/` stays in the repository, as it is.

On the first start of 2.3, Escouade copies once, into `.escouade/` of the project’s folder, the spec, decisions and documents that were on the docs branch or on the team server. It commits nothing and overwrites no file: git shows you what arrived, for you to commit. A file that already exists with other content stays where it was.
