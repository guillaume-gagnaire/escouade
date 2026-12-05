import { defineZone } from '../types';

// The box “Your turn” (ESC-513): what Escouade puts in it of its own, and the summary of its notifications.
export default defineZone('inboxViews', {
  kind: {
    permission: 'Permission',
    question: 'Question',
    plan: 'Plan',
    ticketReview: 'Ticket to approve',
    ticketBlocked: 'Blocked ticket',
    decision: 'Proposed decision',
    docs: 'Docs to share',
    review: 'Review',
    handoff: 'Agent passed',
    teamAccept: 'Ticket to accept',
    teamProposal: 'Proposal of the team’s Overseer',
    scheduled: 'Scheduled task to accept',
    connector: 'Private network cut',
    teamProject: 'Project proposed to the team',
  },
  stopped: 'the agent has stopped',
  /** The tooltip of the box's tile: the views it counts besides the requests and the agents stopped. */
  tileViews: {
    one: '{count} other thing to settle (ticket, decision, docs, review)',
    other: '{count} other things to settle (tickets, decisions, docs, reviews)',
  },
  docsTitle: { one: '{count} file of the docs to share', other: '{count} files of the docs to share' },
  planTitle: 'Approve the plan',
  prTitle: '{word} #{number} · {title}',
  since: 'for {since}',
  until: 'until {when}',
  partial: 'without all its criteria',
  conflict: 'conflict',
  /** A ticket of its own target (ESC-552), on its line. */
  to: 'to {branch}',
  act: {
    allow: 'Allow',
    always: 'Always allow',
    deny: 'Deny',
    answer: 'Answer',
    inConversation: 'Answer in the conversation',
    approvePlan: 'Approve the plan',
    approve: 'Approve',
    reject: 'Send back to the agent',
    rejectSend: 'Send back',
    rejectLabel: 'What to change',
    rejectPlaceholder: 'What is wrong, what to redo…',
    resume: 'Resume',
    resolve: 'The agent resolves',
    dismiss: 'Cancel',
    retarget: 'Target {branch}',
    accept: 'Accept',
    share: 'Share',
    openPr: 'Open the {word}',
    agent: 'Go to the agent',
    board: 'See on the board',
    docs: 'Open in Docs',
    test: '▶ Test',
    take: 'Take',
    decline: 'Decline',
    openNetwork: 'See the private network',
    restrict: 'Restrict access…',
  },
  denyLabel: 'A word for the agent (optional)',
  answerLabel: 'Your answer',
  later: {
    button: 'Later',
    back: 'Put back in the box',
    blocking: 'Your agent stopped for this request: it waits for your answer, it is not put off.',
  },
  note: {
    request: 'Your answer goes to {agent}, as from its conversation.',
    ticket: 'The same gestures as its card on the board: approving merges as the project’s settings say.',
    decision: 'Accepted, it takes its number in the register of decisions, as from Docs.',
    docs: 'Sharing publishes the changes of the docs, as the “Share” button of the Docs tab.',
    review: 'The review is done on the host: Escouade read it in the last list of pull requests.',
    teamAccept:
      'Its text comes from {name}: accepted, the autopilot may start it with your rights and accounts. Read it first on the Kanban; changed by a teammate afterwards, it comes back here.',
    scheduled:
      'The agent {name} scheduled it: it launches no ticket before your go-ahead. Accepted, it launches an agent at each due time, with your accounts; changed afterwards by an agent, it comes back here.',
    handoff:
      'Escouade fetches the branch {branch}, makes a worktree, applies the work in progress, then the agent goes on here on your harness and account, with a handover file.',
    /** A proposal of the team's Overseer (OE-3), by what it proposes: what “Accept” does. */
    proposal: {
      entrust:
        'A proposal, never an order: accepted, the ticket is assigned to you, and your autopilot takes it if it runs. Declined, it stays where it is.',
      review: 'Accepted, the review runs on the team’s machine, from your pushed branch, on its own accounts.',
      resume: 'Your lease of this ticket ran out: accepted, the team’s machine takes it back, on its own accounts.',
      setting:
        'For an administrator: the team’s Overseer signs no setting. Accepting tells it you saw it; the setting is changed by your own hand, in the team’s settings.',
    },
    teamProject:
      'Accepted, the project goes into {team}’s list with its Kanban, and the member’s device shares it on its own. Refused, the member reads it, with your reason.',
    connector: {
      one: 'A project needs it: its agents reach nothing of this network until the connector comes back, at the company (its machine, its service, its way out through the proxy). This line goes when it does.',
      other:
        '{count} projects need it: their agents reach nothing of this network until the connector comes back, at the company (its machine, its service, its way out through the proxy). This line goes when it does.',
    },
  },
  connectorTitle: 'The private network of {name} has been cut since {since}',
  handoffTitle: '{name} passes you {key} · {title}',
  teamAcceptTitle: '{key} · {title} · text by {name}',
  /** A proposal of the team's Overseer (OE-3). */
  proposalTitle: '{name} proposes you {key} · {title}',
  proposalSettingTitle: '{name} proposes · {title}',
  /** A project a member proposes to the team (TU-3). */
  teamProjectTitle: '{name} proposes “{title}”',
  teamProject: {
    someone: 'A member',
    address: 'Address',
    name: 'Name',
    goes: 'What will go',
    tickets: { one: '{count} ticket', other: '{count} tickets' },
    pages: { one: 'the spec ({count} page)', other: 'the spec ({count} pages)' },
    decisions: { one: '{count} decision', other: '{count} decisions' },
    documents: { one: '{count} document', other: '{count} documents' },
    memories: { one: '{count} memory', other: '{count} memories' },
    nothing: 'The project alone, no ticket or doc.',
    access: 'Who has access',
    proposer: 'proposed it',
    you: 'You',
    admin: 'administrator',
    restrictSend: 'Accept for them',
    declineLabel: 'The reason, for the member (optional)',
  },
  /** A scheduled task an agent made or changed (ESC-647). */
  scheduledTitle: '{name} schedules “{title}”',
  scheduled: {
    project: 'Project',
    rhythm: 'Rhythm',
    prompt: 'Prompt',
    criteria: 'Criteria',
  },
  settled: 'Settled elsewhere: the box has updated.',
  /** What the squad lead said of it (ESC-557): taken in hand, or ticked as settled. */
  advice: {
    allow: 'The Overseer recommends you allow',
    deny: 'The Overseer recommends you deny',
    none: 'The Overseer leaves the answer to you',
    note: 'You answer: it grants nothing but reads in the agent’s project.',
  },
  mark: {
    group: 'The lead is on it',
    claimed: '{name} is on it · {when}',
    settled: 'Settled by {name} · {when}',
    settledLine: 'Settled by {name}: {note}',
    note: '“{note}”',
    reopen: 'Put back in the box',
    claimedNote: 'It no longer counts as waiting for you. You can still settle it yourself.',
    settledNote: 'It left your box; it comes back by itself if its source changes again.',
    confirmTitle: '{name} is checking it',
    confirmBody: 'Their note: “{note}”. Settle it yourself anyway?',
  },
  summary: {
    title: 'Box “Your turn”',
    label: 'Summary of the box “Your turn”',
    labelDesc:
      'Never one alert per request: a summary of what your agents wait for from you without stopping, no chime, no flashing. Permission requests and questions keep their notifications.',
    every30: 'A summary, every 30 min at most',
    hourly: 'A summary every hour',
    never: 'Never (the counter alone)',
  },
});
